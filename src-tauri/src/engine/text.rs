//! Text layer (selectable text over the rendered page), search and word lookup.

use mupdf::text_page::{TextBlockType, TextCharFlags, TextPageFlags};
use mupdf::{Quad, Rect};
use serde::Serialize;

use super::geom::{q8, quad_bbox, round2, to_hex, Q8, R4};
use super::{err, DocState, EResult};

#[derive(Serialize, Clone)]
pub struct TChar {
    pub c: char,
    /// bbox of the glyph quad
    pub b: R4,
}

#[derive(Serialize, Clone)]
pub struct TLine {
    pub t: String,
    pub b: R4,
    /// per-char boxes, 4 numbers each (x0,y0,x1,y1)
    pub c: Vec<f32>,
    pub size: f32,
    pub font: String,
    pub bold: bool,
    pub italic: bool,
    pub serif: bool,
    pub mono: bool,
    pub color: String,
    /// writing direction (1,0) for normal text
    pub dir: [f32; 2],
    pub block: usize,
}

#[derive(Serialize)]
pub struct PageText {
    pub page: usize,
    pub lines: Vec<TLine>,
    /// image blocks (for edit-image hit testing)
    pub images: Vec<R4>,
}

fn flags() -> TextPageFlags {
    TextPageFlags::PRESERVE_WHITESPACE | TextPageFlags::PRESERVE_IMAGES | TextPageFlags::ACCURATE_BBOXES
}

pub fn page_text(st: &mut DocState, page: usize) -> EResult<PageText> {
    let p = st.doc.load_page(page as i32).map_err(err)?;
    let b = p.bounds().map_err(err)?;
    let tp = p.to_text_page(flags()).map_err(err)?;
    let mut lines = Vec::new();
    let mut images = Vec::new();
    for (bi, block) in tp.blocks().enumerate() {
        match block.r#type() {
            TextBlockType::Image => {
                let r = block.bounds();
                images.push(off(&r, &b));
            }
            TextBlockType::Text => {
                for line in block.lines() {
                    let mut t = String::new();
                    let mut c = Vec::new();
                    let mut size = 0f32;
                    let mut font = String::new();
                    let (mut bold, mut italic, mut serif, mut mono) = (false, false, false, false);
                    let mut color = 0u32;
                    for ch in line.chars() {
                        let Some(v) = ch.char() else { continue };
                        let r = quad_bbox(&ch.quad());
                        let r = off(&r, &b);
                        t.push(v);
                        c.extend_from_slice(&r);
                        if size == 0.0 && !v.is_whitespace() {
                            size = ch.size();
                            color = ch.argb();
                            if let Some(f) = ch.font() {
                                font = f.name().to_string();
                                bold = f.is_bold();
                                italic = f.is_italic();
                                serif = f.is_serif();
                                mono = f.is_monospaced();
                            }
                            bold = bold || ch.flags().contains(TextCharFlags::BOLD);
                        }
                    }
                    if t.trim().is_empty() {
                        continue;
                    }
                    let lb = line.bounds();
                    let dir = line.dir();
                    lines.push(TLine {
                        t,
                        b: off(&lb, &b),
                        c,
                        size: round2(size),
                        font: clean_font_name(&font),
                        bold: bold || font.to_ascii_lowercase().contains("bold"),
                        italic: italic
                            || font.to_ascii_lowercase().contains("italic")
                            || font.to_ascii_lowercase().contains("oblique"),
                        serif,
                        mono,
                        color: to_hex([
                            ((color >> 16) & 0xff) as f32 / 255.0,
                            ((color >> 8) & 0xff) as f32 / 255.0,
                            (color & 0xff) as f32 / 255.0,
                        ]),
                        dir: [round2(dir.x), round2(dir.y)],
                        block: bi,
                    });
                }
            }
            _ => {}
        }
    }
    Ok(PageText { page, lines, images })
}

fn off(r: &Rect, b: &Rect) -> R4 {
    [round2(r.x0 - b.x0), round2(r.y0 - b.y0), round2(r.x1 - b.x0), round2(r.y1 - b.y0)]
}

pub fn clean_font_name(f: &str) -> String {
    match f.find('+') {
        Some(6) => f[7..].to_string(),
        _ => f.to_string(),
    }
}

#[derive(Serialize)]
pub struct Hit {
    pub page: usize,
    pub quads: Vec<Q8>,
    /// text around the hit for the results list
    pub before: String,
    pub text: String,
    pub after: String,
}

#[derive(Serialize)]
pub struct SearchChunk {
    pub hits: Vec<Hit>,
    pub next: Option<usize>,
    pub page_count: usize,
}

/// Search pages [from, from+count). The UI calls this repeatedly so results stream in and a new
/// search simply stops asking.
pub fn search(
    st: &mut DocState,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
    from: usize,
    count: usize,
    max_hits: usize,
) -> EResult<SearchChunk> {
    let n = st.page_count();
    let q: Vec<char> = if case_sensitive {
        query.chars().collect()
    } else {
        query.chars().flat_map(|c| c.to_lowercase()).collect()
    };
    let mut hits = Vec::new();
    if q.is_empty() {
        return Ok(SearchChunk { hits, next: None, page_count: n });
    }
    let end = (from + count).min(n);
    for page in from..end {
        let p = st.doc.load_page(page as i32).map_err(err)?;
        let b = p.bounds().map_err(err)?;
        let tp = p.to_text_page(TextPageFlags::PRESERVE_WHITESPACE | TextPageFlags::DEHYPHENATE).map_err(err)?;
        // Flatten the page into chars with boxes; line breaks become a single space.
        let mut chars: Vec<(char, Option<(Quad, usize)>)> = Vec::new();
        let mut line_no = 0usize;
        for block in tp.blocks() {
            if block.r#type() != TextBlockType::Text {
                continue;
            }
            for line in block.lines() {
                for ch in line.chars() {
                    if let Some(v) = ch.char() {
                        chars.push((v, Some((ch.quad(), line_no))));
                    }
                }
                chars.push((' ', None));
                line_no += 1;
            }
        }
        let norm: Vec<char> = chars
            .iter()
            .map(|(c, _)| {
                let c = if c.is_whitespace() { ' ' } else { *c };
                if case_sensitive { c } else { c.to_lowercase().next().unwrap_or(c) }
            })
            .collect();
        let mut i = 0;
        while i + q.len() <= norm.len() {
            if norm[i..i + q.len()] == q[..] {
                let is_word = |c: char| c.is_alphanumeric() || c == '_';
                let ok = !whole_word
                    || ((i == 0 || !is_word(norm[i - 1]))
                        && (i + q.len() == norm.len() || !is_word(norm[i + q.len()])));
                if ok {
                    // Merge char quads per line into one quad each.
                    let mut quads: Vec<Q8> = Vec::new();
                    let mut cur: Option<(usize, Rect)> = None;
                    for (_, info) in &chars[i..i + q.len()] {
                        if let Some((qd, ln)) = info {
                            let r = quad_bbox(qd);
                            cur = match cur {
                                Some((l, acc)) if l == *ln => Some((l, acc.union(&r))),
                                Some((_, acc)) => {
                                    quads.push(q8(&rect_quad(&acc, &b)));
                                    Some((*ln, r))
                                }
                                None => Some((*ln, r)),
                            };
                        }
                    }
                    if let Some((_, acc)) = cur {
                        quads.push(q8(&rect_quad(&acc, &b)));
                    }
                    let s: String = chars.iter().map(|c| c.0).collect::<String>();
                    let sc: Vec<char> = s.chars().collect();
                    let a = i.saturating_sub(30);
                    let z = (i + q.len() + 40).min(sc.len());
                    hits.push(Hit {
                        page,
                        quads,
                        before: sc[a..i].iter().collect::<String>().trim_start().to_string(),
                        text: sc[i..i + q.len()].iter().collect(),
                        after: sc[i + q.len()..z].iter().collect::<String>().trim_end().to_string(),
                    });
                    if hits.len() >= max_hits {
                        return Ok(SearchChunk { hits, next: Some(page + 1).filter(|p| *p < n), page_count: n });
                    }
                }
                i += q.len().max(1);
            } else {
                i += 1;
            }
        }
    }
    Ok(SearchChunk { hits, next: if end < n { Some(end) } else { None }, page_count: n })
}

fn rect_quad(r: &Rect, b: &Rect) -> Quad {
    let r = Rect::new(r.x0 - b.x0, r.y0 - b.y0, r.x1 - b.x0, r.y1 - b.y0);
    r.quad()
}

/// Plain text of the whole document or a page range (export, read aloud, copy all).
pub fn plain_text(st: &mut DocState, from: usize, to: usize) -> EResult<String> {
    let mut out = String::new();
    for i in from..to.min(st.page_count()) {
        let p = st.doc.load_page(i as i32).map_err(err)?;
        let tp = p.to_text_page(TextPageFlags::DEHYPHENATE).map_err(err)?;
        out.push_str(&tp.to_text().map_err(err)?);
        out.push('\n');
    }
    Ok(out)
}
