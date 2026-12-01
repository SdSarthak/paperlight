//! IPC commands. Each runs off the UI thread; document work runs on that document's actor.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, WebviewWindow};

use crate::engine::annots::{self, AnnotChanges, AnnotInfo, NewAnnot};
use crate::engine::edit::{self, EditText, LinkInfo, Stamp, TextStyle};
use crate::engine::forms::{self, FieldInfo};
use crate::engine::info::{self, Attachment, DocInfo, Metadata, OutlineItem};
use crate::engine::save::{SaveRequest, SaveResult};
use crate::engine::text::{PageText, SearchChunk};
use crate::engine::{self, convert, manager, pages, render, ChangeSet, DocHandle, DocState, EResult, OpenError};
use crate::settings::{self, Settings, ViewState};
use crate::{perf, platform};

pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> EResult<T> + Send + 'static) -> EResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

fn doc(id: u32) -> EResult<Arc<DocHandle>> {
    manager().get(id)
}

// ---------- results that carry what changed ----------

#[derive(Serialize)]
pub struct Journal {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    pub dirty: bool,
}

fn journal_of(st: &mut DocState) -> Journal {
    let d = &st.doc;
    let can_undo = d.can_undo().unwrap_or(false);
    let can_redo = d.can_redo().unwrap_or(false);
    let (pos, count) = d.undo_redo_state().unwrap_or((0, 0));
    let undo_label = if can_undo { d.undoredo_step_name(pos as i32 - 1).ok().flatten() } else { None };
    let redo_label = if can_redo && pos < count { d.undoredo_step_name(pos as i32).ok().flatten() } else { None };
    Journal { can_undo, can_redo, undo_label, redo_label, dirty: d.has_unsaved_changes() || st.source_format.is_some() }
}

#[derive(Serialize)]
pub struct Changed<T: Serialize> {
    pub value: T,
    pub change: ChangeSet,
    pub journal: Journal,
    pub sizes: Option<Vec<[f32; 2]>>,
}

/// Run an edit on the actor, then mark the affected pages and report journal state.
fn edit_doc<T: Serialize + Send + 'static>(
    id: u32,
    pages: Option<Vec<usize>>,
    structural: bool,
    f: impl FnOnce(&mut DocState) -> EResult<T> + Send + 'static,
) -> EResult<Changed<T>> {
    let h = doc(id)?;
    let (value, n, journal, sizes) = h.call(move |st| -> EResult<_> {
        let v = f(st)?;
        let sizes = if structural { Some(st.sizes.clone()) } else { None };
        Ok((v, st.page_count(), journal_of(st), sizes))
    })??;
    let change = h.touch(if structural { None } else { pages.as_deref() }, n);
    if structural {
        h.info.write().page_count = n;
    }
    Ok(Changed { value, change, journal, sizes })
}

// ---------- startup / app ----------

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum OpenResult {
    Ok { info: DocInfo, view: Option<ViewState> },
    NeedsPassword { path: String },
    Error { path: String, message: String },
}

pub fn open_one(path: &Path, password: Option<String>) -> OpenResult {
    let p = path.to_string_lossy().into_owned();
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if !engine::is_supported_ext(&ext) {
        return OpenResult::Error { path: p, message: "This file type is not supported.".into() };
    }
    match manager().open(path, password) {
        Ok(h) => {
            let revs = h.page_revs.read().clone();
            match h.call(move |st| info::doc_info(st, revs)) {
                Ok(Ok(info)) => {
                    settings::add_recent(&p);
                    OpenResult::Ok { info, view: settings::view_of(&p) }
                }
                Ok(Err(e)) | Err(e) => OpenResult::Error { path: p, message: e },
            }
        }
        Err(OpenError::NeedsPassword) => OpenResult::NeedsPassword { path: p },
        Err(OpenError::Other(m)) => OpenResult::Error { path: p, message: m },
    }
}

#[derive(Serialize)]
pub struct Startup {
    pub dark: bool,
    pub accent: Option<String>,
    pub settings: Settings,
    pub opened: Vec<OpenResult>,
    pub perf: bool,
    pub version: String,
    pub default_app: platform::DefaultAppStatus,
    pub test_mode: bool,
}

#[tauri::command]
pub async fn startup() -> EResult<Startup> {
    perf::mark("startup command received");
    blocking(|| {
        let opened = crate::take_boot_results();
        perf::mark("startup command answered");
        Ok(Startup {
            dark: platform::system_dark(),
            accent: platform::accent_color(),
            settings: settings::get(),
            opened,
            perf: std::env::var("PAPERLIGHT_PERF").map(|v| v == "1").unwrap_or(false),
            version: env!("CARGO_PKG_VERSION").into(),
            default_app: platform::default_app_status(),
            test_mode: std::env::var("PAPERLIGHT_TEST").map(|v| v == "1").unwrap_or(false),
        })
    })
    .await
}

#[tauri::command]
pub fn perf_mark(label: String) {
    perf::mark(&label);
}

#[tauri::command]
pub fn since_start() -> f64 {
    perf::since_start_ms()
}

#[tauri::command]
pub async fn open_files(paths: Vec<String>, password: Option<String>) -> EResult<Vec<OpenResult>> {
    blocking(move || Ok(paths.iter().map(|p| open_one(Path::new(p), password.clone())).collect())).await
}

#[tauri::command]
pub fn close_doc(id: u32) {
    manager().close(id);
    render::viewport().write().remove(&id);
}

#[tauri::command]
pub async fn doc_info(id: u32) -> EResult<DocInfo> {
    blocking(move || {
        let h = doc(id)?;
        let revs = h.page_revs.read().clone();
        h.call(move |st| info::doc_info(st, revs))?
    })
    .await
}

#[tauri::command]
pub fn set_viewport(id: u32, first: usize, last: usize) {
    render::viewport().write().insert(id, (first, last));
    // keep only display lists near what is on screen
    if let Ok(h) = doc(id) {
        let mid = (first + last) / 2;
        h.dlists.lock().retain_near(mid, (last - first.min(last)) / 2 + 6);
    }
}

#[tauri::command]
pub fn get_settings() -> Settings {
    settings::get()
}

#[tauri::command]
pub fn save_settings(patch: serde_json::Value) -> EResult<Settings> {
    let cur = serde_json::to_value(settings::get()).map_err(|e| e.to_string())?;
    let mut merged = cur;
    if let (Some(m), Some(p)) = (merged.as_object_mut(), patch.as_object()) {
        for (k, v) in p {
            if k != "views" && k != "recent" {
                m.insert(k.clone(), v.clone());
            }
        }
    }
    let new: Settings = serde_json::from_value(merged).map_err(|e| e.to_string())?;
    Ok(settings::update(|s| {
        let views = std::mem::take(&mut s.views);
        let recent = std::mem::take(&mut s.recent);
        *s = new;
        s.views = views;
        s.recent = recent;
    }))
}

#[tauri::command]
pub fn save_view(path: String, view: ViewState) {
    settings::update(|s| {
        let mut v = view;
        v.last_opened = settings::now_secs();
        s.views.insert(path.to_lowercase(), v);
    });
}

#[tauri::command]
pub fn remove_recent(path: String) -> Settings {
    settings::update(|s| s.recent.retain(|r| !r.eq_ignore_ascii_case(&path)))
}

#[derive(Serialize)]
pub struct RecentEntry {
    pub path: String,
    pub name: String,
    pub folder: String,
    pub exists: bool,
    pub modified: u64,
    pub size: u64,
}

#[tauri::command]
pub fn recent_files() -> Vec<RecentEntry> {
    settings::get()
        .recent
        .into_iter()
        .map(|p| {
            let path = PathBuf::from(&p);
            let meta = std::fs::metadata(&path).ok();
            RecentEntry {
                name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                folder: path.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(),
                exists: meta.is_some(),
                modified: meta
                    .as_ref()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
                size: meta.map(|m| m.len()).unwrap_or(0),
                path: p,
            }
        })
        .collect()
}

#[tauri::command]
pub fn app_exit(app: AppHandle) {
    for id in manager().ids() {
        manager().close(id);
    }
    app.exit(0);
}

#[tauri::command]
pub fn default_app_status() -> platform::DefaultAppStatus {
    platform::default_app_status()
}

#[tauri::command]
pub fn open_default_apps_settings() -> EResult<()> {
    settings::update(|s| s.default_app_prompted = true);
    platform::open_default_apps_settings()
}

#[tauri::command]
pub fn open_external(url: String) -> EResult<()> {
    platform::open_external(&url)
}

#[tauri::command]
pub fn reveal_in_explorer(path: String) -> EResult<()> {
    platform::reveal_in_explorer(&path)
}

#[tauri::command]
pub fn file_exists(path: String) -> bool {
    Path::new(&path).exists()
}

#[tauri::command]
pub fn file_mtime(path: String) -> u64 {
    std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Native minimise tracking (WebView2 does not report a minimised window to the page as hidden,
/// so the page's visibilitychange alone never fires). Minimised for 10 s: trim. Restored: undo.
pub fn minimized_changed(window: WebviewWindow, minimized: bool) {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    static GEN: AtomicU64 = AtomicU64::new(0);
    static TRIMMED: AtomicBool = AtomicBool::new(false);
    let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    if minimized {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(10));
            if GEN.load(Ordering::SeqCst) == gen && window.is_minimized().unwrap_or(false) && !TRIMMED.swap(true, Ordering::SeqCst) {
                trim_memory(window, true);
            }
        });
    } else if TRIMMED.swap(false, Ordering::SeqCst) {
        trim_memory(window, false);
    }
}

/// Called when the window has been minimised/hidden for a while: free caches and ask WebView2
/// to shrink. `low = false` restores the normal memory target.
#[tauri::command]
pub fn trim_memory(window: WebviewWindow, low: bool) {
    if low {
        render::tile_cache().clear();
        for id in manager().ids() {
            if let Ok(h) = doc(id) {
                h.dlists.lock().clear();
            }
        }
    }
    crate::webview::set_memory_target(&window, low);
    if low {
        platform::trim_working_set();
    }
}

#[derive(Serialize)]
pub struct MemoryStats {
    pub tile_cache_bytes: u64,
    pub open_docs: usize,
}

#[tauri::command]
pub fn memory_stats() -> MemoryStats {
    MemoryStats { tile_cache_bytes: render::tile_cache().bytes(), open_docs: manager().ids().len() }
}

// ---------- reading ----------

#[tauri::command]
pub async fn page_text(id: u32, page: usize) -> EResult<PageText> {
    blocking(move || doc(id)?.call(move |st| engine::text::page_text(st, page))?).await
}

#[tauri::command]
pub async fn search(id: u32, query: String, case_sensitive: bool, whole_word: bool, from: usize, count: usize) -> EResult<SearchChunk> {
    blocking(move || doc(id)?.call(move |st| engine::text::search(st, &query, case_sensitive, whole_word, from, count, 5000))?).await
}

#[tauri::command]
pub async fn plain_text(id: u32, from: usize, to: usize) -> EResult<String> {
    blocking(move || doc(id)?.call(move |st| engine::text::plain_text(st, from, to))?).await
}

#[tauri::command]
pub async fn outline(id: u32) -> EResult<Vec<OutlineItem>> {
    blocking(move || doc(id)?.call(info::outline)?).await
}

#[tauri::command]
pub async fn metadata(id: u32) -> EResult<Metadata> {
    blocking(move || doc(id)?.call(info::metadata)?).await
}

#[tauri::command]
pub async fn attachments(id: u32) -> EResult<Vec<Attachment>> {
    blocking(move || doc(id)?.call(info::attachments)?).await
}

/// Attachments are never opened or run by Paperlight, only saved - through Windows' attachment
/// services, so Defender scans them and they carry the Internet mark.
#[tauri::command]
pub async fn save_attachment(id: u32, name: String, dest: String) -> EResult<()> {
    blocking(move || {
        let (bytes, origin) = doc(id)?.call(move |st| -> EResult<(Vec<u8>, Option<String>)> {
            let b = st.doc.load_embedded_file(&name).map_err(engine::err)?.ok_or("attachment not found")?;
            Ok((b, st.zone.as_ref().and_then(|z| z.host.clone()).map(|h| format!("https://{h}/"))))
        })??;
        crate::security::save_attachment_securely(&bytes, Path::new(&dest), origin.as_deref())
    })
    .await
}

#[tauri::command]
pub fn is_dangerous_name(name: String) -> bool {
    crate::security::is_dangerous(&name)
}

/// Turn on document JavaScript (form calculations) for one document, on request.
#[tauri::command]
pub async fn enable_scripts(id: u32) -> EResult<Changed<()>> {
    blocking(move || {
        edit_doc(id, None, false, |st| {
            // inside an operation so field changes made by the scripts are kept (journal)
            st.doc.begin_operation("Run form scripts").map_err(engine::err)?;
            let r = st.doc.enable_js().map_err(engine::err);
            if r.is_ok() {
                st.scripts_enabled = true;
                // Calculated fields may be stale (scripts were off): compute them all once now.
                let _ = st.doc.calculate_form_now();
            }
            crate::engine::annots::finish_op(st, r)
        })
    })
    .await
}

/// Copy the source document's Mark-of-the-Web to files written from it.
pub fn mark_derived(id: u32, files: &[String]) {
    if let Ok(Some(z)) = doc(id).and_then(|h| h.call(|st| st.zone.clone())) {
        for f in files {
            crate::security::copy_zone(&z, Path::new(f));
        }
    }
}

#[tauri::command]
pub async fn links(id: u32, page: usize) -> EResult<Vec<LinkInfo>> {
    blocking(move || doc(id)?.call(move |st| edit::list_links(st, page))?).await
}

// ---------- comments ----------

#[tauri::command]
pub async fn annots_page(id: u32, page: usize) -> EResult<Vec<AnnotInfo>> {
    blocking(move || doc(id)?.call(move |st| annots::list_page(st, page))?).await
}

#[tauri::command]
pub async fn annots_all(id: u32) -> EResult<Vec<AnnotInfo>> {
    blocking(move || doc(id)?.call(move |st| annots::list_all(st, 5000))?).await
}

#[tauri::command]
pub async fn annot_create(id: u32, page: usize, spec: NewAnnot) -> EResult<Changed<AnnotInfo>> {
    let author = settings::get().author;
    blocking(move || edit_doc(id, Some(vec![page]), false, move |st| annots::create(st, page, &spec, &author))).await
}

#[tauri::command]
pub async fn annot_update(id: u32, page: usize, annot: i32, changes: AnnotChanges) -> EResult<Changed<AnnotInfo>> {
    blocking(move || edit_doc(id, Some(vec![page]), false, move |st| annots::update(st, page, annot, &changes))).await
}

#[tauri::command]
pub async fn annot_delete(id: u32, page: usize, annot: i32) -> EResult<Changed<()>> {
    blocking(move || edit_doc(id, Some(vec![page]), false, move |st| annots::delete(st, page, annot))).await
}

#[tauri::command]
pub async fn apply_redactions(id: u32) -> EResult<Changed<Vec<usize>>> {
    blocking(move || edit_doc(id, None, true, annots::apply_redactions)).await
}

#[tauri::command]
pub async fn flatten(id: u32, annots_too: bool, fields: bool) -> EResult<Changed<()>> {
    blocking(move || edit_doc(id, None, false, move |st| annots::flatten(st, annots_too, fields))).await
}

// ---------- forms ----------

#[tauri::command]
pub async fn fields_page(id: u32, page: usize) -> EResult<Vec<FieldInfo>> {
    blocking(move || doc(id)?.call(move |st| forms::list_page(st, page))?).await
}

#[tauri::command]
pub async fn field_set(id: u32, page: usize, field: i32, value: String, values: Option<Vec<String>>) -> EResult<Changed<Vec<FieldInfo>>> {
    // JavaScript calculations can change fields on other pages: refresh everything.
    blocking(move || edit_doc(id, None, false, move |st| forms::set_value(st, page, field, &value, values))).await
}

#[tauri::command]
pub async fn fields_reset(id: u32) -> EResult<Changed<()>> {
    blocking(move || edit_doc(id, None, false, forms::reset_all)).await
}

#[tauri::command]
pub async fn pages_with_fields(id: u32) -> EResult<Vec<usize>> {
    blocking(move || doc(id)?.call(forms::pages_with_fields)).await
}

// ---------- undo / redo ----------

#[tauri::command]
pub async fn undo(id: u32) -> EResult<Changed<()>> {
    blocking(move || {
        edit_doc(id, None, true, |st| {
            st.doc.undo().map_err(engine::err)?;
            st.sizes = info::page_sizes(&st.doc).map_err(engine::err)?;
            Ok(())
        })
    })
    .await
}

#[tauri::command]
pub async fn redo(id: u32) -> EResult<Changed<()>> {
    blocking(move || {
        edit_doc(id, None, true, |st| {
            st.doc.redo().map_err(engine::err)?;
            st.sizes = info::page_sizes(&st.doc).map_err(engine::err)?;
            Ok(())
        })
    })
    .await
}

#[tauri::command]
pub async fn journal(id: u32) -> EResult<Journal> {
    blocking(move || doc(id)?.call(|st| Ok(journal_of(st)))?).await
}

// ---------- organize ----------

#[tauri::command]
pub async fn pages_rotate(id: u32, pages: Vec<usize>, delta: i32) -> EResult<Changed<()>> {
    blocking(move || edit_doc(id, None, true, move |st| crate::engine::pages::rotate(st, &pages, delta))).await
}

#[tauri::command]
pub async fn pages_delete(id: u32, pages: Vec<usize>) -> EResult<Changed<()>> {
    blocking(move || edit_doc(id, None, true, move |st| crate::engine::pages::delete(st, &pages))).await
}

#[tauri::command]
pub async fn pages_reorder(id: u32, order: Vec<usize>) -> EResult<Changed<()>> {
    blocking(move || edit_doc(id, None, true, move |st| crate::engine::pages::reorder(st, &order))).await
}

#[tauri::command]
pub async fn pages_duplicate(id: u32, pages: Vec<usize>) -> EResult<Changed<()>> {
    blocking(move || edit_doc(id, None, true, move |st| crate::engine::pages::duplicate(st, &pages))).await
}

#[tauri::command]
pub async fn pages_insert_blank(id: u32, at: usize, size: Option<[f32; 2]>) -> EResult<Changed<()>> {
    blocking(move || edit_doc(id, None, true, move |st| crate::engine::pages::insert_blank(st, at, size))).await
}

#[tauri::command]
pub async fn pages_insert_file(id: u32, at: usize, path: String, password: Option<String>) -> EResult<Changed<usize>> {
    blocking(move || {
        let src_path = crate::office::ensure_pdf(Path::new(&path))?;
        edit_doc(id, None, true, move |st| {
            let src = pages::open_as_pdf(&src_path, password.as_deref())?;
            crate::engine::pages::insert_doc(st, at, &src, None)
        })
    })
    .await
}

#[tauri::command]
pub async fn pages_replace(id: u32, page: usize, path: String, src_page: usize) -> EResult<Changed<()>> {
    blocking(move || {
        let src_path = crate::office::ensure_pdf(Path::new(&path))?;
        edit_doc(id, None, true, move |st| {
            let src = pages::open_as_pdf(&src_path, None)?;
            crate::engine::pages::replace(st, page, &src, src_page)
        })
    })
    .await
}

#[tauri::command]
pub async fn pages_extract(id: u32, pages: Vec<usize>, dest: String) -> EResult<()> {
    blocking(move || {
        let d = dest.clone();
        doc(id)?.call(move |st| crate::engine::pages::extract_to(st, &pages, Path::new(&d)))??;
        mark_derived(id, &[dest]);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn pages_split(id: u32, ranges: Vec<Vec<usize>>, dir: String, stem: String) -> EResult<Vec<String>> {
    blocking(move || {
        let files = doc(id)?.call(move |st| crate::engine::pages::split(st, &ranges, Path::new(&dir), &stem))??;
        mark_derived(id, &files);
        Ok(files)
    })
    .await
}

#[tauri::command]
pub async fn pages_crop(id: u32, pages: Vec<usize>, rect: [f32; 4]) -> EResult<Changed<()>> {
    blocking(move || edit_doc(id, None, true, move |st| crate::engine::pages::crop(st, &pages, rect))).await
}

// ---------- edit ----------

#[tauri::command]
pub async fn edit_text(id: u32, page: usize, edit: EditText) -> EResult<Changed<bool>> {
    blocking(move || edit_doc(id, Some(vec![page]), false, move |st| edit::edit_text(st, page, &edit))).await
}

#[tauri::command]
pub async fn add_text(id: u32, page: usize, rect: [f32; 4], text: String, style: TextStyle) -> EResult<Changed<()>> {
    blocking(move || edit_doc(id, Some(vec![page]), false, move |st| edit::add_text(st, page, rect, &text, &style))).await
}

#[derive(Deserialize)]
pub struct ImageSource {
    pub path: Option<String>,
    pub png_base64: Option<String>,
}

fn image_bytes(src: &ImageSource) -> EResult<Vec<u8>> {
    if let Some(p) = &src.path {
        let ext = Path::new(p).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "gif" | "tif" | "tiff") {
            return std::fs::read(p).map_err(|e| e.to_string());
        }
        let img = image::open(p).map_err(|e| format!("Unsupported image: {e}"))?;
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).map_err(|e| e.to_string())?;
        return Ok(out);
    }
    src.png_base64.as_deref().and_then(annots::b64_decode).ok_or_else(|| "no image".into())
}

#[tauri::command]
pub async fn image_size(path: String) -> EResult<[u32; 2]> {
    blocking(move || {
        let (w, h) = image::image_dimensions(&path).map_err(|e| e.to_string())?;
        Ok([w, h])
    })
    .await
}

#[tauri::command]
pub async fn add_image(id: u32, page: usize, rect: [f32; 4], source: ImageSource) -> EResult<Changed<()>> {
    blocking(move || {
        let bytes = image_bytes(&source)?;
        edit_doc(id, Some(vec![page]), false, move |st| edit::add_image(st, page, rect, &bytes))
    })
    .await
}

#[tauri::command]
pub async fn delete_image(id: u32, page: usize, rect: [f32; 4]) -> EResult<Changed<()>> {
    blocking(move || edit_doc(id, Some(vec![page]), false, move |st| edit::delete_image_area(st, page, rect))).await
}

#[tauri::command]
pub async fn add_link(id: u32, page: usize, rect: [f32; 4], uri: Option<String>, target_page: Option<usize>) -> EResult<Changed<()>> {
    blocking(move || edit_doc(id, Some(vec![page]), false, move |st| edit::add_link(st, page, rect, uri, target_page))).await
}

#[tauri::command]
pub async fn remove_links(id: u32, page: usize, rect: [f32; 4]) -> EResult<Changed<usize>> {
    blocking(move || edit_doc(id, Some(vec![page]), false, move |st| edit::remove_links(st, page, rect))).await
}

#[tauri::command]
pub async fn stamp(id: u32, spec: Stamp) -> EResult<Changed<Vec<usize>>> {
    blocking(move || edit_doc(id, None, false, move |st| edit::stamp(st, &spec))).await
}

// ---------- save ----------

#[derive(Serialize)]
pub struct Saved {
    pub result: SaveResult,
    pub info: DocInfo,
    pub change: ChangeSet,
}

#[tauri::command]
pub async fn save(id: u32, request: SaveRequest) -> EResult<Saved> {
    blocking(move || {
        let h = doc(id)?;
        let (result, n) = h.call(move |st| -> EResult<_> {
            let r = crate::engine::save::save(st, &request)?;
            Ok((r, st.page_count()))
        })??;
        // A full save reopens the file: every page must be refetched.
        let change = h.touch(None, n);
        let revs = h.page_revs.read().clone();
        let info = h.call(move |st| info::doc_info(st, revs))??;
        {
            let mut s = h.info.write();
            s.path = info.path.clone();
            s.name = info.name.clone();
            s.page_count = n;
        }
        if let Some(p) = &info.path {
            settings::add_recent(p);
        }
        Ok(Saved { result, info, change })
    })
    .await
}

// ---------- create / convert (MuPDF side) ----------

fn new_doc_result(h: Arc<DocHandle>) -> EResult<DocInfo> {
    let revs = h.page_revs.read().clone();
    h.call(move |st| info::doc_info(st, revs))?
}

/// Images / EPUB / XPS / CBZ / PDFs / Office files -> one new, unsaved PDF.
#[tauri::command]
pub async fn create_pdf(paths: Vec<String>) -> EResult<DocInfo> {
    blocking(move || {
        let mut inputs = Vec::new();
        let zone = paths.iter().filter_map(|p| crate::security::read_zone(Path::new(p))).find(|z| z.untrusted());
        for p in &paths {
            inputs.push(crate::office::ensure_pdf(Path::new(p))?);
        }
        let h = manager()
            .open_new(move || {
                let doc = convert::files_to_pdf(&inputs)?;
                Ok((doc, None, Some("new".into())))
            })
            .map_err(|e| match e {
                OpenError::NeedsPassword => "One of the files is password protected.".to_string(),
                OpenError::Other(m) => m,
            })?;
        if let Some(z) = zone {
            h.call(move |st| st.zone = Some(z))?;
        }
        new_doc_result(h)
    })
    .await
}

#[tauri::command]
pub async fn export_images(id: u32, pages: Vec<usize>, dir: String, stem: String, format: String, dpi: u32) -> EResult<Vec<String>> {
    blocking(move || {
        let files = doc(id)?.call(move |st| convert::export_images(st, &pages, Path::new(&dir), &stem, &format, dpi))??;
        mark_derived(id, &files);
        Ok(files)
    })
    .await
}

#[tauri::command]
pub async fn export_text(id: u32, dest: String) -> EResult<()> {
    blocking(move || {
        let d = dest.clone();
        doc(id)?.call(move |st| convert::export_text(st, Path::new(&d)))??;
        mark_derived(id, &[dest]);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn export_html(id: u32, dest: String) -> EResult<()> {
    blocking(move || {
        let d = dest.clone();
        doc(id)?.call(move |st| convert::export_html(st, Path::new(&d)))??;
        mark_derived(id, &[dest]);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn extract_images(id: u32, dir: String, stem: String) -> EResult<Vec<String>> {
    blocking(move || {
        let files = doc(id)?.call(move |st| convert::extract_images(st, Path::new(&dir), &stem))??;
        mark_derived(id, &files);
        Ok(files)
    })
    .await
}

/// Save the current document state to a temp PDF (for Office/print/OCR jobs that need a file).
pub fn snapshot_to_temp(id: u32) -> EResult<PathBuf> {
    let dest = crate::office::temp_dir().join(format!("snapshot-{id}.pdf"));
    let d2 = dest.clone();
    doc(id)?.call(move |st| -> EResult<()> {
        let mut opts = mupdf::pdf::PdfWriteOptions::default();
        opts.set_garbage_level(1).set_compress(true);
        let s = d2.to_string_lossy().into_owned();
        st.doc.save_with_options(&s, opts).map_err(engine::err)
    })??;
    Ok(dest)
}
