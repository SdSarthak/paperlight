//! Organize: rotate, delete, reorder, duplicate, insert blank / from file, extract, split, crop.

use std::path::Path;

use mupdf::pdf::{InsertPdfOptions, InsertPosition, PageSelection, PdfDocument, PdfWriteOptions};
use mupdf::{Document, Rect, Size};

use super::annots::finish_op;
use super::{err, info, DocState, EResult};

fn refresh(st: &mut DocState) -> EResult<()> {
    st.sizes = info::page_sizes(&st.doc).map_err(err)?;
    Ok(())
}

pub fn rotate(st: &mut DocState, pages: &[usize], delta: i32) -> EResult<()> {
    st.doc.begin_operation("Rotate pages").map_err(err)?;
    let r = (|| -> EResult<()> {
        for &i in pages {
            let mut p = st.doc.load_pdf_page(i as i32).map_err(err)?;
            let cur = p.rotation().map_err(err)?;
            p.set_rotation((((cur + delta) % 360) + 360) % 360).map_err(err)?;
        }
        Ok(())
    })();
    finish_op(st, r)?;
    refresh(st)
}

pub fn delete(st: &mut DocState, pages: &[usize]) -> EResult<()> {
    if pages.len() >= st.page_count() {
        return Err("A PDF needs at least one page.".into());
    }
    st.doc.begin_operation("Delete pages").map_err(err)?;
    let r = st.doc.delete_pages(PageSelection::Pages(pages.to_vec())).map_err(err);
    finish_op(st, r)?;
    refresh(st)
}

/// Reorder so that new page i is old page order[i]. `order` must be a permutation.
pub fn reorder(st: &mut DocState, order: &[usize]) -> EResult<()> {
    let n = st.page_count();
    let mut check = order.to_vec();
    check.sort_unstable();
    if check != (0..n).collect::<Vec<_>>() {
        return Err("invalid page order".into());
    }
    st.doc.begin_operation("Reorder pages").map_err(err)?;
    let r = (|| -> EResult<()> {
        // `cur[k]` = original index of the page now at position k.
        let mut cur: Vec<usize> = (0..n).collect();
        for (target, &want) in order.iter().enumerate() {
            let src = cur.iter().position(|&x| x == want).ok_or("bad order")?;
            if src != target {
                st.doc.move_page(src, target).map_err(err)?;
                let v = cur.remove(src);
                cur.insert(target, v);
            }
        }
        Ok(())
    })();
    finish_op(st, r)?;
    refresh(st)
}

pub fn duplicate(st: &mut DocState, pages: &[usize]) -> EResult<()> {
    st.doc.begin_operation("Duplicate pages").map_err(err)?;
    let r = (|| -> EResult<()> {
        let mut sorted = pages.to_vec();
        sorted.sort_unstable();
        for &i in sorted.iter().rev() {
            st.doc.duplicate_page(i).map_err(err)?;
        }
        Ok(())
    })();
    finish_op(st, r)?;
    refresh(st)
}

pub fn insert_blank(st: &mut DocState, at: usize, size: Option<[f32; 2]>) -> EResult<()> {
    let sz = size.or_else(|| st.sizes.get(at.saturating_sub(1)).copied()).unwrap_or([595.0, 842.0]);
    st.doc.begin_operation("Insert blank page").map_err(err)?;
    let r = st.doc.new_page_at(at as i32, Size::new(sz[0], sz[1])).map(|_| ()).map_err(err);
    finish_op(st, r)?;
    refresh(st)
}

/// Open any supported file as a PDF document (converting non-PDF formats in memory).
pub fn open_as_pdf(path: &Path, password: Option<&str>) -> EResult<PdfDocument> {
    let p = path.to_string_lossy().into_owned();
    let mut doc = Document::open(p.as_str()).map_err(err)?;
    if doc.needs_password().map_err(err)? {
        let ok = password.map(|pw| doc.authenticate(pw).unwrap_or(false)).unwrap_or(false);
        if !ok {
            return Err(format!("{} is password protected.", path.display()));
        }
    }
    if doc.is_pdf() {
        PdfDocument::try_from(doc).map_err(err)
    } else {
        if doc.is_reflowable().unwrap_or(false) {
            let _ = doc.layout(595.0, 842.0, 11.0);
        }
        doc.convert_to_pdf(0, -1, 0).map_err(err)
    }
}

/// Insert all pages of another document before `at` (at == page_count appends).
pub fn insert_doc(st: &mut DocState, at: usize, src: &PdfDocument, pages: Option<Vec<usize>>) -> EResult<usize> {
    let n = st.page_count();
    let target = if at >= n { InsertPosition::Append } else { InsertPosition::Before(at) };
    st.doc.begin_operation("Insert pages").map_err(err)?;
    let r = st
        .doc
        .insert_pdf(
            src,
            InsertPdfOptions {
                source_pages: pages.map(PageSelection::Pages).unwrap_or(PageSelection::All),
                target,
                ..Default::default()
            },
        )
        .map(|res| res.page_count)
        .map_err(err);
    let count = finish_op(st, r)?;
    refresh(st)?;
    Ok(count)
}

pub fn replace(st: &mut DocState, page: usize, src: &PdfDocument, src_page: usize) -> EResult<()> {
    st.doc.begin_operation("Replace page").map_err(err)?;
    let r = (|| -> EResult<()> {
        st.doc
            .insert_pdf(
                src,
                InsertPdfOptions {
                    source_pages: PageSelection::Pages(vec![src_page]),
                    target: InsertPosition::Before(page),
                    ..Default::default()
                },
            )
            .map_err(err)?;
        st.doc.delete_pages(PageSelection::Pages(vec![page + 1])).map_err(err)?;
        Ok(())
    })();
    finish_op(st, r)?;
    refresh(st)
}

/// Write the given pages into a new PDF file.
pub fn extract_to(st: &mut DocState, pages: &[usize], dest: &Path) -> EResult<()> {
    let mut out = PdfDocument::new();
    out.insert_pdf(
        &st.doc,
        InsertPdfOptions { source_pages: PageSelection::Pages(pages.to_vec()), ..Default::default() },
    )
    .map_err(err)?;
    let mut opts = PdfWriteOptions::default();
    opts.set_garbage_level(3).set_compress(true);
    super::save::write_atomic(&out, dest, opts)
}

/// Split into several files. `ranges` are page index lists; files are named `<stem> (n).pdf`.
pub fn split(st: &mut DocState, ranges: &[Vec<usize>], dir: &Path, stem: &str) -> EResult<Vec<String>> {
    let mut files = Vec::new();
    for (i, r) in ranges.iter().enumerate() {
        if r.is_empty() {
            continue;
        }
        let name = format!("{stem} ({}).pdf", i + 1);
        let dest = dir.join(&name);
        extract_to(st, r, &dest)?;
        files.push(dest.to_string_lossy().into_owned());
    }
    Ok(files)
}

/// Crop pages to `rect` given in page space (points from the top-left of the visible page).
pub fn crop(st: &mut DocState, pages: &[usize], rect: [f32; 4]) -> EResult<()> {
    st.doc.begin_operation("Crop pages").map_err(err)?;
    let r = (|| -> EResult<()> {
        for &i in pages {
            let mut p = st.doc.load_pdf_page(i as i32).map_err(err)?;
            // MuPDF's pdf_set_page_box takes page-space coordinates and applies the inverse
            // page transform itself (verified by the crop round-trip test).
            let b = p.bounds().map_err(err)?;
            let rr = Rect::new(rect[0] + b.x0, rect[1] + b.y0, rect[2] + b.x0, rect[3] + b.y0);
            p.set_crop_box(rr).map_err(err)?;
        }
        Ok(())
    })();
    finish_op(st, r)?;
    refresh(st)
}

/// Merge several files into one new document (Combine). Non-PDF inputs are converted first
/// by the caller (Office files go through the office module).
pub fn combine(paths: &[std::path::PathBuf]) -> EResult<PdfDocument> {
    let mut out = PdfDocument::new();
    for p in paths {
        let src = open_as_pdf(p, None)?;
        out.insert_pdf(&src, InsertPdfOptions::default()).map_err(err)?;
    }
    Ok(out)
}
