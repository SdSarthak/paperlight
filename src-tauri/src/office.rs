//! Office conversions through the installed Word / Excel / PowerPoint (COM late binding).
//! Office is started only for a conversion and always shut down again; an instance the user
//! already had open (PowerPoint is single-instance) is reused and never closed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use parking_lot::Mutex;
use serde::Serialize;
use windows::core::{Interface, BSTR, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Com::{
    CLSIDFromProgID, CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
    DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPATCH_PROPERTYPUT, DISPPARAMS, EXCEPINFO,
};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::Ole::GetActiveObject;
use windows::Win32::System::Registry::{RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, RRF_RT_REG_DWORD};
use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
use windows::Win32::System::Variant::{VARIANT, VariantClear};

use crate::commands::{blocking, snapshot_to_temp};
use crate::engine::{self, EResult};

const LOCALE_USER_DEFAULT: u32 = 0x0400;
const DISPID_PROPERTYPUT: i32 = -3;

struct Disp(IDispatch);

fn clsid(progid: &str) -> Option<GUID> {
    unsafe { CLSIDFromProgID(&HSTRING::from(progid)).ok() }
}

impl Disp {
    fn create(progid: &str) -> EResult<Disp> {
        let id = clsid(progid).ok_or_else(|| format!("{progid} is not installed"))?;
        let d: IDispatch = unsafe { CoCreateInstance(&id, None, CLSCTX_LOCAL_SERVER) }.map_err(|e| format!("Could not start {progid}: {e}"))?;
        Ok(Disp(d))
    }

    fn active(progid: &str) -> Option<Disp> {
        let id = clsid(progid)?;
        let mut unk = None;
        unsafe { GetActiveObject(&id, None, &mut unk).ok()? };
        unk?.cast::<IDispatch>().ok().map(Disp)
    }

    fn dispid(&self, name: &str) -> EResult<i32> {
        let wide = HSTRING::from(name);
        let names = [PCWSTR(wide.as_ptr())];
        let mut id = 0i32;
        unsafe { self.0.GetIDsOfNames(&GUID::zeroed(), names.as_ptr(), 1, LOCALE_USER_DEFAULT, &mut id) }
            .map_err(|e| format!("Office: unknown member {name}: {e}"))?;
        Ok(id)
    }

    fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, args: Vec<VARIANT>) -> EResult<VARIANT> {
        let id = self.dispid(name)?;
        // COM wants arguments in reverse order.
        let mut rev: Vec<VARIANT> = args.into_iter().rev().collect();
        let mut put_id = DISPID_PROPERTYPUT;
        let params = DISPPARAMS {
            rgvarg: if rev.is_empty() { std::ptr::null_mut() } else { rev.as_mut_ptr() },
            rgdispidNamedArgs: if flags == DISPATCH_PROPERTYPUT { &mut put_id } else { std::ptr::null_mut() },
            cArgs: rev.len() as u32,
            cNamedArgs: if flags == DISPATCH_PROPERTYPUT { 1 } else { 0 },
        };
        let mut result = VARIANT::default();
        let mut excep = EXCEPINFO::default();
        let r = unsafe { self.0.Invoke(id, &GUID::zeroed(), LOCALE_USER_DEFAULT, flags, &params, Some(&mut result), Some(&mut excep), None) };
        for v in rev.iter_mut() {
            unsafe {
                let _ = VariantClear(v);
            }
        }
        r.map_err(|e| {
            let desc = excep.bstrDescription.to_string();
            if desc.is_empty() { format!("Office: {name} failed: {e}") } else { format!("Office: {desc}") }
        })?;
        Ok(result)
    }

    fn call(&self, name: &str, args: Vec<VARIANT>) -> EResult<VARIANT> {
        self.invoke(name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, args)
    }
    fn get(&self, name: &str) -> EResult<VARIANT> {
        self.invoke(name, DISPATCH_PROPERTYGET, vec![])
    }
    fn put(&self, name: &str, v: VARIANT) -> EResult<()> {
        self.invoke(name, DISPATCH_PROPERTYPUT, vec![v]).map(|_| ())
    }
    fn obj(&self, name: &str) -> EResult<Disp> {
        to_disp(self.get(name)?)
    }
}

fn to_disp(v: VARIANT) -> EResult<Disp> {
    IDispatch::try_from(&v).map(Disp).map_err(|_| "Office returned no object".to_string())
}

fn s(v: &str) -> VARIANT {
    VARIANT::from(BSTR::from(v))
}
fn i(v: i32) -> VARIANT {
    VARIANT::from(v)
}
fn b(v: bool) -> VARIANT {
    VARIANT::from(v)
}
fn f(v: f32) -> VARIANT {
    VARIANT::from(v)
}
fn to_i32(v: &VARIANT) -> i32 {
    i32::try_from(v).unwrap_or(0)
}

/// msoAutomationSecurityForceDisable: macros never run in documents opened for conversion,
/// whatever the user's Trust Center settings are. Read back for the security check.
static LAST_AUTOMATION_SECURITY: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

fn force_disable_macros(app: &Disp) {
    let _ = app.put("AutomationSecurity", i(3));
    let v = app.get("AutomationSecurity").map(|v| to_i32(&v)).unwrap_or(-1);
    LAST_AUTOMATION_SECURITY.store(v, std::sync::atomic::Ordering::SeqCst);
}

pub fn last_automation_security() -> i32 {
    LAST_AUTOMATION_SECURITY.load(std::sync::atomic::Ordering::SeqCst)
}

// ---------- process tracking (kill only what we started, and only on timeout/exit) ----------

fn pids_named(exe: &str) -> HashSet<u32> {
    let mut out = HashSet::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                if String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case(exe) {
                    out.insert(e.th32ProcessID);
                }
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

fn ours() -> &'static Mutex<HashSet<u32>> {
    static O: OnceLock<Mutex<HashSet<u32>>> = OnceLock::new();
    O.get_or_init(|| Mutex::new(HashSet::new()))
}

fn kill(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(h, 1);
            let _ = CloseHandle(h);
        }
    }
}

/// Kill Office processes this app started that are still alive (app exit / timeouts).
pub fn cleanup() {
    let pids: Vec<u32> = ours().lock().drain().collect();
    let alive: HashSet<u32> = ["WINWORD.EXE", "EXCEL.EXE", "POWERPNT.EXE"].iter().flat_map(|e| pids_named(e)).collect();
    for p in pids {
        if alive.contains(&p) {
            kill(p);
        }
    }
}

/// Start an Office app and remember its process id (new PID that appeared).
fn start(progid: &str, exe: &str) -> EResult<(Disp, Option<u32>)> {
    let before = pids_named(exe);
    let d = Disp::create(progid)?;
    let after = pids_named(exe);
    let new: Vec<u32> = after.difference(&before).copied().collect();
    let pid = if new.len() == 1 { Some(new[0]) } else { None };
    if let Some(p) = pid {
        ours().lock().insert(p);
    }
    Ok((d, pid))
}

fn finished(pid: Option<u32>) {
    if let Some(p) = pid {
        ours().lock().remove(&p);
    }
}

/// Run an Office job on its own STA thread with a watchdog that kills our Office process if
/// the job hangs (a modal dialog in an invisible Word would otherwise block forever).
fn run_job<T: Send + 'static>(exe: &'static str, timeout: Duration, job: impl FnOnce() -> EResult<T> + Send + 'static) -> EResult<T> {
    let before_ours: HashSet<u32> = ours().lock().clone();
    let (tx, rx) = crossbeam_channel::bounded(1);
    std::thread::Builder::new()
        .name("office".into())
        .spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).unwrap_or_else(|_| Err("Office conversion crashed".into()));
            unsafe { CoUninitialize() };
            let _ = tx.send(r);
        })
        .map_err(|e| e.to_string())?;
    match rx.recv_timeout(timeout) {
        Ok(r) => r,
        Err(_) => {
            let started: Vec<u32> = ours().lock().difference(&before_ours).copied().collect();
            let alive = pids_named(exe);
            for p in started {
                if alive.contains(&p) {
                    kill(p);
                }
                ours().lock().remove(&p);
            }
            Err("Office did not finish in time and was stopped.".into())
        }
    }
}

// ---------- Word's "convert PDF" prompt ----------

const WORD_OPTS: &str = r"Software\Microsoft\Office\16.0\Word\Options";

struct PdfPromptGuard {
    previous: Option<u32>,
}

impl PdfPromptGuard {
    fn new() -> Self {
        let previous = read_dword(WORD_OPTS, "DisableConvertPdfWarning");
        write_dword(WORD_OPTS, "DisableConvertPdfWarning", 1);
        Self { previous }
    }
}

impl Drop for PdfPromptGuard {
    fn drop(&mut self) {
        match self.previous {
            Some(v) => write_dword(WORD_OPTS, "DisableConvertPdfWarning", v),
            None => delete_value(WORD_OPTS, "DisableConvertPdfWarning"),
        }
    }
}

fn read_dword(key: &str, name: &str) -> Option<u32> {
    let mut data = 0u32;
    let mut size = 4u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some(&mut data as *mut u32 as *mut _), Some(&mut size)) }
        .is_ok()
        .then_some(data)
}

fn write_dword(key: &str, name: &str, v: u32) {
    unsafe {
        let mut hk = HKEY::default();
        if RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, None, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut hk, None).is_ok() {
            let bytes = v.to_le_bytes();
            let _ = RegSetValueExW(hk, &HSTRING::from(name), None, REG_DWORD, Some(&bytes));
            let _ = windows::Win32::System::Registry::RegCloseKey(hk);
        }
    }
}

fn delete_value(key: &str, name: &str) {
    unsafe {
        let mut hk = HKEY::default();
        if RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, None, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut hk, None).is_ok() {
            let _ = RegDeleteValueW(hk, &HSTRING::from(name));
            let _ = windows::Win32::System::Registry::RegCloseKey(hk);
        }
    }
}

// ---------- conversions ----------

fn abs(p: &Path) -> String {
    std::fs::canonicalize(p)
        .map(|c| c.to_string_lossy().trim_start_matches(r"\\?\").to_string())
        .unwrap_or_else(|_| p.to_string_lossy().into_owned())
}

/// Word/RTF/ODT/TXT -> PDF
pub fn word_to_pdf(src: &Path, dest: &Path) -> EResult<()> {
    let (src, dest) = (abs(src), dest.to_string_lossy().into_owned());
    run_job("WINWORD.EXE", Duration::from_secs(240), move || {
        let (word, pid) = start("Word.Application", "WINWORD.EXE")?;
        let r = (|| -> EResult<()> {
            word.put("Visible", b(false))?;
            word.put("DisplayAlerts", i(0))?;
            force_disable_macros(&word);
            let docs = word.obj("Documents")?;
            // Open(FileName, ConfirmConversions, ReadOnly, AddToRecentFiles)
            let doc = to_disp(docs.call("Open", vec![s(&src), b(false), b(true), b(false)])?)?;
            let r = doc.call("ExportAsFixedFormat", vec![s(&dest), i(17)]);
            let _ = doc.call("Close", vec![i(0)]);
            r.map(|_| ())
        })();
        let _ = word.call("Quit", vec![i(0)]);
        drop(word);
        finished(pid);
        r
    })
}

/// PDF -> DOCX (Word's PDF reflow) or filtered HTML (used for PDF -> Excel).
pub fn pdf_to_word(src: &Path, dest: &Path, format: i32) -> EResult<()> {
    let (src, dest) = (abs(src), dest.to_string_lossy().into_owned());
    run_job("WINWORD.EXE", Duration::from_secs(600), move || {
        let _guard = PdfPromptGuard::new();
        let (word, pid) = start("Word.Application", "WINWORD.EXE")?;
        let r = (|| -> EResult<()> {
            word.put("Visible", b(false))?;
            word.put("DisplayAlerts", i(0))?;
            force_disable_macros(&word);
            let docs = word.obj("Documents")?;
            let doc = to_disp(docs.call("Open", vec![s(&src), b(false), b(false), b(false)])?)?;
            // SaveAs2(FileName, FileFormat): 16 = docx, 10 = filtered HTML
            let r = doc.call("SaveAs2", vec![s(&dest), i(format)]);
            let _ = doc.call("Close", vec![i(0)]);
            r.map(|_| ())
        })();
        let _ = word.call("Quit", vec![i(0)]);
        drop(word);
        finished(pid);
        r
    })
}

/// XLS/XLSX/CSV -> PDF
pub fn excel_to_pdf(src: &Path, dest: &Path) -> EResult<()> {
    let (src, dest) = (abs(src), dest.to_string_lossy().into_owned());
    run_job("EXCEL.EXE", Duration::from_secs(240), move || {
        let (xl, pid) = start("Excel.Application", "EXCEL.EXE")?;
        let r = (|| -> EResult<()> {
            xl.put("Visible", b(false))?;
            xl.put("DisplayAlerts", b(false))?;
            force_disable_macros(&xl);
            let books = xl.obj("Workbooks")?;
            // Open(Filename, UpdateLinks, ReadOnly)
            let wb = to_disp(books.call("Open", vec![s(&src), i(0), b(true)])?)?;
            // ExportAsFixedFormat(Type=xlTypePDF, Filename)
            let r = wb.call("ExportAsFixedFormat", vec![i(0), s(&dest)]);
            let _ = wb.call("Close", vec![b(false)]);
            r.map(|_| ())
        })();
        let _ = xl.call("Quit", vec![]);
        drop(xl);
        finished(pid);
        r
    })
}

/// HTML (from Word's reflow) -> XLSX through Excel's own HTML table import.
fn html_to_xlsx(src: &Path, dest: &Path) -> EResult<()> {
    let (src, dest) = (abs(src), dest.to_string_lossy().into_owned());
    run_job("EXCEL.EXE", Duration::from_secs(300), move || {
        let (xl, pid) = start("Excel.Application", "EXCEL.EXE")?;
        let r = (|| -> EResult<()> {
            xl.put("Visible", b(false))?;
            xl.put("DisplayAlerts", b(false))?;
            force_disable_macros(&xl);
            let books = xl.obj("Workbooks")?;
            let wb = to_disp(books.call("Open", vec![s(&src), i(0)])?)?;
            // SaveAs(Filename, FileFormat=51 xlOpenXMLWorkbook)
            let r = wb.call("SaveAs", vec![s(&dest), i(51)]);
            let _ = wb.call("Close", vec![b(false)]);
            r.map(|_| ())
        })();
        let _ = xl.call("Quit", vec![]);
        drop(xl);
        finished(pid);
        r
    })
}

/// PowerPoint: reuse a running instance (never quit it) or start our own.
fn powerpoint() -> EResult<(Disp, bool, Option<u32>)> {
    // A PowerPoint process that exists before we start belongs to the user, even if it is not
    // in the running-object table yet (still starting, or showing a file in Protected View):
    // it is reused and never quit.
    let already_running = !pids_named("POWERPNT.EXE").is_empty();
    if let Some(d) = Disp::active("PowerPoint.Application") {
        return Ok((d, false, None));
    }
    let (d, pid) = start("PowerPoint.Application", "POWERPNT.EXE")?;
    Ok((d, !already_running && pid.is_some(), pid))
}

fn ppt_quit_if_ours(pp: &Disp, ours: bool, pid: Option<u32>) {
    if ours {
        let count = |name: &str| pp.obj(name).and_then(|p| p.get("Count")).map(|v| to_i32(&v)).unwrap_or(1);
        // quit only an instance we started that shows nothing at all
        if count("Presentations") == 0 && count("ProtectedViewWindows") == 0 && count("Windows") == 0 {
            let _ = pp.call("Quit", vec![]);
        }
    }
    finished(pid);
}

/// PPT/PPTX -> PDF
pub fn ppt_to_pdf(src: &Path, dest: &Path) -> EResult<()> {
    let (src, dest) = (abs(src), dest.to_string_lossy().into_owned());
    run_job("POWERPNT.EXE", Duration::from_secs(240), move || {
        let (pp, mine, pid) = powerpoint()?;
        let prev = pp.get("AutomationSecurity").map(|v| to_i32(&v)).ok();
        force_disable_macros(&pp);
        let r = (|| -> EResult<()> {
            let pres = pp.obj("Presentations")?;
            // Open(FileName, ReadOnly=msoTrue, Untitled=msoFalse, WithWindow=msoFalse)
            let p = to_disp(pres.call("Open", vec![s(&src), i(-1), i(0), i(0)])?)?;
            let r = p.call("SaveAs", vec![s(&dest), i(32)]);
            let _ = p.call("Close", vec![]);
            r.map(|_| ())
        })();
        // A PowerPoint the user already had open gets its own setting back.
        if let (false, Some(v)) = (mine, prev) {
            let _ = pp.put("AutomationSecurity", i(v));
        }
        ppt_quit_if_ours(&pp, mine, pid);
        r
    })
}

/// PDF -> PPTX: one slide per page with the page rendered as a picture (faithful look).
pub fn pdf_to_pptx(pngs: Vec<(PathBuf, f32, f32)>, dest: &Path) -> EResult<()> {
    let dest = dest.to_string_lossy().into_owned();
    run_job("POWERPNT.EXE", Duration::from_secs(600), move || {
        let (pp, mine, pid) = powerpoint()?;
        let r = (|| -> EResult<()> {
            let pres = pp.obj("Presentations")?;
            let p = to_disp(pres.call("Add", vec![i(0)])?)?;
            let r = (|| -> EResult<()> {
                if let Some((_, w, h)) = pngs.first() {
                    let setup = p.obj("PageSetup")?;
                    setup.put("SlideWidth", f(*w))?;
                    setup.put("SlideHeight", f(*h))?;
                }
                let slides = p.obj("Slides")?;
                for (k, (png, _, _)) in pngs.iter().enumerate() {
                    // Add(Index, Layout=ppLayoutBlank 12)
                    let slide = to_disp(slides.call("Add", vec![i(k as i32 + 1), i(12)])?)?;
                    let shapes = slide.obj("Shapes")?;
                    let (sw, sh) = (p.obj("PageSetup")?.get("SlideWidth")?, p.obj("PageSetup")?.get("SlideHeight")?);
                    let (sw, sh) = (f64::try_from(&sw).unwrap_or(720.0) as f32, f64::try_from(&sh).unwrap_or(540.0) as f32);
                    // AddPicture(FileName, LinkToFile, SaveWithDocument, Left, Top, Width, Height)
                    shapes.call("AddPicture", vec![s(&abs(png)), i(0), i(-1), f(0.0), f(0.0), f(sw), f(sh)])?;
                }
                // 24 = ppSaveAsOpenXMLPresentation
                p.call("SaveAs", vec![s(&dest), i(24)])?;
                Ok(())
            })();
            let _ = p.call("Close", vec![]);
            r
        })();
        ppt_quit_if_ours(&pp, mine, pid);
        r
    })
}

// ---------- public helpers ----------

const WORD_EXTS: &[&str] = &["doc", "docx", "docm", "dot", "dotx", "rtf", "odt", "wpd", "txt"];
const EXCEL_EXTS: &[&str] = &["xls", "xlsx", "xlsm", "xlsb", "csv", "ods"];
const PPT_EXTS: &[&str] = &["ppt", "pptx", "pptm", "pps", "ppsx", "odp"];
const WEB_EXTS: &[&str] = &["html", "htm", "md", "markdown"];

/// This process's own scratch folder: %TEMP%\Paperlight\run-<pid>. %TEMP%\Paperlight as a whole
/// is never deleted: other things can live there, and Windows paths ignore case.
pub fn temp_dir() -> PathBuf {
    let d = std::env::temp_dir().join("Paperlight").join(format!("run-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Exit clean-up. Removes this process's scratch folder and the run-<pid> folders of Paperlight
/// processes that no longer run (killed or crashed, so they never cleaned up themselves). Folders
/// of a running Paperlight, and anything not named run-<pid>, are left alone. The parent goes
/// only if it is then empty.
pub fn remove_temp_dir() {
    let base = std::env::temp_dir().join("Paperlight");
    let me = std::process::id();
    if let Ok(entries) = std::fs::read_dir(&base) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(pid) = name.strip_prefix("run-").and_then(|n| n.parse::<u32>().ok()) else { continue };
            if pid == me || !paperlight_running(pid) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    let _ = std::fs::remove_dir(&base); // fails (and keeps it) unless empty
}

/// Is `pid` a running paperlight.exe? When unsure (e.g. access denied) the answer is yes, so a
/// folder is only ever deleted when its owner is certainly gone.
fn paperlight_running(pid: u32) -> bool {
    use windows::core::{HRESULT, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let h = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(h) => h,
            // ERROR_INVALID_PARAMETER: no process with this id
            Err(e) => return e.code() != HRESULT::from_win32(87),
        };
        let mut code = 0u32;
        let alive = GetExitCodeProcess(h, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let named = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !alive {
            return false;
        }
        if !named {
            return true;
        }
        // the id may have been reused by another program: then the folder's owner is gone
        let exe = String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase();
        exe.rsplit(['\\', '/']).next() == Some("paperlight.exe")
    }
}

fn temp_file(stem: &str, ext: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    temp_dir().join(format!("{stem}-{}-{n}.{ext}", std::process::id()))
}

/// Make sure `path` is something MuPDF can open: Office documents and web/Markdown files are
/// converted to a temporary PDF first.
pub fn ensure_pdf(path: &Path) -> EResult<PathBuf> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "doc".into());
    if WORD_EXTS.contains(&ext.as_str()) && ext != "txt" {
        let out = temp_file(&stem, "pdf");
        word_to_pdf(path, &out)?;
        Ok(out)
    } else if EXCEL_EXTS.contains(&ext.as_str()) {
        let out = temp_file(&stem, "pdf");
        excel_to_pdf(path, &out)?;
        Ok(out)
    } else if PPT_EXTS.contains(&ext.as_str()) {
        let out = temp_file(&stem, "pdf");
        ppt_to_pdf(path, &out)?;
        Ok(out)
    } else if ext == "txt" || WEB_EXTS.contains(&ext.as_str()) {
        let out = temp_file(&stem, "pdf");
        crate::webview::file_to_pdf(path, &out)?;
        Ok(out)
    } else {
        Ok(path.to_path_buf())
    }
}

#[derive(Serialize)]
pub struct OfficeStatus {
    pub word: bool,
    pub excel: bool,
    pub powerpoint: bool,
}

#[tauri::command]
pub fn office_status() -> OfficeStatus {
    OfficeStatus {
        word: clsid("Word.Application").is_some(),
        excel: clsid("Excel.Application").is_some(),
        powerpoint: clsid("PowerPoint.Application").is_some(),
    }
}

/// Export the open document (with unsaved edits) to docx / xlsx / pptx.
#[tauri::command]
pub async fn export_office(id: u32, format: String, dest: String) -> EResult<String> {
    blocking(move || {
        let dest = PathBuf::from(&dest);
        let status = office_status();
        match format.as_str() {
            "docx" => {
                if !status.word {
                    let h = engine::manager().get(id)?;
                    let d = dest.clone();
                    h.call(move |st| engine::convert::export_docx_mupdf(st, &d))??;
                    return Ok("mupdf".into());
                }
                let snap = snapshot_to_temp(id)?;
                let r = pdf_to_word(&snap, &dest, 16);
                let _ = std::fs::remove_file(&snap);
                crate::commands::mark_derived(id, &[dest.to_string_lossy().into_owned()]);
                r.map(|_| "word".into())
            }
            "xlsx" => {
                if !(status.word && status.excel) {
                    return Err("Exporting to Excel needs Microsoft Word and Excel.".into());
                }
                let snap = snapshot_to_temp(id)?;
                let html = temp_file("table", "htm");
                let r = pdf_to_word(&snap, &html, 10).and_then(|_| html_to_xlsx(&html, &dest));
                let _ = std::fs::remove_file(&snap);
                let _ = std::fs::remove_file(&html);
                if let Some(stem) = html.file_stem() {
                    let _ = std::fs::remove_dir_all(html.with_file_name(format!("{}_files", stem.to_string_lossy())));
                }
                crate::commands::mark_derived(id, &[dest.to_string_lossy().into_owned()]);
                r.map(|_| "excel".into())
            }
            "pptx" => {
                if !status.powerpoint {
                    return Err("Exporting to PowerPoint needs Microsoft PowerPoint.".into());
                }
                let h = engine::manager().get(id)?;
                let dir = temp_dir();
                let pngs = h.call(move |st| -> EResult<Vec<(PathBuf, f32, f32)>> {
                    let pages: Vec<usize> = (0..st.page_count()).collect();
                    let sizes = st.sizes.clone();
                    let files = engine::convert::export_images(st, &pages, &dir, &format!("slide-{}", std::process::id()), "png", 200)?;
                    Ok(files.into_iter().zip(sizes).map(|(f, s)| (PathBuf::from(f), s[0], s[1])).collect())
                })??;
                let r = pdf_to_pptx(pngs.clone(), &dest);
                for (p, _, _) in pngs {
                    let _ = std::fs::remove_file(p);
                }
                crate::commands::mark_derived(id, &[dest.to_string_lossy().into_owned()]);
                r.map(|_| "powerpoint".into())
            }
            _ => Err("Unknown format".into()),
        }
    })
    .await
}

#[allow(dead_code)]
fn _h(_: HANDLE) {}

#[derive(Serialize)]
pub struct OfficeSecurity {
    /// AutomationSecurity read back during the last conversion (3 = macros force-disabled)
    pub automation_security: i32,
}

#[tauri::command]
pub fn office_security_check() -> OfficeSecurity {
    OfficeSecurity { automation_security: last_automation_security() }
}
