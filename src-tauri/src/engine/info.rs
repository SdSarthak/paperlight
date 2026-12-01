//! Document-level information: page sizes (read from the page dictionaries, so a 1,000-page file
//! needs no page loading), outline, metadata, labels, attachments, permissions.

use mupdf::pdf::{PdfDocument, PdfObject};
use mupdf::{MetadataName, Outline};
use serde::Serialize;

use super::{err, DocState, EResult};

fn box_of(obj: &PdfObject, key: &str) -> Option<[f32; 4]> {
    let a = obj.get_dict_inheritable(key).ok()??;
    if !a.is_array().ok()? || a.len().ok()? < 4 {
        return None;
    }
    let mut v = [0f32; 4];
    for (i, slot) in v.iter_mut().enumerate() {
        *slot = a.get_array(i as i32).ok()??.as_float().ok()?;
    }
    Some([v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])])
}

/// Page sizes in page space (w, h in points, rotation applied).
pub fn page_sizes(doc: &PdfDocument) -> Result<Vec<[f32; 2]>, mupdf::Error> {
    let n = doc.page_count()?.max(0) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let size = match doc.find_page(i as i32) {
            Ok(obj) => {
                let mb = box_of(&obj, "MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
                let cb = box_of(&obj, "CropBox")
                    .map(|c| [c[0].max(mb[0]), c[1].max(mb[1]), c[2].min(mb[2]), c[3].min(mb[3])])
                    .filter(|c| c[2] > c[0] && c[3] > c[1])
                    .unwrap_or(mb);
                let unit = obj
                    .get_dict("UserUnit")
                    .ok()
                    .flatten()
                    .and_then(|u| u.as_float().ok())
                    .filter(|u| *u > 0.0)
                    .unwrap_or(1.0);
                let rot = obj
                    .get_dict_inheritable("Rotate")
                    .ok()
                    .flatten()
                    .and_then(|r| r.as_int().ok())
                    .unwrap_or(0);
                let rot = ((rot % 360) + 360) % 360;
                let (w, h) = ((cb[2] - cb[0]) * unit, (cb[3] - cb[1]) * unit);
                if rot == 90 || rot == 270 {
                    [h, w]
                } else {
                    [w, h]
                }
            }
            Err(_) => [612.0, 792.0],
        };
        out.push([round1(size[0].max(1.0)), round1(size[1].max(1.0))]);
    }
    Ok(out)
}

fn round1(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

#[derive(Serialize)]
pub struct DocInfo {
    pub id: u32,
    pub path: Option<String>,
    pub name: String,
    pub source_format: Option<String>,
    pub sizes: Vec<[f32; 2]>,
    pub page_revs: Vec<u64>,
    pub title: String,
    pub has_outline: bool,
    pub has_forms: bool,
    pub has_xfa: bool,
    pub is_encrypted: bool,
    pub permissions: Permissions,
    pub labels: Option<Vec<String>>,
    pub attachments: usize,
    pub can_undo: bool,
    pub can_redo: bool,
    /// downloaded from the internet (Mark-of-the-Web zone 3/4)
    pub from_internet: bool,
    pub origin: Option<String>,
    pub has_scripts: bool,
    pub scripts_enabled: bool,
}

#[derive(Serialize, Clone, Copy)]
pub struct Permissions {
    pub print: bool,
    pub copy: bool,
    pub modify: bool,
    pub annotate: bool,
    pub form: bool,
    pub assemble: bool,
}

pub fn permissions(doc: &PdfDocument) -> Permissions {
    use mupdf::pdf::Permission as P;
    let p = doc.permissions();
    Permissions {
        print: p.contains(P::PRINT),
        copy: p.contains(P::COPY),
        modify: p.contains(P::MODIFY),
        annotate: p.contains(P::ANNOTATE),
        form: p.contains(P::FORM),
        assemble: p.contains(P::ASSEMBLE),
    }
}

/// Page labels only when they differ from 1..n (cheap check on the first pages).
pub fn labels(doc: &PdfDocument, n: usize) -> Option<Vec<String>> {
    let has_rule = doc
        .catalog()
        .ok()
        .and_then(|c| c.get_dict("PageLabels").ok().flatten())
        .is_some();
    if !has_rule || n == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    let mut differs = false;
    for i in 0..n {
        let l = doc.page_label(i).unwrap_or_default();
        let l = if l.is_empty() { (i + 1).to_string() } else { l };
        if l != (i + 1).to_string() {
            differs = true;
        }
        out.push(l);
    }
    differs.then_some(out)
}

pub fn doc_info(st: &mut DocState, page_revs: Vec<u64>) -> EResult<DocInfo> {
    let doc = &st.doc;
    let title = doc.metadata(MetadataName::Title).unwrap_or_default();
    let has_outline = doc
        .catalog()
        .ok()
        .and_then(|c| c.get_dict("Outlines").ok().flatten())
        .and_then(|o| o.get_dict("First").ok().flatten())
        .is_some();
    let encryption = doc.metadata(MetadataName::Encryption).unwrap_or_default();
    let n = st.sizes.len();
    Ok(DocInfo {
        id: st.id,
        path: st.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
        name: st
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled.pdf".into()),
        source_format: st.source_format.clone(),
        sizes: st.sizes.clone(),
        page_revs,
        title,
        has_outline,
        has_forms: doc.has_acro_form().unwrap_or(false),
        has_xfa: doc.has_xfa_form().unwrap_or(false),
        is_encrypted: !encryption.is_empty() && encryption != "None",
        permissions: permissions(doc),
        labels: labels(doc, n),
        attachments: doc.embedded_files().map(|v| v.len()).unwrap_or(0),
        can_undo: doc.can_undo().unwrap_or(false),
        can_redo: doc.can_redo().unwrap_or(false),
        from_internet: st.zone.as_ref().map(|z| z.untrusted()).unwrap_or(false),
        origin: st.zone.as_ref().and_then(|z| z.host.clone()),
        has_scripts: has_scripts(doc),
        scripts_enabled: st.scripts_enabled,
    })
}

#[derive(Serialize)]
pub struct OutlineItem {
    pub title: String,
    pub page: Option<usize>,
    pub y: Option<f32>,
    pub uri: Option<String>,
    pub children: Vec<OutlineItem>,
}

fn convert_outline(items: &[Outline]) -> Vec<OutlineItem> {
    items
        .iter()
        .map(|o| OutlineItem {
            title: o.title.clone(),
            page: o.dest.map(|d| d.loc.page_number as usize),
            y: o.dest.and_then(|d| dest_y(&d)),
            uri: o.uri.clone().filter(|u| !u.starts_with('#')),
            children: convert_outline(&o.down),
        })
        .collect()
}

fn dest_y(d: &mupdf::link::LinkDestination) -> Option<f32> {
    use mupdf::DestinationKind as K;
    match d.kind {
        K::XYZ { top, .. } => top,
        K::FitH { top } | K::FitBH { top } => top,
        K::FitR { top, .. } => Some(top),
        _ => None,
    }
}

pub fn outline(st: &mut DocState) -> EResult<Vec<OutlineItem>> {
    let items = st.doc.outlines().map_err(err)?;
    Ok(convert_outline(&items))
}

#[derive(Serialize)]
pub struct Metadata {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    pub creator: String,
    pub producer: String,
    pub created: String,
    pub modified: String,
    pub format: String,
    pub encryption: String,
    pub page_count: usize,
    pub file_size: u64,
    pub path: Option<String>,
    pub page_size: Option<[f32; 2]>,
    pub fonts: Vec<String>,
}

pub fn metadata(st: &mut DocState) -> EResult<Metadata> {
    let d = &st.doc;
    let m = |n| d.metadata(n).unwrap_or_default();
    let file_size = st.path.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(0);
    Ok(Metadata {
        title: m(MetadataName::Title),
        author: m(MetadataName::Author),
        subject: m(MetadataName::Subject),
        keywords: m(MetadataName::Keywords),
        creator: m(MetadataName::Creator),
        producer: m(MetadataName::Producer),
        created: pdf_date(&m(MetadataName::CreationDate)),
        modified: pdf_date(&m(MetadataName::ModDate)),
        format: m(MetadataName::Format),
        encryption: m(MetadataName::Encryption),
        page_count: st.sizes.len(),
        file_size,
        path: st.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
        page_size: st.sizes.first().copied(),
        fonts: fonts(d, 50),
    })
}

/// Font names used on the first pages (bounded so big files stay fast).
fn fonts(doc: &PdfDocument, max_pages: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let n = doc.page_count().unwrap_or(0).max(0) as usize;
    for i in 0..n.min(max_pages) {
        let Ok(page) = doc.find_page(i as i32) else { continue };
        let Some(res) = page.get_dict_inheritable("Resources").ok().flatten() else { continue };
        let Some(fd) = res.get_dict("Font").ok().flatten() else { continue };
        for k in 0..fd.dict_len().unwrap_or(0) {
            if let Some(f) = fd.get_dict_val(k as i32).ok().flatten() {
                if let Some(base) = f.get_dict("BaseFont").ok().flatten() {
                    if let Ok(name) = base.as_name() {
                        let s = String::from_utf8_lossy(&name).to_string();
                        let s = match s.find('+') {
                            Some(i) if i == 6 => s[7..].to_string(),
                            _ => s,
                        };
                        if !out.contains(&s) {
                            out.push(s);
                        }
                    }
                }
            }
        }
    }
    out.sort();
    out
}

/// "D:20240131120000+01'00'" -> "2024-01-31 12:00".
pub fn pdf_date(s: &str) -> String {
    let t = s.trim_start_matches("D:");
    if t.len() >= 12 && t[..12].chars().all(|c| c.is_ascii_digit()) {
        format!("{}-{}-{} {}:{}", &t[0..4], &t[4..6], &t[6..8], &t[8..10], &t[10..12])
    } else if t.len() >= 8 && t[..8].chars().all(|c| c.is_ascii_digit()) {
        format!("{}-{}-{}", &t[0..4], &t[4..6], &t[6..8])
    } else {
        s.to_string()
    }
}

#[derive(Serialize)]
pub struct Attachment {
    pub name: String,
    pub filename: String,
    pub size: usize,
    pub mime: Option<String>,
}

pub fn attachments(st: &mut DocState) -> EResult<Vec<Attachment>> {
    let files = st.doc.embedded_files().map_err(err)?;
    Ok(files
        .into_iter()
        .map(|f| Attachment {
            filename: f.filename.clone().unwrap_or_else(|| f.name.clone()),
            name: f.name,
            size: f.size,
            mime: f.mime_type,
        })
        .collect())
}

pub fn save_attachment(st: &mut DocState, name: &str, dest: &str) -> EResult<()> {
    let bytes = st.doc.load_embedded_file(name).map_err(err)?.ok_or("attachment not found")?;
    std::fs::write(dest, bytes).map_err(err)
}

fn is_js_action(a: &PdfObject) -> bool {
    a.get_dict("S").ok().flatten().and_then(|s| s.as_name().ok()).map(|n| n == b"JavaScript").unwrap_or(false)
}

/// Does the document carry JavaScript (document scripts, open action, or field actions)?
pub fn has_scripts(doc: &PdfDocument) -> bool {
    let Ok(cat) = doc.catalog() else { return false };
    if cat.get_dict("Names").ok().flatten().and_then(|n| n.get_dict("JavaScript").ok().flatten()).is_some() {
        return true;
    }
    if cat.get_dict("OpenAction").ok().flatten().map(|a| is_js_action(&a)).unwrap_or(false) {
        return true;
    }
    let Some(fields) = cat.get_dict("AcroForm").ok().flatten().and_then(|f| f.get_dict("Fields").ok().flatten()) else {
        return false;
    };
    // breadth-first over the field tree, bounded
    let mut queue: Vec<PdfObject> = (0..fields.len().unwrap_or(0)).filter_map(|i| fields.get_array(i as i32).ok().flatten()).collect();
    let mut seen = 0;
    while let Some(f) = queue.pop() {
        seen += 1;
        if seen > 2000 {
            break;
        }
        if let Some(aa) = f.get_dict("AA").ok().flatten() {
            for k in ["K", "F", "V", "C"] {
                if aa.get_dict(k).ok().flatten().map(|a| is_js_action(&a)).unwrap_or(false) {
                    return true;
                }
            }
        }
        if let Some(kids) = f.get_dict("Kids").ok().flatten() {
            for i in 0..kids.len().unwrap_or(0) {
                if let Some(k) = kids.get_array(i as i32).ok().flatten() {
                    queue.push(k);
                }
            }
        }
    }
    false
}
