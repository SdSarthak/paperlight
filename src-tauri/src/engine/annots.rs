//! Annotations: list, create, update, move, delete. Every change runs inside one journal
//! operation so undo/redo works per user action.

use mupdf::pdf::annotation::{AnnotationBorderStyle, LineEndingStyle, PdfAnnotationType as T};
use mupdf::pdf::{PdfAnnotation, PdfDocument, PdfObject, PdfPage};
use mupdf::{Buffer, Image, Point, Rect};
use serde::{Deserialize, Serialize};

use super::geom::{parse_hex, q8, quad, round2, to_hex, Q8, R4};
use super::{err, DocState, EResult};
use mupdf::color::AnnotationColor;

#[derive(Serialize, Clone)]
pub struct AnnotInfo {
    pub id: i32,
    pub page: usize,
    pub kind: String,
    pub rect: R4,
    pub color: Option<String>,
    pub fill: Option<String>,
    pub opacity: f32,
    pub width: f32,
    pub contents: String,
    pub author: String,
    pub modified: String,
    pub quads: Vec<Q8>,
    pub vertices: Vec<[f32; 2]>,
    pub ink: Vec<Vec<[f32; 2]>>,
    pub line: Option<[f32; 4]>,
    pub line_end: Option<String>,
    pub line_start: Option<String>,
    pub icon: Option<String>,
    pub font_size: Option<f32>,
    pub text_color: Option<String>,
    /// true for Paperlight image stamps/signatures (moved by re-creating them)
    pub image: bool,
}

pub fn kind_name(t: T) -> &'static str {
    match t {
        T::Text => "Text",
        T::Link => "Link",
        T::FreeText => "FreeText",
        T::Line => "Line",
        T::Square => "Square",
        T::Circle => "Circle",
        T::Polygon => "Polygon",
        T::PolyLine => "PolyLine",
        T::Highlight => "Highlight",
        T::Underline => "Underline",
        T::Squiggly => "Squiggly",
        T::StrikeOut => "StrikeOut",
        T::Redact => "Redact",
        T::Stamp => "Stamp",
        T::Caret => "Caret",
        T::Ink => "Ink",
        T::Popup => "Popup",
        T::FileAttachment => "FileAttachment",
        T::Widget => "Widget",
        _ => "Other",
    }
}

fn color_hex(c: Option<AnnotationColor>) -> Option<String> {
    match c? {
        AnnotationColor::Gray(g) => Some(to_hex([g, g, g])),
        AnnotationColor::Rgb { red, green, blue } => Some(to_hex([red, green, blue])),
        AnnotationColor::Cmyk { cyan, magenta, yellow, key } => Some(to_hex([
            (1.0 - cyan) * (1.0 - key),
            (1.0 - magenta) * (1.0 - key),
            (1.0 - yellow) * (1.0 - key),
        ])),
    }
}

pub fn rgb(hex: &str) -> AnnotationColor {
    let c = parse_hex(hex).unwrap_or([1.0, 0.85, 0.0]);
    AnnotationColor::Rgb { red: c[0], green: c[1], blue: c[2] }
}

fn le_name(l: LineEndingStyle) -> Option<String> {
    match l {
        LineEndingStyle::None => None,
        LineEndingStyle::OpenArrow => Some("open".into()),
        LineEndingStyle::ClosedArrow => Some("closed".into()),
        _ => Some("other".into()),
    }
}

fn is_image_annot(a: &PdfAnnotation) -> bool {
    a.object()
        .get_dict("PLImage")
        .ok()
        .flatten()
        .map(|v| v.as_bool().unwrap_or(false))
        .unwrap_or(false)
}

pub fn info_of(a: &PdfAnnotation, page: usize, o: &Rect) -> EResult<AnnotInfo> {
    let t = a.r#type().map_err(err)?;
    let r = a.rect().map_err(err)?;
    let sh = |p: Point| [round2(p.x - o.x0), round2(p.y - o.y0)];
    let quads = if matches!(t, T::Highlight | T::Underline | T::Squiggly | T::StrikeOut | T::Redact) {
        a.quad_points()
            .unwrap_or_default()
            .iter()
            .map(|q| {
                let mut v = q8(q);
                for i in (0..8).step_by(2) {
                    v[i] -= o.x0;
                    v[i + 1] -= o.y0;
                }
                v
            })
            .collect()
    } else {
        Vec::new()
    };
    let vertices = if matches!(t, T::Polygon | T::PolyLine) {
        a.vertices().unwrap_or_default().into_iter().map(sh).collect()
    } else {
        Vec::new()
    };
    let ink = if t == T::Ink {
        a.ink_list().unwrap_or_default().into_iter().map(|s| s.into_iter().map(sh).collect()).collect()
    } else {
        Vec::new()
    };
    let (line, ls, le) = if t == T::Line {
        let (p, q) = a.line().map_err(err)?;
        let (s, e) = a.line_ending_styles().unwrap_or((LineEndingStyle::None, LineEndingStyle::None));
        let pp = sh(p);
        let qq = sh(q);
        (Some([pp[0], pp[1], qq[0], qq[1]]), le_name(s), le_name(e))
    } else {
        (None, None, None)
    };
    let (font_size, text_color) = if t == T::FreeText {
        match a.default_appearance().ok().flatten() {
            Some(da) => (Some(da.size), color_hex(da.color)),
            None => (None, None),
        }
    } else {
        (None, None)
    };
    let obj = a.object();
    let modified = obj
        .get_dict("M")
        .ok()
        .flatten()
        .and_then(|m| m.as_string().ok().map(|s| s.to_string()))
        .map(|s| super::info::pdf_date(&s))
        .unwrap_or_default();
    Ok(AnnotInfo {
        id: a.xref().map_err(err)?,
        page,
        kind: kind_name(t).to_string(),
        rect: [round2(r.x0 - o.x0), round2(r.y0 - o.y0), round2(r.x1 - o.x0), round2(r.y1 - o.y0)],
        color: color_hex(a.color().ok().flatten()),
        fill: color_hex(a.interior_color().ok().flatten()),
        opacity: a.opacity().unwrap_or(1.0),
        width: a.border_width().unwrap_or(1.0),
        contents: a.contents().ok().flatten().unwrap_or("").to_string(),
        author: a.author().ok().flatten().unwrap_or("").to_string(),
        modified,
        quads,
        vertices,
        ink,
        line,
        line_end: le,
        line_start: ls,
        icon: if matches!(t, T::Text | T::Stamp) { a.icon_name().ok().flatten().map(|s| s.to_string()) } else { None },
        font_size,
        text_color,
        image: is_image_annot(a),
    })
}

pub fn list_page(st: &mut DocState, page: usize) -> EResult<Vec<AnnotInfo>> {
    let p = st.doc.load_pdf_page(page as i32).map_err(err)?;
    let o = p.bounds().map_err(err)?;
    let mut out = Vec::new();
    for a in p.annotations() {
        let Ok(t) = a.r#type() else { continue };
        if matches!(t, T::Popup | T::Link | T::Widget) {
            continue;
        }
        if let Ok(i) = info_of(&a, page, &o) {
            out.push(i);
        }
    }
    Ok(out)
}

/// All annotations (comments sidebar). Bounded so a huge document stays responsive.
pub fn list_all(st: &mut DocState, max: usize) -> EResult<Vec<AnnotInfo>> {
    let mut out = Vec::new();
    for page in 0..st.page_count() {
        // Cheap pre-check on the page dictionary before loading the page.
        let has = st
            .doc
            .find_page(page as i32)
            .ok()
            .and_then(|o| o.get_dict("Annots").ok().flatten())
            .map(|a| a.len().unwrap_or(0) > 0)
            .unwrap_or(false);
        if !has {
            continue;
        }
        out.extend(list_page(st, page)?);
        if out.len() >= max {
            break;
        }
    }
    Ok(out)
}

#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NewAnnot {
    Markup { subtype: String, quads: Vec<Q8>, color: String, opacity: f32, #[serde(default)] contents: String },
    Note { at: [f32; 2], text: String, color: String, #[serde(default)] icon: Option<String> },
    FreeText {
        rect: R4,
        text: String,
        color: String,
        size: f32,
        #[serde(default)]
        font: Option<String>,
        #[serde(default)]
        fill: Option<String>,
        #[serde(default)]
        border: Option<String>,
    },
    Ink { strokes: Vec<Vec<[f32; 2]>>, color: String, width: f32, opacity: f32 },
    Shape { shape: String, rect: R4, color: String, #[serde(default)] fill: Option<String>, width: f32, opacity: f32 },
    Line { a: [f32; 2], b: [f32; 2], color: String, width: f32, opacity: f32, #[serde(default)] arrow_end: bool, #[serde(default)] arrow_start: bool },
    Polygon { points: Vec<[f32; 2]>, color: String, #[serde(default)] fill: Option<String>, width: f32, opacity: f32, closed: bool },
    Stamp { rect: R4, label: String, color: String },
    /// PNG bytes (base64) shown as a stamp: image stamps, typed/imported signatures.
    Image { rect: R4, #[serde(default)] png_base64: String, #[serde(default)] path: Option<String>, #[serde(default)] contents: String },
    Redact { #[serde(default)] quads: Vec<Q8>, #[serde(default)] rect: Option<R4> },
}

fn p_in(p: &[f32; 2], o: &Rect) -> Point {
    Point::new(p[0] + o.x0, p[1] + o.y0)
}

fn r_in(r: &R4, o: &Rect) -> Rect {
    let r = super::geom::rect(r);
    Rect::new(r.x0 + o.x0, r.y0 + o.y0, r.x1 + o.x0, r.y1 + o.y0)
}

fn q_in(q: &Q8, o: &Rect) -> mupdf::Quad {
    let mut v = *q;
    for i in (0..8).step_by(2) {
        v[i] += o.x0;
        v[i + 1] += o.y0;
    }
    quad(&v)
}

pub fn create(st: &mut DocState, page: usize, spec: &NewAnnot, author: &str) -> EResult<AnnotInfo> {
    let label = match spec {
        NewAnnot::Markup { subtype, .. } => match subtype.as_str() {
            "underline" => "Underline",
            "strikeout" => "Strikethrough",
            "squiggly" => "Squiggly underline",
            _ => "Highlight",
        },
        NewAnnot::Note { .. } => "Sticky note",
        NewAnnot::FreeText { .. } => "Text box",
        NewAnnot::Ink { .. } => "Drawing",
        NewAnnot::Shape { .. } => "Shape",
        NewAnnot::Line { .. } => "Line",
        NewAnnot::Polygon { .. } => "Polygon",
        NewAnnot::Stamp { .. } => "Stamp",
        NewAnnot::Image { .. } => "Image",
        NewAnnot::Redact { .. } => "Mark for redaction",
    };
    st.doc.begin_operation(label).map_err(err)?;
    let r = create_inner(&mut st.doc, page, spec, author);
    match r {
        Ok(i) => {
            st.doc.end_operation().map_err(err)?;
            Ok(i)
        }
        Err(e) => {
            let _ = st.doc.abandon_operation();
            Err(e)
        }
    }
}

fn create_inner(doc: &mut PdfDocument, page: usize, spec: &NewAnnot, author: &str) -> EResult<AnnotInfo> {
    let mut p = doc.load_pdf_page(page as i32).map_err(err)?;
    let o = p.bounds().map_err(err)?;
    let mut a = match spec {
        NewAnnot::Markup { subtype, quads, color, opacity, contents } => {
            let qs: Vec<mupdf::Quad> = quads.iter().map(|q| q_in(q, &o)).collect();
            let mut a = match subtype.as_str() {
                "underline" => p.add_underline_annotation(qs),
                "strikeout" => p.add_strikeout_annotation(qs),
                "squiggly" => p.add_squiggly_annotation(qs),
                _ => p.add_highlight_annotation(qs),
            }
            .map_err(err)?;
            a.set_color(rgb(color)).map_err(err)?;
            a.set_opacity(*opacity).map_err(err)?;
            if !contents.is_empty() {
                a.set_contents(contents).map_err(err)?;
            }
            a
        }
        NewAnnot::Note { at, text, color, icon } => {
            let pt = p_in(at, &o);
            let mut a = p
                .add_text_annotation(Rect::new(pt.x, pt.y, pt.x + 20.0, pt.y + 20.0), text)
                .map_err(err)?;
            a.set_color(rgb(color)).map_err(err)?;
            a.set_icon_name(icon.as_deref().unwrap_or("Comment")).map_err(err)?;
            a
        }
        NewAnnot::FreeText { rect, text, color, size, font, fill, border } => {
            let mut a = p.add_free_text_annotation(r_in(rect, &o), text).map_err(err)?;
            let f = match font.as_deref() {
                Some("serif") => "TiRo",
                Some("mono") => "Cour",
                _ => "Helv",
            };
            a.set_default_appearance(f, *size, Some(rgb(color))).map_err(err)?;
            match border {
                Some(b) => {
                    a.set_color(rgb(b)).map_err(err)?;
                    a.set_border_width(1.0).map_err(err)?;
                }
                None => {
                    a.set_border_width(0.0).map_err(err)?;
                }
            }
            if let Some(fl) = fill {
                a.set_interior_color(rgb(fl)).map_err(err)?;
            }
            a
        }
        NewAnnot::Ink { strokes, color, width, opacity } => {
            let s: Vec<Vec<Point>> = strokes.iter().map(|s| s.iter().map(|q| p_in(q, &o)).collect()).collect();
            let mut a = p.add_ink_annotation(s).map_err(err)?;
            a.set_color(rgb(color)).map_err(err)?;
            a.set_border_width(*width).map_err(err)?;
            a.set_opacity(*opacity).map_err(err)?;
            a
        }
        NewAnnot::Shape { shape, rect, color, fill, width, opacity } => {
            let rr = r_in(rect, &o);
            let mut a = if shape == "ellipse" { p.add_circle_annotation(rr) } else { p.add_rect_annotation(rr) }
                .map_err(err)?;
            a.set_color(rgb(color)).map_err(err)?;
            if let Some(f) = fill {
                a.set_interior_color(rgb(f)).map_err(err)?;
            }
            a.set_border_width(*width).map_err(err)?;
            a.set_opacity(*opacity).map_err(err)?;
            a
        }
        NewAnnot::Line { a: pa, b: pb, color, width, opacity, arrow_end, arrow_start } => {
            let mut a = p.add_line_annotation(p_in(pa, &o), p_in(pb, &o)).map_err(err)?;
            a.set_color(rgb(color)).map_err(err)?;
            a.set_border_width(*width).map_err(err)?;
            a.set_opacity(*opacity).map_err(err)?;
            let s = if *arrow_start { LineEndingStyle::OpenArrow } else { LineEndingStyle::None };
            let e = if *arrow_end { LineEndingStyle::OpenArrow } else { LineEndingStyle::None };
            a.set_line_ending_styles(s, e).map_err(err)?;
            if *arrow_end || *arrow_start {
                a.set_interior_color(rgb(color)).map_err(err)?;
            }
            a
        }
        NewAnnot::Polygon { points, color, fill, width, opacity, closed } => {
            let pts: Vec<Point> = points.iter().map(|q| p_in(q, &o)).collect();
            let mut a = if *closed { p.add_polygon_annotation(pts) } else { p.add_polyline_annotation(pts) }
                .map_err(err)?;
            a.set_color(rgb(color)).map_err(err)?;
            if let Some(f) = fill {
                a.set_interior_color(rgb(f)).map_err(err)?;
            }
            a.set_border_width(*width).map_err(err)?;
            a.set_opacity(*opacity).map_err(err)?;
            a
        }
        NewAnnot::Stamp { rect, label, color } => {
            let mut a = p.add_stamp_annotation(r_in(rect, &o), label).map_err(err)?;
            a.set_color(rgb(color)).map_err(err)?;
            a
        }
        NewAnnot::Image { rect, png_base64, path, contents } => {
            let bytes = match path {
                Some(p) => image_file_bytes(p)?,
                None => b64_decode(png_base64).ok_or("bad image data")?,
            };
            let rr = r_in(rect, &o);
            let mut a = p.create_annotation(T::Stamp).map_err(err)?;
            a.set_rect(rr).map_err(err)?;
            a.set_icon_name("Image").map_err(err)?;
            if !contents.is_empty() {
                a.set_contents(contents).map_err(err)?;
            }
            a.set_author(author).map_err(err)?;
            a.update().map_err(err)?;
            set_image_appearance(doc, &mut a, &rr, &bytes)?;
            return info_of(&a, page, &o);
        }
        NewAnnot::Redact { quads, rect } => {
            let mut a = if let Some(r) = rect {
                p.add_redact_annotation(r_in(r, &o)).map_err(err)?
            } else {
                let qs: Vec<mupdf::Quad> = quads.iter().map(|q| q_in(q, &o)).collect();
                p.add_redact_annotation(qs).map_err(err)?
            };
            a.set_color(AnnotationColor::Rgb { red: 0.85, green: 0.1, blue: 0.1 }).map_err(err)?;
            a
        }
    };
    a.set_author(author).map_err(err)?;
    a.update().map_err(err)?;
    let _ = p.update();
    info_of(&a, page, &o)
}

/// Give a stamp annotation an image appearance (/AP /N form XObject drawing the image).
fn set_image_appearance(doc: &mut PdfDocument, a: &mut PdfAnnotation, r: &Rect, png: &[u8]) -> EResult<()> {
    let img = Image::from_bytes(png).map_err(err)?;
    let img_obj = doc.add_image(&img).map_err(err)?;
    let (w, h) = (r.width(), r.height());
    let content = format!("q {w:.3} 0 0 {h:.3} 0 0 cm /Img Do Q");
    let mut dict = doc.new_dict().map_err(err)?;
    dict.dict_put("Type", PdfObject::new_name("XObject").map_err(err)?).map_err(err)?;
    dict.dict_put("Subtype", PdfObject::new_name("Form").map_err(err)?).map_err(err)?;
    let mut bbox = doc.new_array().map_err(err)?;
    for v in [0.0, 0.0, w, h] {
        bbox.array_push(PdfObject::new_real(v).map_err(err)?).map_err(err)?;
    }
    dict.dict_put("BBox", bbox).map_err(err)?;
    let mut xo = doc.new_dict().map_err(err)?;
    xo.dict_put("Img", img_obj).map_err(err)?;
    let mut res = doc.new_dict().map_err(err)?;
    res.dict_put("XObject", xo).map_err(err)?;
    dict.dict_put("Resources", res).map_err(err)?;
    let buf = Buffer::from_copied_bytes(content.as_bytes()).map_err(err)?;
    let stream = doc.add_stream(&buf, Some(&dict), false).map_err(err)?;
    let mut ap = doc.new_dict().map_err(err)?;
    ap.dict_put("N", stream).map_err(err)?;
    let mut obj = a.object();
    obj.dict_put("AP", ap).map_err(err)?;
    obj.dict_put("PLImage", PdfObject::new_bool(true)).map_err(err)?;
    Ok(())
}

/// PNG/JPEG bytes for an image file (other formats are converted to PNG).
pub fn image_file_bytes(p: &str) -> EResult<Vec<u8>> {
    let ext = std::path::Path::new(p).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if matches!(ext.as_str(), "png" | "jpg" | "jpeg") {
        return std::fs::read(p).map_err(err);
    }
    let img = image::open(p).map_err(|e| format!("Unsupported image: {e}"))?;
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).map_err(err)?;
    Ok(out)
}

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let s = s.split(',').last()?.trim();
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

pub fn find<'a>(p: &'a PdfPage, id: i32) -> Option<PdfAnnotation> {
    p.annotations().find(|a| a.xref().ok() == Some(id))
}

#[derive(Deserialize, Debug, Clone, Default)]
pub struct AnnotChanges {
    pub color: Option<String>,
    pub fill: Option<String>,
    #[serde(default)]
    pub clear_fill: bool,
    pub opacity: Option<f32>,
    pub width: Option<f32>,
    pub contents: Option<String>,
    pub font_size: Option<f32>,
    pub text_color: Option<String>,
    pub rect: Option<R4>,
    /// move by (dx, dy) in points — geometry-aware for ink/line/polygon/markup
    pub offset: Option<[f32; 2]>,
    pub icon: Option<String>,
}

pub fn update(st: &mut DocState, page: usize, id: i32, ch: &AnnotChanges) -> EResult<AnnotInfo> {
    st.doc.begin_operation("Edit comment").map_err(err)?;
    let r = (|| -> EResult<AnnotInfo> {
        let mut p = st.doc.load_pdf_page(page as i32).map_err(err)?;
        let o = p.bounds().map_err(err)?;
        let mut a = find(&p, id).ok_or("annotation not found")?;
        let t = a.r#type().map_err(err)?;
        if let Some(c) = &ch.color {
            a.set_color(rgb(c)).map_err(err)?;
        }
        if let Some(c) = &ch.fill {
            a.set_interior_color(rgb(c)).map_err(err)?;
        }
        if ch.clear_fill {
            let mut obj = a.object();
            let _ = obj.dict_delete("IC");
        }
        if let Some(v) = ch.opacity {
            a.set_opacity(v.clamp(0.05, 1.0)).map_err(err)?;
        }
        if let Some(v) = ch.width {
            a.set_border_width(v.max(0.0)).map_err(err)?;
            let _ = a.set_border_style(AnnotationBorderStyle::Solid);
        }
        if let Some(v) = &ch.contents {
            a.set_contents(v).map_err(err)?;
        }
        if let Some(v) = &ch.icon {
            a.set_icon_name(v).map_err(err)?;
        }
        if t == T::FreeText && (ch.font_size.is_some() || ch.text_color.is_some()) {
            let da = a.default_appearance().ok().flatten();
            let font = da.as_ref().map(|d| d.font_name.clone()).unwrap_or_else(|| "Helv".into());
            let size = ch.font_size.or(da.as_ref().map(|d| d.size)).unwrap_or(12.0);
            let color = ch.text_color.as_ref().map(|c| rgb(c)).or(da.and_then(|d| d.color));
            a.set_default_appearance(&font, size, color).map_err(err)?;
        }
        if let Some(r) = &ch.rect {
            a.set_rect(r_in(r, &o)).map_err(err)?;
        }
        if let Some([dx, dy]) = ch.offset {
            move_by(&mut a, t, dx, dy)?;
        }
        a.update().map_err(err)?;
        let _ = p.update();
        info_of(&a, page, &o)
    })();
    finish_op(st, r)
}

pub fn finish_op<T>(st: &mut DocState, r: EResult<T>) -> EResult<T> {
    match r {
        Ok(v) => {
            st.doc.end_operation().map_err(err)?;
            Ok(v)
        }
        Err(e) => {
            let _ = st.doc.abandon_operation();
            Err(e)
        }
    }
}

fn move_by(a: &mut PdfAnnotation, t: T, dx: f32, dy: f32) -> EResult<()> {
    let mv = |p: Point| Point::new(p.x + dx, p.y + dy);
    match t {
        T::Ink => {
            let ink: Vec<Vec<Point>> = a.ink_list().map_err(err)?.into_iter().map(|s| s.into_iter().map(mv).collect()).collect();
            a.set_ink_list(ink.iter().map(|s| s.iter().copied())).map_err(err)?;
        }
        T::Line => {
            let (p, q) = a.line().map_err(err)?;
            a.set_line(mv(p), mv(q)).map_err(err)?;
        }
        T::Polygon | T::PolyLine => {
            let v: Vec<Point> = a.vertices().map_err(err)?.into_iter().map(mv).collect();
            a.set_vertices(v).map_err(err)?;
        }
        T::Highlight | T::Underline | T::StrikeOut | T::Squiggly | T::Redact if a.has_quads().unwrap_or(false) => {
            let qs: Vec<mupdf::Quad> = a
                .quad_points()
                .map_err(err)?
                .into_iter()
                .map(|q| mupdf::Quad::new(mv(q.ul), mv(q.ur), mv(q.ll), mv(q.lr)))
                .collect();
            a.set_quad_points(qs).map_err(err)?;
        }
        _ => {
            let r = a.rect().map_err(err)?;
            a.set_rect(Rect::new(r.x0 + dx, r.y0 + dy, r.x1 + dx, r.y1 + dy)).map_err(err)?;
        }
    }
    Ok(())
}

pub fn delete(st: &mut DocState, page: usize, id: i32) -> EResult<()> {
    st.doc.begin_operation("Delete comment").map_err(err)?;
    let r = (|| -> EResult<()> {
        let mut p = st.doc.load_pdf_page(page as i32).map_err(err)?;
        let a = find(&p, id).ok_or("annotation not found")?;
        p.delete_annotation(a).map_err(err)?;
        let _ = p.update();
        Ok(())
    })();
    finish_op(st, r)
}

/// Apply every redaction mark in the document (true removal of the content underneath).
pub fn apply_redactions(st: &mut DocState) -> EResult<Vec<usize>> {
    use mupdf::pdf::annotation::{PdfRedactImageMethod, PdfRedactLineArtMethod, PdfRedactOptions, PdfRedactTextMethod};
    st.doc.begin_operation("Apply redactions").map_err(err)?;
    let r = (|| -> EResult<Vec<usize>> {
        let mut touched = Vec::new();
        for page in 0..st.page_count() {
            let has = st
                .doc
                .find_page(page as i32)
                .ok()
                .and_then(|o| o.get_dict("Annots").ok().flatten())
                .map(|a| a.len().unwrap_or(0) > 0)
                .unwrap_or(false);
            if !has {
                continue;
            }
            let mut p = st.doc.load_pdf_page(page as i32).map_err(err)?;
            let any = p.annotations().any(|a| a.r#type().ok() == Some(T::Redact));
            if !any {
                continue;
            }
            p.apply_redactions_with_options(PdfRedactOptions {
                black_boxes: true,
                image_method: PdfRedactImageMethod::Pixels,
                line_art: PdfRedactLineArtMethod::RemoveIfCovered,
                text: PdfRedactTextMethod::Remove,
            })
            .map_err(err)?;
            touched.push(page);
        }
        Ok(touched)
    })();
    finish_op(st, r)
}

/// Flatten: bake annotations and/or form fields into the page content.
pub fn flatten(st: &mut DocState, annots: bool, widgets: bool) -> EResult<()> {
    st.doc.begin_operation("Flatten").map_err(err)?;
    let r = st.doc.bake(annots, widgets).map_err(err);
    finish_op(st, r)
}
