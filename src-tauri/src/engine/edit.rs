//! Content editing: edit text in place, add text, images, links, header/footer, page numbers,
//! watermark, and the invisible text layer written by OCR.

use mupdf::pdf::annotation::{PdfRedactImageMethod, PdfRedactLineArtMethod, PdfRedactOptions, PdfRedactTextMethod};
use mupdf::pdf::links::{LinkAction, PdfAction, PdfDestination, PdfLink};
use mupdf::pdf::page::InsertFontOptions;
use mupdf::pdf::{PdfDocument, PdfObject, PdfPage};
use mupdf::shape::{PdfColor, Shape, TextAlign, TextboxOptions};
use mupdf::{Buffer, DestinationKind, Font, Image, Matrix, Rect};
use serde::{Deserialize, Serialize};

use super::annots::finish_op;
use super::geom::{parse_hex, quad, round2, Q8, R4};
use super::{err, DocState, EResult};

/// Row-vector affine product: apply `a`, then `b`.
pub fn mul(a: &Matrix, b: &Matrix) -> Matrix {
    Matrix::new(
        a.a * b.a + a.b * b.c,
        a.a * b.b + a.b * b.d,
        a.c * b.a + a.d * b.c,
        a.c * b.b + a.d * b.d,
        a.e * b.a + a.f * b.c + b.e,
        a.e * b.b + a.f * b.d + b.f,
    )
}

fn inv_ctm(p: &PdfPage) -> EResult<(Matrix, Rect)> {
    let ctm = p.ctm().map_err(err)?;
    let inv = ctm.invert().ok_or("page transform is not invertible")?;
    let b = p.bounds().map_err(err)?;
    Ok((inv, b))
}

fn fmt(v: f32) -> String {
    let s = format!("{:.4}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s == "-0" { "0".into() } else { s }
}

fn cm(m: &Matrix) -> String {
    format!("{} {} {} {} {} {}", fmt(m.a), fmt(m.b), fmt(m.c), fmt(m.d), fmt(m.e), fmt(m.f))
}

// ---------- Windows font matching ----------

fn fonts_dir() -> std::path::PathBuf {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    std::path::Path::new(&windir).join("Fonts")
}

/// Pick a Windows font file for a PDF font name + style; None = use a Base-14 font.
pub fn windows_font(name: &str, bold: bool, italic: bool, serif: bool, mono: bool) -> Option<std::path::PathBuf> {
    let n = name.to_ascii_lowercase().replace([' ', '-', '_'], "");
    let families: [(&str, [&str; 4]); 13] = [
        ("calibri", ["calibri", "calibrib", "calibrii", "calibriz"]),
        ("cambria", ["cambria", "cambriab", "cambriai", "cambriaz"]),
        ("georgia", ["georgia", "georgiab", "georgiai", "georgiaz"]),
        ("verdana", ["verdana", "verdanab", "verdanai", "verdanaz"]),
        ("tahoma", ["tahoma", "tahomabd", "tahoma", "tahomabd"]),
        ("segoe", ["segoeui", "segoeuib", "segoeuii", "segoeuiz"]),
        ("consolas", ["consola", "consolab", "consolai", "consolaz"]),
        ("trebuchet", ["trebuc", "trebucbd", "trebucit", "trebucbi"]),
        ("garamond", ["GARA", "GARABD", "GARAIT", "GARABD"]),
        ("courier", ["cour", "courbd", "couri", "courbi"]),
        ("times", ["times", "timesbd", "timesi", "timesbi"]),
        ("arial", ["arial", "arialbd", "ariali", "arialbi"]),
        ("helvetica", ["arial", "arialbd", "ariali", "arialbi"]),
    ];
    let pick = |files: &[&str; 4]| {
        let idx = match (bold, italic) {
            (false, false) => 0,
            (true, false) => 1,
            (false, true) => 2,
            (true, true) => 3,
        };
        let f = fonts_dir().join(format!("{}.ttf", files[idx]));
        if f.exists() {
            Some(f)
        } else {
            let f0 = fonts_dir().join(format!("{}.ttf", files[0]));
            f0.exists().then_some(f0)
        }
    };
    for (key, files) in families.iter() {
        if n.contains(key) {
            return pick(files);
        }
    }
    let fallback = if mono {
        &families[9].1
    } else if serif {
        &families[10].1
    } else {
        &families[11].1
    };
    pick(fallback)
}

/// Base-14 short names used by MuPDF/PyMuPDF.
pub fn base14(family: &str, bold: bool, italic: bool) -> &'static str {
    match (family, bold, italic) {
        ("serif", false, false) => "tiro",
        ("serif", true, false) => "tibo",
        ("serif", false, true) => "tiit",
        ("serif", true, true) => "tibi",
        ("mono", false, false) => "cour",
        ("mono", true, false) => "cobo",
        ("mono", false, true) => "coit",
        ("mono", true, true) => "cobi",
        (_, false, false) => "helv",
        (_, true, false) => "hebo",
        (_, false, true) => "heit",
        (_, true, true) => "hebi",
    }
}

fn latin1_only(s: &str) -> bool {
    s.chars().all(|c| (c as u32) < 256)
}

#[derive(Deserialize, Debug, Clone)]
pub struct TextStyle {
    /// "sans" | "serif" | "mono" or a PDF font name (edit text keeps the original family)
    pub font: String,
    pub size: f32,
    pub color: String,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    /// 0 left, 1 center, 2 right
    #[serde(default)]
    pub align: u8,
    #[serde(default)]
    pub serif: bool,
    #[serde(default)]
    pub mono: bool,
}

/// Put a text box into the page content. Returns true if the text had to be shrunk to fit.
fn insert_textbox(doc: &mut PdfDocument, page: &mut PdfPage, rect: Rect, text: &str, style: &TextStyle) -> EResult<bool> {
    let family = match style.font.as_str() {
        "sans" | "serif" | "mono" => style.font.clone(),
        _ if style.mono => "mono".into(),
        _ if style.serif => "serif".into(),
        _ => "sans".into(),
    };
    // Base-14 fonts need no embedding (zero bytes) but only cover Latin-1; otherwise embed the
    // matching Windows font (subset on the next full save).
    let ttf: Option<Vec<u8>> = if latin1_only(text) && matches!(style.font.as_str(), "sans" | "serif" | "mono") {
        None
    } else {
        windows_font(&style.font, style.bold, style.italic, style.serif || family == "serif", style.mono || family == "mono")
            .and_then(|p| std::fs::read(p).ok())
    };
    let c = parse_hex(&style.color).unwrap_or([0.0, 0.0, 0.0]);
    let align = match style.align {
        1 => TextAlign::Center,
        2 => TextAlign::Right,
        _ => TextAlign::Left,
    };
    let mut size = style.size.max(1.0);
    let mut shrunk = false;
    for _ in 0..12 {
        let mut opts = TextboxOptions::default();
        opts.fontsize = size;
        opts.color = Some(PdfColor::Rgb(c));
        opts.align = align;
        match &ttf {
            Some(bytes) => {
                opts.fontname = format!("PL{}{}{}", family, if style.bold { "B" } else { "" }, if style.italic { "I" } else { "" });
                opts.fontfile = Some(bytes.as_slice());
                opts.simple = false;
            }
            None => opts.fontname = base14(&family, style.bold, style.italic).to_string(),
        }
        let mut shape = Shape::new(page).map_err(err)?;
        let rest = shape.insert_textbox(rect, text, &opts).map_err(err)?;
        if rest >= 0.0 || size <= 4.0 {
            shape.commit(doc, true).map_err(err)?;
            return Ok(shrunk);
        }
        // Doesn't fit: try a slightly smaller size (like Acrobat's auto-fit when editing).
        size *= 0.92;
        shrunk = true;
    }
    Err("The text does not fit in the box.".into())
}

pub fn add_text(st: &mut DocState, page: usize, rect: R4, text: &str, style: &TextStyle) -> EResult<()> {
    st.doc.begin_operation("Add text").map_err(err)?;
    let r = (|| -> EResult<()> {
        let mut p = st.doc.load_pdf_page(page as i32).map_err(err)?;
        let b = p.bounds().map_err(err)?;
        let rr = super::geom::rect(&rect);
        let rr = Rect::new(rr.x0 + b.x0, rr.y0 + b.y0, rr.x1 + b.x0, rr.y1 + b.y0);
        insert_textbox(&mut st.doc, &mut p, rr, text, style)?;
        Ok(())
    })();
    if r.is_ok() && !latin1_only(text) {
        st.needs_subset = true;
    }
    finish_op(st, r)
}

/// Remove only the glyphs under `quads` (images and drawings stay) on one page.
fn redact_text_only(doc: &mut PdfDocument, page: &mut PdfPage, quads: &[mupdf::Quad]) -> EResult<()> {
    if quads.is_empty() {
        return Ok(());
    }
    let _ = doc;
    let a = page.add_redact_annotation(quads.to_vec()).map_err(err)?;
    a.apply_redaction_with_options(PdfRedactOptions {
        black_boxes: false,
        image_method: PdfRedactImageMethod::None,
        line_art: PdfRedactLineArtMethod::None,
        text: PdfRedactTextMethod::Remove,
    })
    .map_err(err)?;
    Ok(())
}

#[derive(Deserialize, Debug, Clone)]
pub struct EditText {
    /// glyph quads of the original text being replaced (page space)
    pub quads: Vec<Q8>,
    /// box for the new text (page space)
    pub rect: R4,
    pub text: String,
    pub style: TextStyle,
}

/// Edit text in place: the original glyphs are removed (text-only redaction, so images and
/// drawings underneath stay) and the new text is set in the matched font, size and colour.
pub fn edit_text(st: &mut DocState, page: usize, e: &EditText) -> EResult<bool> {
    st.doc.begin_operation("Edit text").map_err(err)?;
    let r = (|| -> EResult<bool> {
        let mut p = st.doc.load_pdf_page(page as i32).map_err(err)?;
        let b = p.bounds().map_err(err)?;
        let qs: Vec<mupdf::Quad> = e
            .quads
            .iter()
            .filter(|q| {
                let r = crate::engine::geom::quad_bbox(&quad(q));
                r.width() > 0.2 && r.height() > 0.2
            })
            .map(|q| {
                let mut v = *q;
                for i in (0..8).step_by(2) {
                    v[i] += b.x0;
                    v[i + 1] += b.y0;
                }
                quad(&v)
            })
            .collect();
        redact_text_only(&mut st.doc, &mut p, &qs)?;
        let mut p = st.doc.load_pdf_page(page as i32).map_err(err)?;
        let rr = super::geom::rect(&e.rect);
        // Give the box room below so slightly longer text wraps instead of being cut.
        let rr = Rect::new(rr.x0 + b.x0, rr.y0 + b.y0, rr.x1 + b.x0 + 2.0, rr.y1 + b.y0 + e.style.size * 0.6);
        if e.text.trim().is_empty() {
            return Ok(false);
        }
        insert_textbox(&mut st.doc, &mut p, rr, &e.text, &e.style)
    })();
    if r.is_ok() {
        st.needs_subset = true;
    }
    finish_op(st, r)
}

/// Draw an image (PNG/JPEG bytes) into the page content at `rect` (page space).
pub fn add_image(st: &mut DocState, page: usize, rect: R4, bytes: &[u8]) -> EResult<()> {
    st.doc.begin_operation("Add image").map_err(err)?;
    let r = (|| -> EResult<()> {
        let mut p = st.doc.load_pdf_page(page as i32).map_err(err)?;
        let (inv, b) = inv_ctm(&p)?;
        let rr = super::geom::rect(&rect);
        let (x0, y0, x1, y1) = (rr.x0 + b.x0, rr.y0 + b.y0, rr.x1 + b.x0, rr.y1 + b.y0);
        // unit square (image space, y up) -> page space rect -> PDF space
        let m_page = Matrix::new(x1 - x0, 0.0, 0.0, -(y1 - y0), x0, y1);
        let m = mul(&m_page, &inv);
        let img = Image::from_bytes(bytes).map_err(|e| format!("Unsupported image: {e}"))?;
        let img_obj = st.doc.add_image(&img).map_err(err)?;
        let name = add_xobject_resource(&mut st.doc, &mut p, img_obj)?;
        p.wrap_contents(&mut st.doc).map_err(err)?;
        let content = format!("q {} cm /{name} Do Q\n", cm(&m));
        p.insert_contents(&mut st.doc, content.as_bytes(), true).map_err(err)?;
        Ok(())
    })();
    finish_op(st, r)
}

fn add_xobject_resource(doc: &mut PdfDocument, p: &mut PdfPage, obj: PdfObject) -> EResult<String> {
    let mut res = p.resources().map_err(err)?;
    let mut xo = match res.get_dict("XObject").map_err(err)? {
        Some(x) => x,
        None => {
            let d = doc.new_dict().map_err(err)?;
            res.dict_put("XObject", d).map_err(err)?;
            res.get_dict("XObject").map_err(err)?.ok_or("resource error")?
        }
    };
    let mut i = 0;
    loop {
        let name = format!("PLImg{i}");
        if xo.get_dict(name.as_str()).map_err(err)?.is_none() {
            xo.dict_put(name.as_str(), obj).map_err(err)?;
            return Ok(name);
        }
        i += 1;
    }
}

/// Remove images (only images) under `rect`.
pub fn delete_image_area(st: &mut DocState, page: usize, rect: R4) -> EResult<()> {
    st.doc.begin_operation("Delete image").map_err(err)?;
    let r = (|| -> EResult<()> {
        let mut p = st.doc.load_pdf_page(page as i32).map_err(err)?;
        let b = p.bounds().map_err(err)?;
        let rr = super::geom::rect(&rect);
        let rr = Rect::new(rr.x0 + b.x0, rr.y0 + b.y0, rr.x1 + b.x0, rr.y1 + b.y0);
        let a = p.add_redact_annotation(rr).map_err(err)?;
        a.apply_redaction_with_options(PdfRedactOptions {
            black_boxes: false,
            image_method: PdfRedactImageMethod::Remove,
            line_art: PdfRedactLineArtMethod::None,
            text: PdfRedactTextMethod::None,
        })
        .map_err(err)?;
        Ok(())
    })();
    finish_op(st, r)
}

// ---------- links ----------

#[derive(Serialize, Clone)]
pub struct LinkInfo {
    pub rect: R4,
    pub uri: Option<String>,
    pub page: Option<usize>,
    pub y: Option<f32>,
}

pub fn list_links(st: &mut DocState, page: usize) -> EResult<Vec<LinkInfo>> {
    let p = st.doc.load_page(page as i32).map_err(err)?;
    let b = p.bounds().map_err(err)?;
    let mut out = Vec::new();
    for l in p.links().map_err(err)? {
        let r = l.bounds;
        let (pg, y) = match l.dest {
            Some(d) => (Some(d.loc.page_number as usize), dest_y(&d)),
            None => (None, None),
        };
        let lower = l.uri.to_ascii_lowercase();
        let web = lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:");
        let uri = if pg.is_none() && web { Some(l.uri.clone()) } else { None };
        // Launch / file: / javascript: / remote-PDF actions are never offered as links.
        if pg.is_none() && uri.is_none() {
            continue;
        }
        out.push(LinkInfo {
            rect: [round2(r.x0 - b.x0), round2(r.y0 - b.y0), round2(r.x1 - b.x0), round2(r.y1 - b.y0)],
            uri,
            page: pg,
            y,
        });
    }
    Ok(out)
}

fn dest_y(d: &mupdf::link::LinkDestination) -> Option<f32> {
    match d.kind {
        DestinationKind::XYZ { top, .. } => top,
        DestinationKind::FitH { top } | DestinationKind::FitBH { top } => top,
        DestinationKind::FitR { top, .. } => Some(top),
        _ => None,
    }
}

pub fn add_link(st: &mut DocState, page: usize, rect: R4, uri: Option<String>, target_page: Option<usize>) -> EResult<()> {
    st.doc.begin_operation("Add link").map_err(err)?;
    let r = (|| -> EResult<()> {
        let mut p = st.doc.load_pdf_page(page as i32).map_err(err)?;
        let b = p.bounds().map_err(err)?;
        let rr = super::geom::rect(&rect);
        let bounds = Rect::new(rr.x0 + b.x0, rr.y0 + b.y0, rr.x1 + b.x0, rr.y1 + b.y0);
        let action = match (uri, target_page) {
            (Some(u), _) => {
                let u = if u.contains("://") || u.starts_with("mailto:") { u } else { format!("https://{u}") };
                LinkAction::Action(PdfAction::Uri(u))
            }
            (None, Some(tp)) => LinkAction::Dest(PdfDestination::Page { page: tp as u32, kind: DestinationKind::Fit }),
            _ => return Err("A link needs a web address or a page.".into()),
        };
        p.add_links(&mut st.doc, &[PdfLink { bounds, action }]).map_err(err)?;
        Ok(())
    })();
    finish_op(st, r)
}

/// Remove link annotations whose rectangle overlaps `rect` (page space).
pub fn remove_links(st: &mut DocState, page: usize, rect: R4) -> EResult<usize> {
    st.doc.begin_operation("Remove link").map_err(err)?;
    let r = (|| -> EResult<usize> {
        let p = st.doc.load_pdf_page(page as i32).map_err(err)?;
        let ctm = p.ctm().map_err(err)?;
        let b = p.bounds().map_err(err)?;
        let target = super::geom::rect(&rect);
        let target = Rect::new(target.x0 + b.x0, target.y0 + b.y0, target.x1 + b.x0, target.y1 + b.y0);
        let pobj = p.object();
        let Some(mut annots) = pobj.get_dict("Annots").map_err(err)? else { return Ok(0) };
        let mut removed = 0;
        let mut i = annots.len().map_err(err)? as i32 - 1;
        while i >= 0 {
            if let Some(a) = annots.get_array(i).map_err(err)? {
                let is_link = a.get_dict("Subtype").ok().flatten().and_then(|s| s.as_name().ok()).map(|n| n == b"Link").unwrap_or(false);
                if is_link {
                    if let Some(ra) = a.get_dict("Rect").ok().flatten() {
                        let v: Vec<f32> = (0..4).filter_map(|k| ra.get_array(k).ok().flatten().and_then(|x| x.as_float().ok())).collect();
                        if v.len() == 4 {
                            let r = Rect::new(v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])).transform(&ctm);
                            if super::geom::intersects(&r, &target) {
                                annots.array_delete(i).map_err(err)?;
                                removed += 1;
                            }
                        }
                    }
                }
            }
            i -= 1;
        }
        Ok(removed)
    })();
    finish_op(st, r)
}

// ---------- stamped text: header/footer, page numbers, watermark, OCR layer ----------

pub struct Run {
    pub text: String,
    /// baseline origin in page space
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub size: f32,
    /// horizontal scale in percent (Tz)
    pub hscale: f32,
}

fn winansi_hex(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2 + 2);
    out.push('<');
    for c in s.chars() {
        let b: u8 = match c as u32 {
            0x20..=0x7e | 0xa0..=0xff => c as u32 as u8,
            0x20ac => 0x80,
            0x2018 => 0x91,
            0x2019 => 0x92,
            0x201c => 0x93,
            0x201d => 0x94,
            0x2013 => 0x96,
            0x2014 => 0x97,
            0x2022 => 0x95,
            0x2026 => 0x85,
            _ => b'?',
        };
        out.push_str(&format!("{b:02X}"));
    }
    out.push('>');
    out
}

/// Width of `text` in points for a Base-14 font at `size`.
pub fn text_width(font: &Font, text: &str, size: f32) -> f32 {
    let mut w = 0.0;
    for c in text.chars() {
        if let Ok(g) = font.encode_character(c as i32) {
            w += font.advance_glyph(g).unwrap_or(0.5);
        }
    }
    w * size
}

pub fn base14_font(short: &str) -> Font {
    let full = match short {
        "tiro" => "Times-Roman",
        "tibo" => "Times-Bold",
        "cour" => "Courier",
        "cobo" => "Courier-Bold",
        "hebo" => "Helvetica-Bold",
        _ => "Helvetica",
    };
    Font::new(full).or_else(|_| Font::new("Helvetica")).expect("base14 font")
}

/// Write text runs into the page content in one BT/ET block.
pub fn draw_runs(
    doc: &mut PdfDocument,
    p: &mut PdfPage,
    runs: &[Run],
    font_short: &str,
    color: [f32; 3],
    opacity: f32,
    render_mode: i32,
) -> EResult<()> {
    if runs.is_empty() {
        return Ok(());
    }
    let (inv, b) = inv_ctm(p)?;
    let (fname, _, _) = p.insert_font(doc, &InsertFontOptions::new(font_short)).map_err(err)?;
    let gs = if opacity < 0.999 { p.register_ext_gstate(doc, Some(opacity), Some(opacity)).map_err(err)? } else { None };
    let mut c = String::from("q\n");
    if let Some(g) = gs {
        c.push_str(&format!("{g} gs\n"));
    }
    c.push_str(&format!("{} {} {} rg {} {} {} RG\nBT\n{render_mode} Tr\n", fmt(color[0]), fmt(color[1]), fmt(color[2]), fmt(color[0]), fmt(color[1]), fmt(color[2])));
    for r in runs {
        let (s, co) = (r.angle.to_radians().sin(), r.angle.to_radians().cos());
        let m_page = Matrix::new(co, -s, -s, -co, r.x + b.x0, r.y + b.y0);
        let m = mul(&m_page, &inv);
        c.push_str(&format!("{fname} {} Tf {} Tz {} Tm {} Tj\n", fmt(r.size), fmt(r.hscale), cm(&m), winansi_hex(&r.text)));
    }
    c.push_str("ET\nQ\n");
    p.wrap_contents(doc).map_err(err)?;
    p.insert_contents(doc, c.as_bytes(), true).map_err(err)?;
    Ok(())
}

#[derive(Deserialize, Debug, Clone)]
pub struct Stamp {
    /// "header" | "footer" | "page_numbers" | "watermark"
    pub kind: String,
    /// text; for page numbers a pattern with {n} and {total}
    pub text: String,
    /// "left" | "center" | "right"
    #[serde(default)]
    pub align: String,
    pub size: f32,
    pub color: String,
    #[serde(default = "one")]
    pub opacity: f32,
    #[serde(default)]
    pub margin: f32,
    /// watermark angle in degrees
    #[serde(default)]
    pub angle: f32,
    #[serde(default)]
    pub font: String,
    /// pages to stamp; empty = all
    #[serde(default)]
    pub pages: Vec<usize>,
    #[serde(default = "one_u")]
    pub start: usize,
}

fn one() -> f32 {
    1.0
}
fn one_u() -> usize {
    1
}

pub fn stamp(st: &mut DocState, s: &Stamp) -> EResult<Vec<usize>> {
    let label = match s.kind.as_str() {
        "watermark" => "Add watermark",
        "page_numbers" => "Add page numbers",
        "header" => "Add header",
        _ => "Add footer",
    };
    st.doc.begin_operation(label).map_err(err)?;
    let pages: Vec<usize> = if s.pages.is_empty() { (0..st.page_count()).collect() } else { s.pages.clone() };
    let total = st.page_count();
    let short = base14(if s.font.is_empty() { "sans" } else { &s.font }, false, false);
    let font = base14_font(short);
    let color = parse_hex(&s.color).unwrap_or([0.0, 0.0, 0.0]);
    let r = (|| -> EResult<()> {
        for (k, &i) in pages.iter().enumerate() {
            let [w, h] = st.sizes[i];
            let text = s
                .text
                .replace("{n}", &(s.start + k).to_string())
                .replace("{total}", &(total + s.start - 1).to_string())
                .replace("{page}", &(i + 1).to_string());
            let tw = text_width(&font, &text, s.size);
            let margin = if s.margin > 0.0 { s.margin } else { 28.0 };
            let run = if s.kind == "watermark" {
                let a = if s.angle == 0.0 { 45.0f32 } else { s.angle };
                let (sn, co) = (a.to_radians().sin(), a.to_radians().cos());
                // centre the text on the page: origin = centre - w/2 * xdir - 0.35*size * updir
                let (cx, cy) = (w / 2.0, h / 2.0);
                let (xd, yd) = ((co, -sn), (-sn, -co));
                Run {
                    text,
                    x: cx - tw / 2.0 * xd.0 - 0.35 * s.size * yd.0,
                    y: cy - tw / 2.0 * xd.1 - 0.35 * s.size * yd.1,
                    angle: a,
                    size: s.size,
                    hscale: 100.0,
                }
            } else {
                let y = if s.kind == "header" { margin + s.size * 0.75 } else { h - margin };
                let x = match s.align.as_str() {
                    "left" => margin,
                    "right" => w - margin - tw,
                    _ => (w - tw) / 2.0,
                };
                Run { text, x, y, angle: 0.0, size: s.size, hscale: 100.0 }
            };
            let mut p = st.doc.load_pdf_page(i as i32).map_err(err)?;
            draw_runs(&mut st.doc, &mut p, &[run], short, color, s.opacity.clamp(0.05, 1.0), 0)?;
        }
        Ok(())
    })();
    finish_op(st, r)?;
    Ok(pages)
}

/// Write recognised words as invisible text (render mode 3) so the page becomes searchable.
pub fn write_ocr_words(st: &mut DocState, page: usize, words: &[(String, R4)]) -> EResult<usize> {
    let font = base14_font("helv");
    let runs: Vec<Run> = words
        .iter()
        .filter(|(t, _)| !t.trim().is_empty())
        .map(|(t, r)| {
            let h = (r[3] - r[1]).max(1.0);
            let size = h * 0.92;
            let natural = text_width(&font, t, size).max(0.1);
            Run {
                text: t.clone(),
                x: r[0],
                y: r[3] - h * 0.2,
                angle: 0.0,
                size,
                hscale: ((r[2] - r[0]) / natural * 100.0).clamp(10.0, 1000.0),
            }
        })
        .collect();
    let n = runs.len();
    let mut p = st.doc.load_pdf_page(page as i32).map_err(err)?;
    draw_runs(&mut st.doc, &mut p, &runs, "helv", [0.0, 0.0, 0.0], 1.0, 3)?;
    Ok(n)
}

pub fn has_text(st: &mut DocState, page: usize) -> bool {
    st.doc
        .load_page(page as i32)
        .and_then(|p| p.to_text_page(mupdf::text_page::TextPageFlags::empty()))
        .map(|t| t.blocks().any(|b| b.r#type() == mupdf::text_page::TextBlockType::Text && b.lines().any(|l| l.chars().any(|c| c.char().map(|c| !c.is_whitespace()).unwrap_or(false)))))
        .unwrap_or(false)
}

#[allow(dead_code)]
fn _unused(_: Buffer) {}
