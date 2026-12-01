//! Tile rendering. The UI requests tiles as images from the `plt` URI scheme; render workers turn
//! a page display list into a TILE x TILE pixel tile and encode it. Finished tiles go into a
//! byte-capped LRU cache so scrolling back is instant and startup tiles can be prepared early.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use crossbeam_channel::{unbounded, Receiver, Sender};
use mupdf::{Colorspace, Device, DisplayList, IRect, Matrix, Pixmap, Rect};
use parking_lot::{Mutex, RwLock};

use super::{manager, DocHandle, EResult};

/// Tile edge in device pixels.
pub const TILE: i32 = 512;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Fmt {
    Png,
    Bmp,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TileKey {
    pub doc: u32,
    pub page: u32,
    pub rev: u64,
    /// scale * 1000 (device pixels per point)
    pub scale_m: u32,
    pub tx: u32,
    pub ty: u32,
    pub fmt: Fmt,
}

pub struct TileCache {
    map: Mutex<HashMap<TileKey, (Arc<Vec<u8>>, u64)>>,
    bytes: AtomicU64,
    tick: AtomicU64,
    cap: AtomicU64,
}

pub fn tile_cache() -> &'static TileCache {
    static C: OnceLock<TileCache> = OnceLock::new();
    C.get_or_init(|| TileCache {
        map: Mutex::new(HashMap::new()),
        bytes: AtomicU64::new(0),
        tick: AtomicU64::new(0),
        cap: AtomicU64::new(96 << 20),
    })
}

impl TileCache {
    pub fn get(&self, k: &TileKey) -> Option<Arc<Vec<u8>>> {
        let t = self.tick.fetch_add(1, Ordering::Relaxed);
        let mut m = self.map.lock();
        m.get_mut(k).map(|(v, used)| {
            *used = t;
            v.clone()
        })
    }
    pub fn put(&self, k: TileKey, v: Arc<Vec<u8>>) {
        let t = self.tick.fetch_add(1, Ordering::Relaxed);
        let mut m = self.map.lock();
        let len = v.len() as u64;
        if let Some((old, _)) = m.insert(k, (v, t)) {
            self.bytes.fetch_sub(old.len() as u64, Ordering::Relaxed);
        }
        self.bytes.fetch_add(len, Ordering::Relaxed);
        let cap = self.cap.load(Ordering::Relaxed);
        if self.bytes.load(Ordering::Relaxed) > cap {
            // Evict least recently used down to 80% of the cap.
            let mut entries: Vec<(TileKey, u64, u64)> =
                m.iter().map(|(k, (v, u))| (*k, *u, v.len() as u64)).collect();
            entries.sort_by_key(|e| e.1);
            let target = cap * 8 / 10;
            for (k, _, l) in entries {
                if self.bytes.load(Ordering::Relaxed) <= target {
                    break;
                }
                m.remove(&k);
                self.bytes.fetch_sub(l, Ordering::Relaxed);
            }
        }
    }
    pub fn drop_doc(&self, doc: u32) {
        let mut m = self.map.lock();
        let mut freed = 0;
        m.retain(|k, (v, _)| {
            let keep = k.doc != doc;
            if !keep {
                freed += v.len() as u64;
            }
            keep
        });
        self.bytes.fetch_sub(freed, Ordering::Relaxed);
    }
    pub fn clear(&self) {
        self.map.lock().clear();
        self.bytes.store(0, Ordering::Relaxed);
    }
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }
}

/// Pages the UI currently shows, per document: render jobs for pages far away are skipped.
pub fn viewport() -> &'static RwLock<HashMap<u32, (usize, usize)>> {
    static V: OnceLock<RwLock<HashMap<u32, (usize, usize)>>> = OnceLock::new();
    V.get_or_init(|| RwLock::new(HashMap::new()))
}

fn wanted(doc: u32, page: usize) -> bool {
    match viewport().read().get(&doc) {
        Some(&(a, b)) => page + 3 >= a && page <= b + 3,
        None => true,
    }
}

/// Render one tile of a page display list. `scale` is device pixels per point.
pub fn render_tile(dl: &DisplayList, scale: f32, tile: IRect) -> Result<Pixmap, mupdf::Error> {
    let b = dl.bounds();
    let ctm = Matrix::new(scale, 0.0, 0.0, scale, -b.x0 * scale, -b.y0 * scale);
    let mut pix = Pixmap::new_with_rect(&Colorspace::device_rgb(), tile, false)?;
    pix.clear_with(255)?;
    {
        let dev = Device::from_pixmap(&pix)?;
        let area = Rect::new(tile.x0 as f32, tile.y0 as f32, tile.x1 as f32, tile.y1 as f32);
        dl.run(&dev, &ctm, area)?;
    }
    Ok(pix)
}

/// Whole page at an exact pixel width (thumbnails, previews, print, export).
pub fn render_page_scaled(dl: &DisplayList, scale: f32, alpha: bool) -> Result<Pixmap, mupdf::Error> {
    let b = dl.bounds();
    let w = ((b.x1 - b.x0) * scale).ceil().max(1.0) as i32;
    let h = ((b.y1 - b.y0) * scale).ceil().max(1.0) as i32;
    let ctm = Matrix::new(scale, 0.0, 0.0, scale, -b.x0 * scale, -b.y0 * scale);
    let mut pix = Pixmap::new_with_rect(&Colorspace::device_rgb(), IRect::new(0, 0, w, h), alpha)?;
    if alpha {
        pix.clear()?;
    } else {
        pix.clear_with(255)?;
    }
    {
        let dev = Device::from_pixmap(&pix)?;
        dl.run(&dev, &ctm, Rect::new(0.0, 0.0, w as f32, h as f32))?;
    }
    Ok(pix)
}

/// Tightly packed RGB rows (MuPDF may pad the stride).
pub fn packed_rgb(pix: &Pixmap) -> (u32, u32, Vec<u8>) {
    let (w, h) = (pix.width(), pix.height());
    let n = pix.n() as usize;
    let stride = pix.stride() as usize;
    let s = pix.samples();
    let mut out = Vec::with_capacity(w as usize * h as usize * 3);
    for y in 0..h as usize {
        let row = &s[y * stride..y * stride + w as usize * n];
        if n == 3 {
            out.extend_from_slice(row);
        } else {
            for px in row.chunks_exact(n) {
                out.extend_from_slice(&px[..3]);
            }
        }
    }
    (w, h, out)
}

pub fn encode_png(w: u32, h: u32, rgb: &[u8], channels: u8) -> Vec<u8> {
    let mut buf = Vec::with_capacity(rgb.len() / 3);
    {
        let mut enc = png::Encoder::new(&mut buf, w, h);
        enc.set_color(if channels == 4 { png::ColorType::Rgba } else { png::ColorType::Rgb });
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fastest);
        if let Ok(mut wr) = enc.write_header() {
            let _ = wr.write_image_data(rgb);
        }
    }
    buf
}

/// Uncompressed 24-bit BMP (top-down). Encoding is a byte shuffle, so it is the fastest format
/// to produce; the browser decodes it natively.
pub fn encode_bmp(w: u32, h: u32, rgb: &[u8]) -> Vec<u8> {
    let row = (w as usize * 3 + 3) & !3;
    let size = 54 + row * h as usize;
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(-(h as i32)).to_le_bytes()); // negative = top-down
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&((row * h as usize) as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    let pad = row - w as usize * 3;
    for y in 0..h as usize {
        let src = &rgb[y * w as usize * 3..(y + 1) * w as usize * 3];
        for px in src.chunks_exact(3) {
            out.push(px[2]);
            out.push(px[1]);
            out.push(px[0]);
        }
        out.extend(std::iter::repeat(0u8).take(pad));
    }
    out
}

pub fn tile_rect(page_w: f32, page_h: f32, scale: f32, tx: u32, ty: u32) -> Option<IRect> {
    let pw = (page_w * scale).ceil() as i32;
    let ph = (page_h * scale).ceil() as i32;
    let x0 = tx as i32 * TILE;
    let y0 = ty as i32 * TILE;
    if x0 >= pw || y0 >= ph {
        return None;
    }
    Some(IRect::new(x0, y0, (x0 + TILE).min(pw), (y0 + TILE).min(ph)))
}

/// Render + encode one tile, using and filling the cache.
pub fn produce_tile(h: &Arc<DocHandle>, k: TileKey) -> EResult<Arc<Vec<u8>>> {
    if let Some(v) = tile_cache().get(&k) {
        return Ok(v);
    }
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let t0 = Instant::now();
    let dl = h.display_list(k.page as usize)?;
    let t1 = t0.elapsed();
    let b = dl.bounds();
    let scale = k.scale_m as f32 / 1000.0;
    let r = tile_rect(b.x1 - b.x0, b.y1 - b.y0, scale, k.tx, k.ty).ok_or("tile outside page")?;
    let pix = render_tile(&dl, scale, r).map_err(super::err)?;
    let t2 = t0.elapsed();
    let (w, hh, rgb) = packed_rgb(&pix);
    let bytes = Arc::new(match k.fmt {
        Fmt::Png => encode_png(w, hh, &rgb, 3),
        Fmt::Bmp => encode_bmp(w, hh, &rgb),
    });
    if n < 6 {
        crate::perf::mark(&format!("tile p{} ({},{}) s{}: dlist {:?}, render {:?}, encode {:?}", k.page, k.tx, k.ty, k.scale_m, t1, t2 - t1, t0.elapsed() - t2));
    }
    // Only cache if the page wasn't edited while we rendered.
    if h.page_rev(k.page as usize) == k.rev {
        tile_cache().put(k, bytes.clone());
    }
    Ok(bytes)
}

pub struct Job {
    pub key: TileKey,
    pub respond: Box<dyn FnOnce(Option<Arc<Vec<u8>>>, &'static str) + Send>,
}

pub fn queue() -> &'static Sender<Job> {
    static Q: OnceLock<Sender<Job>> = OnceLock::new();
    Q.get_or_init(|| {
        let (tx, rx) = unbounded::<Job>();
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        let workers = n.saturating_sub(1).clamp(2, 4);
        for i in 0..workers {
            let rx: Receiver<Job> = rx.clone();
            std::thread::Builder::new()
                .name(format!("render-{i}"))
                .stack_size(4 << 20)
                .spawn(move || worker(rx))
                .expect("render worker");
        }
        tx
    })
}

fn worker(rx: Receiver<Job>) {
    while let Ok(job) = rx.recv() {
        let k = job.key;
        if !wanted(k.doc, k.page as usize) {
            (job.respond)(None, "skipped");
            continue;
        }
        let result = std::panic::catch_unwind(|| {
            let h = manager().get(k.doc)?;
            produce_tile(&h, k)
        });
        match result {
            Ok(Ok(bytes)) => (job.respond)(Some(bytes), "ok"),
            _ => (job.respond)(None, "error"),
        }
    }
}

/// Render the tiles that will be on screen first, before the UI asks (startup path).
pub fn prerender(h: Arc<DocHandle>, page: usize, scale: f32, rows: u32, fmt: Fmt) {
    let doc = h.id;
    let rev = h.page_rev(page);
    let sizes = match h.call(|st| st.sizes.clone()) {
        Ok(s) => s,
        Err(_) => return,
    };
    let Some(&[w, hgt]) = sizes.get(page) else { return };
    let cols = ((w * scale).ceil() as i32 + TILE - 1) / TILE;
    let total_rows = ((hgt * scale).ceil() as i32 + TILE - 1) / TILE;
    let t0 = Instant::now();
    for ty in 0..(rows as i32).min(total_rows) {
        for tx in 0..cols {
            let key = TileKey {
                doc,
                page: page as u32,
                rev,
                scale_m: (scale * 1000.0).round() as u32,
                tx: tx as u32,
                ty: ty as u32,
                fmt,
            };
            let _ = queue().send(Job { key, respond: Box::new(|_, _| {}) });
        }
    }
    crate::perf::mark(&format!("prerender queued page {page} in {:?}", t0.elapsed()));
}

/// Small fixed pool for whole-page renders (thumbnails, previews): never more than 2 threads,
/// however many thumbnails the sidebar asks for at once.
pub fn spawn_task(task: Box<dyn FnOnce() + Send>) {
    static Q: OnceLock<Sender<Box<dyn FnOnce() + Send>>> = OnceLock::new();
    let q = Q.get_or_init(|| {
        let (tx, rx) = unbounded::<Box<dyn FnOnce() + Send>>();
        for i in 0..2 {
            let rx = rx.clone();
            std::thread::Builder::new()
                .name(format!("thumb-{i}"))
                .stack_size(4 << 20)
                .spawn(move || {
                    while let Ok(t) = rx.recv() {
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(t));
                    }
                })
                .expect("thumb worker");
        }
        tx
    });
    let _ = q.send(task);
}
