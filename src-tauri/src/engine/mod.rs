//! PDF engine: one actor thread per open document owns the MuPDF objects (they are !Send);
//! everything else talks to it by sending closures. Display lists (Send + Sync) are built on the
//! actor and shared with the render workers.

pub mod annots;
pub mod convert;
pub mod edit;
pub mod fonts;
pub mod forms;
pub mod geom;
pub mod info;
pub mod pages;
pub mod render;
pub mod save;
pub mod text;

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use crossbeam_channel::{bounded, unbounded, Sender};
use mupdf::pdf::PdfDocument;
use mupdf::{DisplayList, Document};
use parking_lot::{Mutex, RwLock};
use serde::Serialize;

pub type EResult<T> = Result<T, String>;

pub fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Everything the actor thread owns for one open document.
pub struct DocState {
    pub id: u32,
    pub doc: PdfDocument,
    /// Where the document came from (None for a new, never-saved document).
    pub path: Option<PathBuf>,
    /// Original format when not a PDF ("epub", "xps", "png", ...): edits/saves go to a new PDF.
    pub source_format: Option<String>,
    pub password: Option<String>,
    /// Cached page sizes in page space (points), refreshed after page operations.
    pub sizes: Vec<[f32; 2]>,
    /// A Windows font was embedded by an edit: the next save does a full rewrite that subsets
    /// it, instead of an incremental append that would carry the whole font file.
    pub needs_subset: bool,
    /// Mark-of-the-Web of the source file (downloaded files get stricter defaults and their
    /// mark is copied to every file derived from them).
    pub zone: Option<crate::security::ZoneInfo>,
    /// Document JavaScript runs only after the user enables it for this document.
    pub scripts_enabled: bool,
}

impl DocState {
    pub fn page_count(&self) -> usize {
        self.sizes.len()
    }
}

type Job = Box<dyn FnOnce(&mut DocState) + Send>;

/// Handle to an open document, shared between IPC commands, the tile protocol and workers.
pub struct DocHandle {
    pub id: u32,
    jobs: Sender<Job>,
    /// Document revision; bumped on every change.
    pub rev: AtomicU64,
    /// Per-page revision: tiles and display lists are keyed by it so only changed pages refetch.
    pub page_revs: RwLock<Vec<u64>>,
    /// Display lists by page index, tagged with the page revision they were built for.
    pub dlists: Mutex<DlCache>,
    /// serialises display-list builds so concurrent tile requests share one build
    dl_build: Mutex<()>,
    pub info: RwLock<DocSummary>,
}

#[derive(Clone, Serialize, Default)]
pub struct DocSummary {
    pub path: Option<String>,
    pub name: String,
    pub page_count: usize,
}

pub struct DlCache {
    map: HashMap<usize, (u64, Arc<DisplayList>, u64)>,
    tick: u64,
    cap: usize,
}

impl DlCache {
    fn new(cap: usize) -> Self {
        Self { map: HashMap::new(), tick: 0, cap }
    }
    pub fn get(&mut self, page: usize, rev: u64) -> Option<Arc<DisplayList>> {
        self.tick += 1;
        let t = self.tick;
        match self.map.get_mut(&page) {
            Some((r, dl, used)) if *r == rev => {
                *used = t;
                Some(dl.clone())
            }
            _ => None,
        }
    }
    pub fn put(&mut self, page: usize, rev: u64, dl: Arc<DisplayList>) {
        self.tick += 1;
        if self.map.len() >= self.cap && !self.map.contains_key(&page) {
            if let Some((&oldest, _)) = self.map.iter().min_by_key(|(_, (_, _, used))| *used) {
                self.map.remove(&oldest);
            }
        }
        self.map.insert(page, (rev, dl, self.tick));
    }
    pub fn clear(&mut self) {
        self.map.clear();
    }
    pub fn remove(&mut self, page: usize) {
        self.map.remove(&page);
    }
    pub fn retain_near(&mut self, center: usize, radius: usize) {
        self.map.retain(|p, _| p.abs_diff(center) <= radius);
    }
}

impl DocHandle {
    /// Run `f` on the document's actor thread and wait for the result.
    pub fn call<R: Send + 'static>(
        &self,
        f: impl FnOnce(&mut DocState) -> R + Send + 'static,
    ) -> EResult<R> {
        let (tx, rx) = bounded(1);
        self.jobs
            .send(Box::new(move |st| {
                let _ = tx.send(f(st));
            }))
            .map_err(|_| "document is closed".to_string())?;
        rx.recv().map_err(|_| "the PDF engine hit an internal error on this document".to_string())
    }

    pub fn page_rev(&self, page: usize) -> u64 {
        self.page_revs.read().get(page).copied().unwrap_or(0)
    }

    /// Mark pages as changed (None = every page / page structure changed).
    pub fn touch(&self, pages: Option<&[usize]>, page_count: usize) -> ChangeSet {
        let rev = self.rev.fetch_add(1, Ordering::SeqCst) + 1;
        let mut revs = self.page_revs.write();
        let mut dl = self.dlists.lock();
        match pages {
            Some(list) if revs.len() == page_count => {
                for &p in list {
                    if p < revs.len() {
                        revs[p] = rev;
                        dl.remove(p);
                    }
                }
            }
            _ => {
                *revs = vec![rev; page_count];
                dl.clear();
            }
        }
        render::tile_cache().drop_doc(self.id);
        ChangeSet {
            rev,
            pages: pages.map(|p| p.to_vec()),
            page_revs: revs.clone(),
        }
    }

    /// Get (or build on the actor) the display list for a page.
    pub fn display_list(self: &Arc<Self>, page: usize) -> EResult<Arc<DisplayList>> {
        let rev = self.page_rev(page);
        if let Some(dl) = self.dlists.lock().get(page, rev) {
            return Ok(dl);
        }
        let _building = self.dl_build.lock();
        if let Some(dl) = self.dlists.lock().get(page, rev) {
            return Ok(dl);
        }
        let t0 = std::time::Instant::now();
        let dl = self.call(move |st| -> EResult<Arc<DisplayList>> {
            let t1 = std::time::Instant::now();
            if page >= st.page_count() {
                return Err("page out of range".into());
            }
            let p = st.doc.load_page(page as i32).map_err(err)?;
            let dl = Arc::new(p.to_display_list(true).map_err(err)?);
            crate::perf::mark(&format!("dlist p{page}: queued {:?}, built in {:?}", t1 - t0, t1.elapsed()));
            Ok(dl)
        })??;
        self.dlists.lock().put(page, rev, dl.clone());
        Ok(dl)
    }
}

/// Sent to the UI after any change so it can refetch only what changed.
#[derive(Serialize, Clone, Debug)]
pub struct ChangeSet {
    pub rev: u64,
    /// None = everything (page structure may have changed).
    pub pages: Option<Vec<usize>>,
    pub page_revs: Vec<u64>,
}

pub struct DocManager {
    docs: RwLock<HashMap<u32, Arc<DocHandle>>>,
    next_id: AtomicU32,
}

pub fn manager() -> &'static DocManager {
    static M: OnceLock<DocManager> = OnceLock::new();
    M.get_or_init(|| DocManager { docs: RwLock::new(HashMap::new()), next_id: AtomicU32::new(1) })
}

/// Extensions MuPDF opens natively (converted to an in-memory PDF so every tool works on them).
pub fn is_supported_ext(ext: &str) -> bool {
    matches!(
        ext,
        "pdf" | "xps" | "oxps" | "epub" | "cbz" | "fb2" | "mobi" | "svg" | "png" | "jpg" | "jpeg"
            | "tif" | "tiff" | "bmp" | "gif" | "pnm" | "jxr"
    )
}

pub enum OpenError {
    NeedsPassword,
    Other(String),
}

impl DocManager {
    pub fn get(&self, id: u32) -> EResult<Arc<DocHandle>> {
        self.docs.read().get(&id).cloned().ok_or_else(|| "document is not open".to_string())
    }

    pub fn ids(&self) -> Vec<u32> {
        self.docs.read().keys().copied().collect()
    }

    /// Open a file on a fresh actor thread. Returns once the document is parsed (lazy: page 1
    /// does not wait for the rest of a big file).
    pub fn open(&self, path: &Path, password: Option<String>) -> Result<Arc<DocHandle>, OpenError> {
        let path = path.to_path_buf();
        self.spawn(move || load_state(&path, password))
    }

    /// Create a handle for a document produced in memory (merge result, conversions, new doc).
    pub fn open_new(
        &self,
        make: impl FnOnce() -> EResult<(PdfDocument, Option<PathBuf>, Option<String>)> + Send + 'static,
    ) -> Result<Arc<DocHandle>, OpenError> {
        self.spawn(move || {
            let (doc, path, fmt) = make().map_err(OpenError::Other)?;
            let sizes = info::page_sizes(&doc).map_err(|e| OpenError::Other(err(e)))?;
            let mut doc = doc;
            doc.disable_js().ok();
            let _ = doc.enable_journal();
            Ok(DocState { id: 0, doc, path, source_format: fmt, password: None, sizes, needs_subset: false, zone: None, scripts_enabled: false })
        })
    }

    fn spawn(
        &self,
        load: impl FnOnce() -> Result<DocState, OpenError> + Send + 'static,
    ) -> Result<Arc<DocHandle>, OpenError> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (jtx, jrx) = unbounded::<Job>();
        let (rtx, rrx) = bounded::<Result<(DocSummary, usize), OpenError>>(1);
        std::thread::Builder::new()
            .name(format!("doc-{id}"))
            .stack_size(8 << 20)
            .spawn(move || {
                let mut st = match catch_unwind(AssertUnwindSafe(load)) {
                    Ok(Ok(st)) => st,
                    Ok(Err(e)) => {
                        let _ = rtx.send(Err(e));
                        return;
                    }
                    Err(_) => {
                        let _ = rtx.send(Err(OpenError::Other("the file could not be read".into())));
                        return;
                    }
                };
                st.id = id;
                let summary = DocSummary {
                    path: st.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                    name: st
                        .path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "Untitled.pdf".into()),
                    page_count: st.page_count(),
                };
                let n = st.page_count();
                let _ = rtx.send(Ok((summary, n)));
                while let Ok(job) = jrx.recv() {
                    // A panic inside one job must not take the document (or the app) down.
                    let _ = catch_unwind(AssertUnwindSafe(|| job(&mut st)));
                }
            })
            .map_err(|e| OpenError::Other(err(e)))?;

        let (summary, n) = rrx.recv().map_err(|_| OpenError::Other("engine failed to start".into()))??;
        let handle = Arc::new(DocHandle {
            id,
            jobs: jtx,
            rev: AtomicU64::new(1),
            page_revs: RwLock::new(vec![1; n]),
            dlists: Mutex::new(DlCache::new(24)),
            dl_build: Mutex::new(()),
            info: RwLock::new(summary),
        });
        self.docs.write().insert(id, handle.clone());
        Ok(handle)
    }

    pub fn close(&self, id: u32) {
        if let Some(h) = self.docs.write().remove(&id) {
            render::tile_cache().drop_doc(id);
            h.dlists.lock().clear();
            // Dropping the last Sender ends the actor loop, which frees the MuPDF document.
        }
    }
}

fn load_state(path: &Path, password: Option<String>) -> Result<DocState, OpenError> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    crate::security::precheck_read(path).map_err(OpenError::Other)?;
    let zone = crate::security::read_zone(path);
    let path_str = path.to_string_lossy().into_owned();
    let mut doc = Document::open(path_str.as_str()).map_err(|e| OpenError::Other(friendly_open_error(&e.to_string())))?;
    if doc.needs_password().map_err(|e| OpenError::Other(err(e)))? {
        match &password {
            Some(pw) if doc.authenticate(pw).unwrap_or(false) => {}
            _ => return Err(OpenError::NeedsPassword),
        }
    }
    let (pdf, fmt) = if doc.is_pdf() {
        (PdfDocument::try_from(doc).map_err(|e| OpenError::Other(err(e)))?, None)
    } else {
        // EPUB/XPS/CBZ/images: lay out reflowable formats at A4-ish size, then convert in memory.
        if doc.is_reflowable().unwrap_or(false) {
            let _ = doc.layout(595.0, 842.0, 11.0);
        }
        let converted = doc.convert_to_pdf(0, -1, 0).map_err(|e| OpenError::Other(err(e)))?;
        (converted, Some(ext))
    };
    let sizes = info::page_sizes(&pdf).map_err(|e| OpenError::Other(err(e)))?;
    let mut pdf = pdf;
    // Scripts stay off until the user turns them on for this document.
    let _ = pdf.disable_js();
    let _ = pdf.enable_journal();
    Ok(DocState { id: 0, doc: pdf, path: Some(path.to_path_buf()), source_format: fmt, password, sizes, needs_subset: false, zone, scripts_enabled: false })
}

fn friendly_open_error(e: &str) -> String {
    let l = e.to_ascii_lowercase();
    if l.contains("no such file") || l.contains("cannot open") {
        "The file could not be opened. It may have been moved, or another app may be locking it.".into()
    } else if l.contains("unknown") || l.contains("no handler") || l.contains("unrecognized") {
        "This file type is not supported.".into()
    } else {
        format!("The file could not be opened: {e}")
    }
}
