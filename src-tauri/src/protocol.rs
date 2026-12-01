//! The `plt` URI scheme (http://plt.localhost/...) serving page tiles and thumbnails.
//!   /t/{doc}/{page}/{rev}/{scale_m}/{tx}/{ty}.{png|bmp}   one tile (TILE x TILE device px)
//!   /p/{doc}/{page}/{rev}/{width}.png                       whole page at a pixel width
//! URLs carry the page revision, so a changed page simply gets new URLs.

use std::sync::Arc;

use tauri::http::{Request, Response, StatusCode};

use crate::engine::render::{self, Fmt, Job, TileKey};
use crate::engine::{manager, render::tile_cache};

fn respond(status: StatusCode, mime: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Cache-Control", "no-store")
        .header("Access-Control-Allow-Origin", "*")
        .body(body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

fn mime(f: Fmt) -> &'static str {
    match f {
        Fmt::Png => "image/png",
        Fmt::Bmp => "image/bmp",
    }
}

static SEEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn handle(request: Request<Vec<u8>>, responder: tauri::UriSchemeResponder) {
    let path = request.uri().path().to_string();
    let n = SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if n < 3 {
        crate::perf::mark(&format!("plt request #{n}: {path}"));
    }
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match parts.first().copied() {
        Some("t") if parts.len() == 7 => {
            let last = parts[6];
            let (ty, ext) = last.split_once('.').unwrap_or((last, "png"));
            let fmt = if ext == "bmp" { Fmt::Bmp } else { Fmt::Png };
            let num = |s: &str| s.parse::<u64>().ok();
            let (Some(doc), Some(page), Some(rev), Some(scale_m), Some(tx), Some(ty)) =
                (num(parts[1]), num(parts[2]), num(parts[3]), num(parts[4]), num(parts[5]), num(ty))
            else {
                responder.respond(respond(StatusCode::BAD_REQUEST, "text/plain", b"bad tile".to_vec()));
                return;
            };
            let key = TileKey {
                doc: doc as u32,
                page: page as u32,
                rev,
                scale_m: (scale_m as u32).clamp(10, 40_000),
                tx: tx as u32,
                ty: ty as u32,
                fmt,
            };
            if let Some(bytes) = tile_cache().get(&key) {
                responder.respond(respond(StatusCode::OK, mime(fmt), bytes.as_ref().clone()));
                return;
            }
            let job = Job {
                key,
                respond: Box::new(move |bytes: Option<Arc<Vec<u8>>>, why: &'static str| match bytes {
                    Some(b) => {
                        if n < 3 {
                            crate::perf::mark(&format!("plt tile #{n} rendered ({} bytes)", b.len()));
                        }
                        responder.respond(respond(StatusCode::OK, mime(fmt), b.as_ref().clone()))
                    }
                    None => {
                        let code = if why == "skipped" { StatusCode::NO_CONTENT } else { StatusCode::INTERNAL_SERVER_ERROR };
                        responder.respond(respond(code, "text/plain", why.as_bytes().to_vec()))
                    }
                }),
            };
            let _ = render::queue().send(job);
        }
        Some("p") if parts.len() == 5 => {
            let last = parts[4];
            let w = last.split_once('.').map(|x| x.0).unwrap_or(last);
            let num = |s: &str| s.parse::<u64>().ok();
            let (Some(doc), Some(page), Some(_rev), Some(width)) = (num(parts[1]), num(parts[2]), num(parts[3]), num(w)) else {
                responder.respond(respond(StatusCode::BAD_REQUEST, "text/plain", b"bad page".to_vec()));
                return;
            };
            render::spawn_task(Box::new(move || {
                let r = std::panic::catch_unwind(|| -> Result<Vec<u8>, String> {
                    let h = manager().get(doc as u32)?;
                    let dl = h.display_list(page as usize)?;
                    let b = dl.bounds();
                    let scale = (width.clamp(16, 4000) as f32) / (b.x1 - b.x0).max(1.0);
                    let pix = render::render_page_scaled(&dl, scale, false).map_err(|e| e.to_string())?;
                    let (w, h, rgb) = render::packed_rgb(&pix);
                    Ok(render::encode_png(w, h, &rgb, 3))
                });
                match r {
                    Ok(Ok(bytes)) => responder.respond(respond(StatusCode::OK, "image/png", bytes)),
                    _ => responder.respond(respond(StatusCode::INTERNAL_SERVER_ERROR, "text/plain", b"render failed".to_vec())),
                }
            }));
        }
        _ => responder.respond(respond(StatusCode::NOT_FOUND, "text/plain", b"not found".to_vec())),
    }
}
