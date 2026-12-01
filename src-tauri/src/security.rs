//! Security: process hardening, Mark-of-the-Web, Windows attachment scanning, and turning
//! Windows Security blocks into clear messages.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use windows::core::{GUID, HSTRING};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::{
    SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_APPLICATION_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LOAD_LIBRARY_SEARCH_USER_DIRS,
};
use windows::Win32::System::SystemServices::{PROCESS_MITIGATION_FONT_DISABLE_POLICY, PROCESS_MITIGATION_IMAGE_LOAD_POLICY};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessMitigationPolicy, ProcessFontDisablePolicy, ProcessImageLoadPolicy, SetProcessMitigationPolicy,
};
use windows::Win32::UI::Shell::{AttachmentServices, IAttachmentExecute};

static DLL_DIRS_SET: AtomicBool = AtomicBool::new(false);

extern "C" {
    fn __acrt_iob_func(index: u32) -> *mut core::ffi::c_void;
    fn freopen(path: *const core::ffi::c_char, mode: *const core::ffi::c_char, stream: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
}

/// A windowed app has no console: point the C runtime's stdout/stderr (shared with MuPDF, both
/// use the UCRT) at NUL so library output never fails with "cannot fwrite".
pub fn quiet_c_stdio() {
    if cfg!(debug_assertions) {
        return;
    }
    unsafe {
        let nul = b"NUL\0";
        let w = b"w\0";
        freopen(nul.as_ptr() as _, w.as_ptr() as _, __acrt_iob_func(1));
        freopen(nul.as_ptr() as _, w.as_ptr() as _, __acrt_iob_func(2));
    }
}

/// Called first thing in main: no DLL loading from the current directory or the folder of the
/// PDF being opened; no remote / low-integrity images; GDI never loads fonts from documents.
pub fn harden_process() {
    unsafe {
        if SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_APPLICATION_DIR | LOAD_LIBRARY_SEARCH_USER_DIRS).is_ok() {
            DLL_DIRS_SET.store(true, Ordering::SeqCst);
        }
        // NoRemoteImages | NoLowMandatoryLabelImages | PreferSystem32Images
        let mut img = PROCESS_MITIGATION_IMAGE_LOAD_POLICY::default();
        img.Anonymous.Flags = 0b111;
        let _ = SetProcessMitigationPolicy(ProcessImageLoadPolicy, &img as *const _ as *const _, std::mem::size_of_val(&img));
        // DisableNonSystemFonts: MuPDF rasterises fonts itself (FreeType), so a hostile embedded
        // font can never reach the Windows font engine through us.
        let mut font = PROCESS_MITIGATION_FONT_DISABLE_POLICY::default();
        font.Anonymous.Flags = 0b1;
        let _ = SetProcessMitigationPolicy(ProcessFontDisablePolicy, &font as *const _ as *const _, std::mem::size_of_val(&font));
    }
}

#[derive(Serialize)]
pub struct SecurityStatus {
    pub safe_dll_search: bool,
    pub image_load_flags: u32,
    pub font_disable_flags: u32,
    pub cfa_enabled: bool,
}

#[tauri::command]
pub fn security_status() -> SecurityStatus {
    let mut img = PROCESS_MITIGATION_IMAGE_LOAD_POLICY::default();
    let mut font = PROCESS_MITIGATION_FONT_DISABLE_POLICY::default();
    unsafe {
        let _ = GetProcessMitigationPolicy(GetCurrentProcess(), ProcessImageLoadPolicy, &mut img as *mut _ as *mut _, std::mem::size_of_val(&img));
        let _ = GetProcessMitigationPolicy(GetCurrentProcess(), ProcessFontDisablePolicy, &mut font as *mut _ as *mut _, std::mem::size_of_val(&font));
    }
    SecurityStatus {
        safe_dll_search: DLL_DIRS_SET.load(Ordering::SeqCst),
        image_load_flags: unsafe { img.Anonymous.Flags },
        font_disable_flags: unsafe { font.Anonymous.Flags },
        cfa_enabled: cfa_enabled(),
    }
}

// ---------- Mark-of-the-Web ----------

#[derive(Serialize, Clone, Debug, Default)]
pub struct ZoneInfo {
    /// 3 = Internet, 4 = Restricted sites (both count as "downloaded")
    pub zone_id: u32,
    pub host: Option<String>,
    /// the raw Zone.Identifier stream, copied verbatim to derived files
    #[serde(skip)]
    pub raw: String,
}

impl ZoneInfo {
    pub fn untrusted(&self) -> bool {
        self.zone_id >= 3
    }
}

fn ads(path: &Path) -> String {
    format!("{}:Zone.Identifier", path.to_string_lossy())
}

pub fn read_zone(path: &Path) -> Option<ZoneInfo> {
    let raw = std::fs::read_to_string(ads(path)).ok()?;
    let mut z = ZoneInfo { raw: raw.clone(), ..Default::default() };
    for line in raw.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("ZoneId=") {
            z.zone_id = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("HostUrl=") {
            z.host = host_of(v.trim());
        } else if z.host.is_none() {
            if let Some(v) = line.strip_prefix("ReferrerUrl=") {
                z.host = host_of(v.trim());
            }
        }
    }
    Some(z)
}

fn host_of(url: &str) -> Option<String> {
    let rest = url.split("://").nth(1)?;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?;
    (!host.is_empty()).then(|| host.to_string())
}

/// Give a file derived from a downloaded document the same Mark-of-the-Web.
pub fn copy_zone(z: &ZoneInfo, dest: &Path) {
    if z.untrusted() && !z.raw.is_empty() {
        let _ = std::fs::write(ads(dest), &z.raw);
    }
}

// ---------- attachments through Windows' attachment services ----------

const CLIENT_GUID: GUID = GUID::from_u128(0x5a7d1c2e_3f4b_4c8a_9e61_0b2d7f3a9c11);

pub const DANGEROUS_EXTS: &[&str] = &[
    "exe", "com", "scr", "pif", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "msi", "msp",
    "lnk", "url", "reg", "cpl", "jar", "dll", "sys", "inf", "iso", "img", "vhd", "vhdx", "appx", "msix", "chm", "scf",
    "docm", "xlsm", "pptm",
];

pub fn is_dangerous(name: &str) -> bool {
    let ext = Path::new(name).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    DANGEROUS_EXTS.contains(&ext.as_str())
}

/// Write `bytes` to `dest`, then let Windows check it (IAttachmentExecute::Save runs the
/// installed antivirus and applies the Internet zone mark). A blocked file is removed.
pub fn save_attachment_securely(bytes: &[u8], dest: &Path, source: Option<&str>) -> Result<(), String> {
    std::fs::write(dest, bytes).map_err(|e| friendly_io_error(&e, dest))?;
    let dest_s = dest.to_string_lossy().into_owned();
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let src = source.map(|s| s.to_string()).unwrap_or_else(|| "about:internet".into());
    let r = std::thread::spawn(move || -> Result<(), String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let res = (|| -> Result<(), String> {
                let ae: IAttachmentExecute = CoCreateInstance(&AttachmentServices, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
                ae.SetClientGuid(&CLIENT_GUID).map_err(|e| e.to_string())?;
                ae.SetLocalPath(&HSTRING::from(dest_s.as_str())).map_err(|e| e.to_string())?;
                ae.SetFileName(&HSTRING::from(name.as_str())).map_err(|e| e.to_string())?;
                ae.SetSource(&HSTRING::from(src.as_str())).map_err(|e| e.to_string())?;
                ae.Save().map_err(|e| format!("blocked: {e}"))?;
                Ok(())
            })();
            CoUninitialize();
            res
        }
    })
    .join()
    .unwrap_or_else(|_| Err("attachment check failed".into()));
    if let Err(e) = r {
        if e.starts_with("blocked") || !dest.exists() {
            let _ = std::fs::remove_file(dest);
            return Err("Windows Security blocked this attachment, so it was not saved.".into());
        }
        // Attachment services unavailable: the file is written; still mark it as downloaded.
        let _ = std::fs::write(ads(dest), "[ZoneTransfer]\r\nZoneId=3\r\n");
    }
    Ok(())
}

// ---------- Windows Security errors ----------

pub fn cfa_enabled() -> bool {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD};
    let mut v = 0u32;
    let mut size = 4u32;
    let key = HSTRING::from(r"SOFTWARE\Microsoft\Windows Defender\Windows Defender Exploit Guard\Controlled Folder Access");
    unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, &key, &HSTRING::from("EnableControlledFolderAccess"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut size))
            .is_ok()
            && v == 1
    }
}

pub fn friendly_io_error(e: &std::io::Error, path: &Path) -> String {
    match e.raw_os_error() {
        Some(225) | Some(226) => "Windows Security blocked this file because it contains a threat.".into(),
        Some(5) if cfa_enabled() => format!(
            "Windows Security's Controlled folder access blocked saving to {}. Allow Paperlight in Windows Security > Virus & threat protection > Ransomware protection.",
            path.parent().map(|p| p.display().to_string()).unwrap_or_default()
        ),
        Some(5) => format!("Access to {} was denied.", path.display()),
        Some(32) | Some(33) => format!("{} is open in another program.", path.display()),
        Some(2) | Some(3) => format!("{} was not found.", path.display()),
        _ => format!("{}: {e}", path.display()),
    }
}

/// Check a path can be read before MuPDF opens it, so Defender blocks show a clear reason.
pub fn precheck_read(path: &Path) -> Result<(), String> {
    std::fs::File::open(path).map(|_| ()).map_err(|e| friendly_io_error(&e, path))
}

/// Check a destination is writable (Controlled folder access shows up here).
pub fn precheck_write(dest: &Path) -> Result<(), String> {
    let probe = dest.with_file_name(format!(".plt-probe-{}", std::process::id()));
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => Err(friendly_io_error(&e, dest)),
    }
}
