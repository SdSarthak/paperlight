//! Saving. Ctrl+S appends an incremental update in place when it can (fast even for huge
//! files); everything else writes a complete new file next to the target and swaps it in, so a
//! failed save never damages the original.

use std::path::{Path, PathBuf};

use mupdf::pdf::{Encryption, Permission, PdfDocument, PdfWriteOptions};
use serde::{Deserialize, Serialize};

use super::{err, info, DocState, EResult};

pub fn tmp_path(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".{}.plt-tmp", std::process::id()));
    dest.with_file_name(name)
}

/// Write `doc` to `dest` via a temp file + rename. `dest` must not be the file `doc` is reading.
pub fn write_atomic(doc: &PdfDocument, dest: &Path, opts: PdfWriteOptions) -> EResult<()> {
    let tmp = tmp_path(dest);
    let tmp_s = tmp.to_string_lossy().into_owned();
    crate::security::precheck_write(dest)?;
    if let Err(e) = doc.save_with_options(&tmp_s, opts) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Could not write the file: {e}"));
    }
    replace_file(&tmp, dest)
}

fn replace_file(tmp: &Path, dest: &Path) -> EResult<()> {
    // Retry briefly: antivirus scanners or the indexer can hold the target for a moment.
    let mut last = String::new();
    for _ in 0..20 {
        match std::fs::rename(tmp, dest) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = e.to_string();
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }
    let _ = std::fs::remove_file(tmp);
    Err(format!(
        "Could not replace {}: {last}. Is it open in another program?",
        dest.display()
    ))
}

#[derive(Deserialize, Debug, Clone, Default)]
pub struct SaveRequest {
    /// None = save to the current file.
    pub dest: Option<String>,
    /// Try an incremental append (only when saving to the current file).
    #[serde(default)]
    pub incremental: bool,
    pub protect: Option<Protect>,
    #[serde(default)]
    pub remove_protection: bool,
    pub compress: Option<Compress>,
    #[serde(default)]
    pub sanitize: bool,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Protect {
    pub user_password: String,
    pub owner_password: String,
    pub allow_print: bool,
    pub allow_copy: bool,
    pub allow_edit: bool,
    pub allow_annotate: bool,
    pub allow_forms: bool,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Compress {
    /// images shown above `threshold_dpi` are downsampled to `dpi`
    pub dpi: u32,
    pub threshold_dpi: u32,
    pub jpeg_quality: u8,
}

#[derive(Serialize)]
pub struct SaveResult {
    pub path: String,
    pub bytes_before: u64,
    pub bytes_after: u64,
    pub incremental: bool,
    /// the document was reopened (undo history starts over)
    pub reopened: bool,
}

fn file_size(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

pub fn save(st: &mut DocState, req: &SaveRequest) -> EResult<SaveResult> {
    let current = st.path.clone();
    let dest: PathBuf = match (&req.dest, &current) {
        (Some(d), _) => PathBuf::from(d),
        (None, Some(c)) if st.source_format.is_none() => c.clone(),
        _ => return Err("Choose where to save this PDF.".into()),
    };
    let same_file = current.as_ref().map(|c| same_path(c, &dest)).unwrap_or(false) && st.source_format.is_none();
    let before = current.as_ref().map(|c| file_size(c)).unwrap_or(0);

    let plain = req.protect.is_none() && !req.remove_protection && req.compress.is_none() && !req.sanitize;

    // Fast path: append changes to the file we already have open.
    if same_file && req.incremental && plain && !st.needs_subset && st.doc.can_be_saved_incrementally() {
        if !st.doc.has_unsaved_changes() {
            return Ok(SaveResult { path: dest.to_string_lossy().into(), bytes_before: before, bytes_after: before, incremental: true, reopened: false });
        }
        let mut opts = PdfWriteOptions::default();
        opts.set_incremental(true);
        let d = dest.to_string_lossy().into_owned();
        st.doc.save_with_options(&d, opts).map_err(|e| format!("Could not save: {e}"))?;
        return Ok(SaveResult { path: d, bytes_before: before, bytes_after: file_size(&dest), incremental: true, reopened: false });
    }

    // With the undo journal on, MuPDF only commits object changes made inside an operation.
    let rewriting = req.compress.is_some() || st.needs_subset || req.sanitize;
    if rewriting {
        st.doc.begin_operation("Prepare for saving").map_err(err)?;
    }
    let prep = (|| -> EResult<()> {
        if let Some(c) = &req.compress {
            if c.dpi > 0 || c.jpeg_quality > 0 {
                st.doc
                    .rewrite_images(c.threshold_dpi, c.dpi.max(1), c.jpeg_quality.clamp(1, 100))
                    .map_err(|e| format!("Could not compress images: {e}"))?;
            }
        }
        if req.compress.is_some() || st.needs_subset {
            let _ = st.doc.subset_fonts();
        }
        if req.sanitize {
            sanitize(&mut st.doc)?;
        }
        Ok(())
    })();
    if rewriting {
        match &prep {
            Ok(()) => st.doc.end_operation().map_err(err)?,
            Err(_) => {
                let _ = st.doc.abandon_operation();
            }
        }
    }
    prep?;
    st.needs_subset = false;

    let mut opts = PdfWriteOptions::default();
    opts.set_compress(true).set_compress_images(true).set_compress_fonts(true);
    if req.compress.is_some() || req.sanitize {
        opts.set_garbage_level(4).set_clean(true).set_use_objstms(true).set_compression_effort(100);
    } else {
        opts.set_garbage_level(1);
    }
    let mut new_password = st.password.clone();
    if let Some(p) = &req.protect {
        if p.user_password.len() > 120 || p.owner_password.len() > 120 {
            return Err("Passwords can be at most 120 characters.".into());
        }
        let owner = if p.owner_password.is_empty() { p.user_password.clone() } else { p.owner_password.clone() };
        if owner.is_empty() {
            return Err("Enter a password.".into());
        }
        let mut perm = Permission::empty();
        if p.allow_print {
            perm |= Permission::PRINT | Permission::PRINT_HQ;
        }
        if p.allow_copy {
            perm |= Permission::COPY | Permission::ACCESSIBILITY;
        }
        if p.allow_edit {
            perm |= Permission::MODIFY | Permission::ASSEMBLE;
        }
        if p.allow_annotate {
            perm |= Permission::ANNOTATE;
        }
        if p.allow_forms {
            perm |= Permission::FORM;
        }
        opts.set_encryption(Encryption::Aes256)
            .set_user_password(&p.user_password)
            .set_owner_password(&owner)
            .set_permissions(perm);
        new_password = Some(if p.user_password.is_empty() { owner } else { p.user_password.clone() });
    } else if req.remove_protection {
        opts.set_encryption(Encryption::None);
        new_password = None;
    } else {
        opts.set_encryption(Encryption::Keep);
    }

    crate::security::precheck_write(&dest)?;
    let tmp = tmp_path(&dest);
    let tmp_s = tmp.to_string_lossy().into_owned();
    if let Err(e) = st.doc.save_with_options(&tmp_s, opts) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Could not save: {e}"));
    }

    // Release our read handle on the file before replacing it, then reopen the saved file.
    if same_file || current.as_ref().map(|c| same_path(c, &dest)).unwrap_or(false) {
        st.doc = PdfDocument::new();
    }
    let zone = st.zone.clone();
    replace_file(&tmp, &dest)?;
    // The rename replaced the file's streams: put the Mark-of-the-Web back.
    if let Some(z) = &zone {
        crate::security::copy_zone(z, &dest);
    }
    reopen(st, &dest, new_password)?;
    st.zone = zone;
    Ok(SaveResult {
        path: dest.to_string_lossy().into(),
        bytes_before: before,
        bytes_after: file_size(&dest),
        incremental: false,
        reopened: true,
    })
}

pub fn reopen(st: &mut DocState, path: &Path, password: Option<String>) -> EResult<()> {
    let p = path.to_string_lossy().into_owned();
    let mut doc = PdfDocument::open(p.as_str()).map_err(|e| format!("Saved, but could not reopen the file: {e}"))?;
    if doc.needs_password().unwrap_or(false) {
        if let Some(pw) = &password {
            doc.authenticate(pw).map_err(err)?;
        }
    }
    if st.scripts_enabled {
        let _ = doc.enable_js();
    } else {
        let _ = doc.disable_js();
    }
    let _ = doc.enable_journal();
    st.doc = doc;
    st.path = Some(path.to_path_buf());
    st.source_format = None;
    st.password = password;
    st.sizes = info::page_sizes(&st.doc).map_err(err)?;
    Ok(())
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()),
    }
}

/// Remove hidden information: document metadata, XMP, attachments, JavaScript, actions.
fn sanitize(doc: &mut PdfDocument) -> EResult<()> {
    let mut trailer = doc.trailer().map_err(err)?;
    if let Some(mut info) = trailer.get_dict("Info").map_err(err)? {
        let keys: Vec<String> = (0..info.dict_len().unwrap_or(0))
            .filter_map(|i| info.get_dict_key(i as i32).ok().flatten())
            .filter_map(|k| k.as_name().ok().map(|n| String::from_utf8_lossy(&n).to_string()))
            .collect();
        for k in keys {
            let _ = info.dict_delete(k.as_str());
        }
    }
    let _ = trailer.dict_delete("Info");
    let mut cat = doc.catalog().map_err(err)?;
    for key in ["Metadata", "OpenAction", "AA", "PieceInfo", "SpiderInfo", "Threads", "URI"] {
        let _ = cat.dict_delete(key);
    }
    // attachments through MuPDF's own API (updates the name tree it reads from)
    if let Ok(files) = doc.embedded_files() {
        for f in files {
            let _ = doc.delete_embedded_file(&f.name);
        }
    }
    let cat = doc.catalog().map_err(err)?;
    if let Some(mut names) = cat.get_dict("Names").map_err(err)? {
        for key in ["JavaScript", "EmbeddedFiles"] {
            let _ = names.dict_delete(key);
        }
    }
    // Page-level actions, page metadata and file-attachment annotations.
    let n = doc.page_count().map_err(err)?;
    for i in 0..n {
        if let Ok(mut pobj) = doc.find_page(i) {
            for key in ["AA", "Metadata", "PieceInfo"] {
                let _ = pobj.dict_delete(key);
            }
        }
        if let Ok(mut page) = doc.load_pdf_page(i) {
            let attachments: Vec<_> = page
                .annotations()
                .filter(|a| a.r#type().ok() == Some(mupdf::pdf::annotation::PdfAnnotationType::FileAttachment))
                .collect();
            for a in attachments {
                let _ = page.delete_annotation(a);
            }
        }
    }
    Ok(())
}
