//! OCR with the engine built into Windows (Windows.Media.Ocr): no download, no extra size.
//! Pages are rendered at ~300 dpi, recognised, and the words are written back as invisible text.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

use crate::commands::blocking;
use crate::engine::{self, manager, render, EResult};

fn cancel_flag() -> &'static AtomicBool {
    static C: OnceLock<AtomicBool> = OnceLock::new();
    C.get_or_init(|| AtomicBool::new(false))
}

#[derive(Serialize)]
pub struct OcrLang {
    pub tag: String,
    pub name: String,
}

#[tauri::command]
pub fn ocr_languages() -> EResult<Vec<OcrLang>> {
    let langs = OcrEngine::AvailableRecognizerLanguages().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for l in langs {
        out.push(OcrLang {
            tag: l.LanguageTag().map(|t| t.to_string()).unwrap_or_default(),
            name: l.DisplayName().map(|t| t.to_string()).unwrap_or_default(),
        });
    }
    Ok(out)
}

#[derive(Serialize, Clone)]
struct Progress {
    id: u32,
    done: usize,
    total: usize,
    page: usize,
    words: usize,
    skipped: bool,
}

#[derive(Serialize)]
pub struct OcrResult {
    pub pages_done: usize,
    pub pages_skipped: usize,
    pub words: usize,
    pub cancelled: bool,
    pub change: Option<engine::ChangeSet>,
}

/// Recognise one page image (BGRA) -> words with boxes in pixel space.
fn recognise(engine: &OcrEngine, w: u32, h: u32, bgra: &[u8]) -> EResult<Vec<(String, [f32; 4])>> {
    let writer = DataWriter::new().map_err(|e| e.to_string())?;
    writer.WriteBytes(bgra).map_err(|e| e.to_string())?;
    let buf = writer.DetachBuffer().map_err(|e| e.to_string())?;
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(&buf, BitmapPixelFormat::Bgra8, w as i32, h as i32).map_err(|e| e.to_string())?;
    let result = engine.RecognizeAsync(&bmp).map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
    let mut words = Vec::new();
    for line in result.Lines().map_err(|e| e.to_string())? {
        for word in line.Words().map_err(|e| e.to_string())? {
            let t = word.Text().map(|t| t.to_string()).unwrap_or_default();
            let r = word.BoundingRect().map_err(|e| e.to_string())?;
            words.push((t, [r.X, r.Y, r.X + r.Width, r.Y + r.Height]));
        }
    }
    Ok(words)
}

#[tauri::command]
pub fn ocr_cancel() {
    cancel_flag().store(true, Ordering::SeqCst);
}

/// OCR the given pages (empty = all). Pages that already contain text are skipped unless
/// `force` is set.
#[tauri::command]
pub async fn ocr_run(app: AppHandle, id: u32, pages: Vec<usize>, lang: Option<String>, force: bool) -> EResult<OcrResult> {
    cancel_flag().store(false, Ordering::SeqCst);
    blocking(move || {
        let engine = match lang.filter(|l| !l.is_empty()) {
            Some(tag) => {
                let l = Language::CreateLanguage(&HSTRING::from(tag)).map_err(|e| e.to_string())?;
                OcrEngine::TryCreateFromLanguage(&l).map_err(|e| e.to_string())?
            }
            None => OcrEngine::TryCreateFromUserProfileLanguages().map_err(|e| e.to_string())?,
        };
        let max_dim = OcrEngine::MaxImageDimension().unwrap_or(4000).min(5000) as f32;
        let h = manager().get(id)?;
        let total_pages = h.call(|st| st.page_count())?;
        let list: Vec<usize> = if pages.is_empty() { (0..total_pages).collect() } else { pages };
        let total = list.len();
        let (mut done, mut skipped, mut words_total) = (0usize, 0usize, 0usize);
        let mut touched = Vec::new();
        let mut began = false;
        for (k, &page) in list.iter().enumerate() {
            if cancel_flag().load(Ordering::SeqCst) {
                break;
            }
            if !force && h.call(move |st| engine::edit::has_text(st, page))? {
                skipped += 1;
                let _ = app.emit("ocr-progress", Progress { id, done: k + 1, total, page, words: 0, skipped: true });
                continue;
            }
            let dl = h.display_list(page)?;
            let b = dl.bounds();
            let (pw, ph) = (b.x1 - b.x0, b.y1 - b.y0);
            let scale = (300.0 / 72.0f32).min(max_dim / pw.max(ph));
            let pix = render::render_page_scaled(&dl, scale, false).map_err(|e| e.to_string())?;
            let (w, hh, rgb) = render::packed_rgb(&pix);
            let mut bgra = Vec::with_capacity(rgb.len() / 3 * 4);
            for px in rgb.chunks_exact(3) {
                bgra.extend_from_slice(&[px[2], px[1], px[0], 255]);
            }
            let words = recognise(&engine, w, hh, &bgra)?;
            let words: Vec<(String, [f32; 4])> = words
                .into_iter()
                .map(|(t, r)| (t, [r[0] / scale, r[1] / scale, r[2] / scale, r[3] / scale]))
                .collect();
            let n = words.len();
            if n > 0 {
                let first = !began;
                began = true;
                h.call(move |st| -> EResult<()> {
                    // One undo step for the whole OCR run: open it on the first page, close at the end.
                    if first {
                        st.doc.begin_operation("Recognize text").map_err(engine::err)?;
                    }
                    engine::edit::write_ocr_words(st, page, &words).map(|_| ())
                })??;
                touched.push(page);
            }
            words_total += n;
            done += 1;
            let _ = app.emit("ocr-progress", Progress { id, done: k + 1, total, page, words: n, skipped: false });
        }
        let cancelled = cancel_flag().load(Ordering::SeqCst);
        let change = if began {
            h.call(|st| st.doc.end_operation().map_err(engine::err))??;
            let n = h.call(|st| st.page_count())?;
            Some(h.touch(Some(&touched), n))
        } else {
            None
        };
        Ok(OcrResult { pages_done: done, pages_skipped: skipped, words: words_total, cancelled, change })
    })
    .await
}
