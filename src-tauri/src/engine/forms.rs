//! AcroForm fields: list widgets per page, set values, reset.

use mupdf::pdf::{FieldFlags, PdfObject, PdfWidget, WidgetType};
use serde::Serialize;

use super::annots::finish_op;
use super::geom::{round2, R4};
use super::{err, DocState, EResult};

#[derive(Serialize, Clone)]
pub struct FieldInfo {
    pub id: i32,
    pub page: usize,
    pub name: String,
    pub kind: String,
    pub rect: R4,
    pub value: String,
    /// (export value, display label)
    pub options: Vec<(String, String)>,
    pub on_state: Option<String>,
    pub readonly: bool,
    pub required: bool,
    pub multiline: bool,
    pub password: bool,
    pub multiselect: bool,
    pub editable_combo: bool,
    pub max_len: Option<i32>,
    pub font_size: f32,
    pub align: i32,
    pub selected: Vec<String>,
    pub signed: bool,
}

fn kind(t: WidgetType) -> &'static str {
    match t {
        WidgetType::Text => "text",
        WidgetType::Checkbox => "checkbox",
        WidgetType::RadioButton => "radio",
        WidgetType::Combobox => "combo",
        WidgetType::Listbox => "list",
        WidgetType::Signature => "signature",
        WidgetType::Button => "button",
        _ => "unknown",
    }
}

fn inheritable(obj: &PdfObject, key: &str) -> Option<PdfObject> {
    obj.get_dict_inheritable(key).ok().flatten()
}

fn obj_str(o: &PdfObject) -> Option<String> {
    if o.is_string().ok()? {
        Some(o.as_string_lossy().ok()?.to_string())
    } else if o.is_name().ok()? {
        Some(String::from_utf8_lossy(&o.as_name().ok()?).to_string())
    } else {
        None
    }
}

fn on_state(obj: &PdfObject) -> Option<String> {
    let n = obj.get_dict("AP").ok()??.get_dict("N").ok()??;
    for i in 0..n.dict_len().ok()? {
        let k = n.get_dict_key(i as i32).ok()??;
        let name = String::from_utf8_lossy(&k.as_name().ok()?).to_string();
        if name != "Off" {
            return Some(name);
        }
    }
    None
}

fn options(obj: &PdfObject) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(opt) = inheritable(obj, "Opt") {
        for i in 0..opt.len().unwrap_or(0) {
            let Some(item) = opt.get_array(i as i32).ok().flatten() else { continue };
            if item.is_array().unwrap_or(false) {
                let e = item.get_array(0).ok().flatten().and_then(|x| obj_str(&x)).unwrap_or_default();
                let d = item.get_array(1).ok().flatten().and_then(|x| obj_str(&x)).unwrap_or_else(|| e.clone());
                out.push((e, d));
            } else if let Some(s) = obj_str(&item) {
                out.push((s.clone(), s));
            }
        }
    }
    out
}

fn selected(obj: &PdfObject) -> Vec<String> {
    match inheritable(obj, "V") {
        Some(v) if v.is_array().unwrap_or(false) => (0..v.len().unwrap_or(0))
            .filter_map(|i| v.get_array(i as i32).ok().flatten().and_then(|x| obj_str(&x)))
            .collect(),
        Some(v) => obj_str(&v).into_iter().collect(),
        None => Vec::new(),
    }
}

fn da_font_size(obj: &PdfObject) -> f32 {
    inheritable(obj, "DA")
        .and_then(|d| obj_str(&d))
        .and_then(|da| {
            let parts: Vec<&str> = da.split_whitespace().collect();
            parts.iter().position(|p| *p == "Tf").and_then(|i| i.checked_sub(1)).and_then(|i| parts[i].parse::<f32>().ok())
        })
        .unwrap_or(0.0)
}

pub fn widget_info(w: &PdfWidget, page: usize, o: &mupdf::Rect) -> EResult<FieldInfo> {
    let t = w.r#type().map_err(err)?;
    let a = w.annotation();
    let r = a.rect().map_err(err)?;
    let obj = a.object();
    let ff = w.field_flags().unwrap_or(FieldFlags::empty());
    let bits = ff.bits();
    Ok(FieldInfo {
        id: w.xref().map_err(err)?,
        page,
        name: w.name().ok().flatten().unwrap_or_default(),
        kind: kind(t).to_string(),
        rect: [round2(r.x0 - o.x0), round2(r.y0 - o.y0), round2(r.x1 - o.x0), round2(r.y1 - o.y0)],
        value: w.value().ok().flatten().unwrap_or_default(),
        options: if matches!(t, WidgetType::Combobox | WidgetType::Listbox) { options(&obj) } else { Vec::new() },
        on_state: if matches!(t, WidgetType::Checkbox | WidgetType::RadioButton) { on_state(&obj) } else { None },
        readonly: bits & 1 != 0,
        required: bits & 2 != 0,
        multiline: t == WidgetType::Text && bits & (1 << 12) != 0,
        password: t == WidgetType::Text && bits & (1 << 13) != 0,
        multiselect: t == WidgetType::Listbox && bits & (1 << 21) != 0,
        editable_combo: t == WidgetType::Combobox && bits & (1 << 18) != 0,
        max_len: inheritable(&obj, "MaxLen").and_then(|m| m.as_int().ok()),
        font_size: da_font_size(&obj),
        align: inheritable(&obj, "Q").and_then(|q| q.as_int().ok()).unwrap_or(0),
        selected: if t == WidgetType::Listbox { selected(&obj) } else { Vec::new() },
        signed: t == WidgetType::Signature && w.is_signed().unwrap_or(false),
    })
}

pub fn list_page(st: &mut DocState, page: usize) -> EResult<Vec<FieldInfo>> {
    let p = st.doc.load_pdf_page(page as i32).map_err(err)?;
    let o = p.bounds().map_err(err)?;
    let mut out = Vec::new();
    for w in p.widgets() {
        if let Ok(i) = widget_info(&w, page, &o) {
            out.push(i);
        }
    }
    Ok(out)
}

/// Set a field value. Checkbox/radio take the on-state name or "Off"; multi-select lists take
/// several values. Returns the updated fields of the page (radio groups change together).
pub fn set_value(st: &mut DocState, page: usize, id: i32, value: &str, values: Option<Vec<String>>) -> EResult<Vec<FieldInfo>> {
    st.doc.begin_operation("Fill form field").map_err(err)?;
    let r = (|| -> EResult<()> {
        let mut p = st.doc.load_pdf_page(page as i32).map_err(err)?;
        let mut w = p.load_widget(id).map_err(err)?.ok_or("field not found")?;
        if let Some(vals) = values.filter(|v| v.len() > 1) {
            // Multi-select list box: /V becomes an array; appearance is regenerated.
            let mut field = w.annotation().object();
            let mut arr = st.doc.new_array().map_err(err)?;
            for v in &vals {
                arr.array_push(PdfObject::new_string(v).map_err(err)?).map_err(err)?;
            }
            field.dict_put("V", arr).map_err(err)?;
            w.update().map_err(err)?;
        } else {
            w.set_value(&mut st.doc, value, false).map_err(err)?;
            w.update().map_err(err)?;
        }
        let _ = p.update();
        if st.doc.is_js_supported().unwrap_or(false) {
            let _ = st.doc.calculate_form();
        }
        Ok(())
    })();
    finish_op(st, r)?;
    list_page(st, page)
}

pub fn reset_all(st: &mut DocState) -> EResult<()> {
    st.doc.begin_operation("Reset form").map_err(err)?;
    let r = (|| -> EResult<()> {
        for page in 0..st.page_count() {
            let p = st.doc.load_pdf_page(page as i32).map_err(err)?;
            let widgets: Vec<PdfWidget> = p.widgets().collect();
            for mut w in widgets {
                let _ = w.reset(&mut st.doc);
                let _ = w.update();
            }
        }
        Ok(())
    })();
    finish_op(st, r)
}

/// Pages that have form fields (cheap check on the page dictionaries).
pub fn pages_with_fields(st: &mut DocState) -> Vec<usize> {
    let mut out = Vec::new();
    for page in 0..st.page_count() {
        let has = st
            .doc
            .find_page(page as i32)
            .ok()
            .and_then(|o| o.get_dict("Annots").ok().flatten())
            .map(|a| {
                (0..a.len().unwrap_or(0)).any(|i| {
                    a.get_array(i as i32)
                        .ok()
                        .flatten()
                        .and_then(|x| x.get_dict("Subtype").ok().flatten())
                        .and_then(|s| s.as_name().ok())
                        .map(|n| n == b"Widget")
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false);
        if has {
            out.push(page);
        }
    }
    out
}
