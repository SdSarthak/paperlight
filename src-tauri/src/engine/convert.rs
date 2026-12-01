//! Conversions MuPDF handles itself: PDF -> images / text / HTML / DOCX (fallback writer),
//! embedded image extraction, and images / EPUB / XPS / CBZ -> PDF.

use std::path::{Path, PathBuf};

use mupdf::pdf::{InsertPdfOptions, PdfDocument};
use mupdf::text_page::TextPageFlags;
use mupdf::{Document, DocumentWriter, Matrix};

use super::{err, render, DocState, EResult};

fn out_name(dir: &Path, stem: &str, page: usize, total: usize, ext: &str) -> PathBuf {
    let width = total.to_string().len().max(2);
    dir.join(format!("{stem}-{:0width$}.{ext}", page + 1, width = width))
}

/// Render pages to PNG / JPG / TIFF files at `dpi`.
pub fn export_images(st: &mut DocState, pages: &[usize], dir: &Path, stem: &str, fmt: &str, dpi: u32) -> EResult<Vec<String>> {
    let scale = dpi.clamp(36, 1200) as f32 / 72.0;
    let total = st.page_count();
    let mut files = Vec::new();
    for &i in pages {
        let p = st.doc.load_page(i as i32).map_err(err)?;
        let dl = p.to_display_list(true).map_err(err)?;
        let pix = render::render_page_scaled(&dl, scale, false).map_err(err)?;
        let (w, h, rgb) = render::packed_rgb(&pix);
        let ext = match fmt {
            "jpg" | "jpeg" => "jpg",
            "tif" | "tiff" => "tif",
            _ => "png",
        };
        let path = out_name(dir, stem, i, total, ext);
        let img = image::RgbImage::from_raw(w, h, rgb).ok_or("image buffer error")?;
        match ext {
            "jpg" => {
                let f = std::fs::File::create(&path).map_err(err)?;
                let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 92);
                enc.encode_image(&img).map_err(err)?;
            }
            "tif" => img.save_with_format(&path, image::ImageFormat::Tiff).map_err(err)?,
            _ => img.save_with_format(&path, image::ImageFormat::Png).map_err(err)?,
        }
        files.push(path.to_string_lossy().into_owned());
    }
    Ok(files)
}

pub fn export_text(st: &mut DocState, dest: &Path) -> EResult<()> {
    let text = super::text::plain_text(st, 0, st.page_count())?;
    std::fs::write(dest, text.replace('\n', "\r\n")).map_err(err)
}

pub fn export_html(st: &mut DocState, dest: &Path) -> EResult<()> {
    let mut body = String::new();
    for i in 0..st.page_count() {
        let p = st.doc.load_page(i as i32).map_err(err)?;
        let tp = p.to_text_page(TextPageFlags::PRESERVE_IMAGES).map_err(err)?;
        body.push_str(&tp.to_html(i as i32, false).map_err(err)?);
        body.push('\n');
    }
    let title = st
        .path
        .as_ref()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Document".into());
    let html = format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{}</title>\n<style>body{{background:#eee;margin:0;padding:16px}} div[id^=page]{{background:#fff;margin:0 auto 16px;box-shadow:0 1px 4px rgba(0,0,0,.2);position:relative}}</style></head><body>\n{}</body></html>",
        html_escape(&title),
        body
    );
    std::fs::write(dest, html).map_err(err)
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// MuPDF's own DOCX writer (used when Word is not available).
pub fn export_docx_mupdf(st: &mut DocState, dest: &Path) -> EResult<()> {
    let d = dest.to_string_lossy().into_owned();
    let mut w = DocumentWriter::new(d.as_str(), "docx", "").map_err(err)?;
    for i in 0..st.page_count() {
        let p = st.doc.load_page(i as i32).map_err(err)?;
        let b = p.bounds().map_err(err)?;
        let wp = w.begin_page(b).map_err(err)?;
        p.run(&wp, &Matrix::IDENTITY).map_err(err)?;
        wp.end().map_err(err)?;
    }
    w.close().map_err(err)
}

/// Save every embedded image as its own file (original encoding where possible).
pub fn extract_images(st: &mut DocState, dir: &Path, stem: &str) -> EResult<Vec<String>> {
    let mut seen = std::collections::HashSet::new();
    let mut files = Vec::new();
    for i in 0..st.page_count() {
        let p = st.doc.load_pdf_page(i as i32).map_err(err)?;
        for info in p.images().unwrap_or_default() {
            if !seen.insert(info.xref) {
                continue;
            }
            let Ok(img) = st.doc.extract_image(info.xref) else { continue };
            let ext = match img.filter.as_deref() {
                Some("DCTDecode") => "jpg",
                Some("JPXDecode") => "jp2",
                _ => "png",
            };
            let path = dir.join(format!("{stem}-p{}-img{}.{ext}", i + 1, info.xref));
            if ext == "png" {
                // re-encode decoded pixels so every image opens anywhere
                let Ok(obj) = mupdf::Image::from_bytes(&img.encoded) else {
                    std::fs::write(&path, &img.encoded).map_err(err)?;
                    files.push(path.to_string_lossy().into_owned());
                    continue;
                };
                let Ok(pix) = obj.to_pixmap() else { continue };
                let (w, h, rgb) = render::packed_rgb(&pix);
                if let Some(im) = image::RgbImage::from_raw(w, h, rgb) {
                    im.save_with_format(&path, image::ImageFormat::Png).map_err(err)?;
                    files.push(path.to_string_lossy().into_owned());
                }
            } else {
                std::fs::write(&path, &img.encoded).map_err(err)?;
                files.push(path.to_string_lossy().into_owned());
            }
        }
    }
    Ok(files)
}

const MUPDF_IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "tif", "tiff", "bmp", "gif", "pnm", "pbm", "pgm", "ppm", "jxr"];

/// Images (one page each, multi-page TIFF expands), EPUB, XPS, CBZ, FB2, SVG -> one PDF.
pub fn files_to_pdf(paths: &[PathBuf]) -> EResult<PdfDocument> {
    let mut out = PdfDocument::new();
    for p in paths {
        let ext = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let src: PdfDocument = if ext == "webp" || ext == "avif" || ext == "ico" {
            // MuPDF has no WebP decoder: decode here and hand over a PNG.
            let img = image::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
            let mut png = Vec::new();
            img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(err)?;
            let d = Document::from_copied_bytes(&png, "png").map_err(err)?;
            d.convert_to_pdf(0, -1, 0).map_err(err)?
        } else if MUPDF_IMAGE_EXTS.contains(&ext.as_str()) || super::is_supported_ext(&ext) {
            super::pages::open_as_pdf(p, None)?
        } else {
            return Err(format!("{} is not a supported file type.", p.display()));
        };
        out.insert_pdf(&src, InsertPdfOptions::default()).map_err(err)?;
    }
    if out.page_count().unwrap_or(0) == 0 {
        return Err("Nothing to convert.".into());
    }
    Ok(out)
}
