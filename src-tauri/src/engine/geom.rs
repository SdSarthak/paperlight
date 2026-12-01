//! Small geometry helpers shared by the engine. All coordinates crossing the IPC boundary are in
//! MuPDF "page space": points (1/72 in), origin at the top-left of the visible page, y down,
//! page rotation already applied. The UI multiplies by its zoom factor.

use mupdf::{Point, Quad, Rect};

pub type R4 = [f32; 4];
pub type Q8 = [f32; 8];

pub fn r4(r: &Rect) -> R4 {
    [round2(r.x0), round2(r.y0), round2(r.x1), round2(r.y1)]
}

pub fn rect(r: &R4) -> Rect {
    Rect::new(r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3]))
}

pub fn q8(q: &Quad) -> Q8 {
    [
        round2(q.ul.x),
        round2(q.ul.y),
        round2(q.ur.x),
        round2(q.ur.y),
        round2(q.ll.x),
        round2(q.ll.y),
        round2(q.lr.x),
        round2(q.lr.y),
    ]
}

pub fn quad(q: &Q8) -> Quad {
    Quad::new(
        Point::new(q[0], q[1]),
        Point::new(q[2], q[3]),
        Point::new(q[4], q[5]),
        Point::new(q[6], q[7]),
    )
}

pub fn quad_from_rect(r: &R4) -> Quad {
    let r = rect(r);
    Quad::new(
        Point::new(r.x0, r.y0),
        Point::new(r.x1, r.y0),
        Point::new(r.x0, r.y1),
        Point::new(r.x1, r.y1),
    )
}

pub fn quad_bbox(q: &Quad) -> Rect {
    let xs = [q.ul.x, q.ur.x, q.ll.x, q.lr.x];
    let ys = [q.ul.y, q.ur.y, q.ll.y, q.lr.y];
    Rect::new(
        xs.iter().cloned().fold(f32::INFINITY, f32::min),
        ys.iter().cloned().fold(f32::INFINITY, f32::min),
        xs.iter().cloned().fold(f32::NEG_INFINITY, f32::max),
        ys.iter().cloned().fold(f32::NEG_INFINITY, f32::max),
    )
}

pub fn pt(p: &[f32; 2]) -> Point {
    Point::new(p[0], p[1])
}

pub fn round2(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

pub fn intersects(a: &Rect, b: &Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// RGB 0..1 from "#rrggbb".
pub fn parse_hex(c: &str) -> Option<[f32; 3]> {
    let s = c.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([
        ((v >> 16) & 0xff) as f32 / 255.0,
        ((v >> 8) & 0xff) as f32 / 255.0,
        (v & 0xff) as f32 / 255.0,
    ])
}

pub fn to_hex(rgb: [f32; 3]) -> String {
    let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    format!("#{:02x}{:02x}{:02x}", c(rgb[0]), c(rgb[1]), c(rgb[2]))
}
