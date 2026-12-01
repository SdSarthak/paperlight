//! Windows integration: theme, accent colour, default-app status, shell helpers, memory trim.

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Registry::{RegGetValueW, HKEY, HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn reg_dword(root: HKEY, key: &str, value: &str) -> Option<u32> {
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let k = HSTRING::from(key);
    let v = HSTRING::from(value);
    let r = unsafe {
        RegGetValueW(root, &k, &v, RRF_RT_REG_DWORD, None, Some(&mut data as *mut u32 as *mut _), Some(&mut size))
    };
    r.is_ok().then_some(data)
}

fn reg_string(root: HKEY, key: &str, value: &str) -> Option<String> {
    let k = HSTRING::from(key);
    let v = HSTRING::from(value);
    let mut size: u32 = 0;
    unsafe {
        if RegGetValueW(root, &k, &v, RRF_RT_REG_SZ, None, None, Some(&mut size)).is_err() || size == 0 {
            return None;
        }
        let mut buf = vec![0u16; (size as usize / 2) + 1];
        if RegGetValueW(root, &k, &v, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)).is_err() {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

/// Windows "Choose your app mode": true = dark.
pub fn system_dark() -> bool {
    reg_dword(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme")
        .map(|v| v == 0)
        .unwrap_or(false)
}

/// The Windows accent colour as #rrggbb.
pub fn accent_color() -> Option<String> {
    // AccentColor is stored as 0xAABBGGRR.
    let v = reg_dword(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\DWM", "AccentColor")?;
    let (r, g, b) = (v & 0xff, (v >> 8) & 0xff, (v >> 16) & 0xff);
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

#[derive(serde::Serialize)]
pub struct DefaultAppStatus {
    pub registered: bool,
    pub is_default: bool,
    pub current_progid: Option<String>,
}

/// The ProgId that really opens .pdf files for this user. Asks Windows (QueryCurrentDefault,
/// effective level) rather than reading registry keys whose layout changes: Windows 11 builds
/// from 2025 keep the choice in UserChoiceLatest\ProgId and leave the old UserChoice key stale.
fn current_pdf_progid() -> Option<String> {
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{ApplicationAssociationRegistration, IApplicationAssociationRegistration, AL_EFFECTIVE, AT_FILEEXTENSION};
    let from_api = unsafe {
        // S_OK / S_FALSE must be balanced by CoUninitialize; RPC_E_CHANGED_MODE (already set up
        // differently on this thread) must not be, but COM is usable either way.
        let inited = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let r = CoCreateInstance::<_, IApplicationAssociationRegistration>(&ApplicationAssociationRegistration, None, CLSCTX_INPROC_SERVER)
            .and_then(|reg| reg.QueryCurrentDefault(&HSTRING::from(".pdf"), AT_FILEEXTENSION, AL_EFFECTIVE))
            .ok()
            .map(|p| {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            });
        if inited {
            CoUninitialize();
        }
        r
    };
    from_api.filter(|s| !s.is_empty()).or_else(|| {
        let base = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf";
        reg_string(HKEY_CURRENT_USER, &format!(r"{base}\UserChoiceLatest\ProgId"), "ProgId")
            .or_else(|| reg_string(HKEY_CURRENT_USER, &format!(r"{base}\UserChoice"), "ProgId"))
    })
}

/// The program Windows actually starts for .pdf (follows the user's choice, whatever the registry
/// layout or how Paperlight was installed: installer, Microsoft Store package, Scoop).
fn pdf_handler_exe() -> Option<std::path::PathBuf> {
    use windows::core::PWSTR;
    use windows::Win32::UI::Shell::{AssocQueryStringW, ASSOCF_NONE, ASSOCSTR_EXECUTABLE};
    let ext = HSTRING::from(".pdf");
    let verb = HSTRING::from("open");
    let mut len: u32 = 0;
    unsafe {
        let _ = AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, &ext, &verb, None, &mut len);
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        if AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, &ext, &verb, Some(PWSTR(buf.as_mut_ptr())), &mut len).is_err() {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n])))
    }
}

fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x.to_string_lossy().eq_ignore_ascii_case(&y.to_string_lossy()),
        _ => false,
    }
}

pub fn default_app_status() -> DefaultAppStatus {
    let current = current_pdf_progid();
    let runs_us = match (pdf_handler_exe(), std::env::current_exe()) {
        (Some(handler), Ok(me)) => same_file(&handler, &me),
        _ => false,
    };
    let registered = reg_string(HKEY_CURRENT_USER, r"Software\RegisteredApplications", "Paperlight").is_some();
    DefaultAppStatus {
        registered,
        is_default: runs_us || current.as_deref().map(|p| p.eq_ignore_ascii_case("Paperlight.Pdf")).unwrap_or(false),
        current_progid: current,
    }
}

fn shell_open(target: &str) -> Result<(), String> {
    let t = HSTRING::from(target);
    let r = unsafe { ShellExecuteW(Some(HWND::default()), &HSTRING::from("open"), &t, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as isize > 32 {
        Ok(())
    } else {
        Err("Windows could not open that.".into())
    }
}

/// Settings > Default apps, on Paperlight's own page (Windows 11).
/// Settings > Default apps, opened on Paperlight's own page.
pub fn open_default_apps_settings() -> Result<(), String> {
    if let Some(aumid) = package_aumid() {
        // Microsoft Store (MSIX) install: the package declares the .pdf association itself.
        return shell_open(&format!("ms-settings:defaultapps?registeredAUMID={aumid}")).or_else(|_| shell_open("ms-settings:defaultapps"));
    }
    // The installer registers Paperlight; a portable / Scoop copy registers itself now (current user
    // only), so that Settings can list it.
    ensure_registered();
    shell_open("ms-settings:defaultapps?registeredAppUser=Paperlight").or_else(|_| shell_open("ms-settings:defaultapps"))
}

/// The app's AppUserModelID when it runs from an MSIX package (Microsoft Store), else None.
pub fn package_aumid() -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
    use windows::Win32::Storage::Packaging::Appx::GetCurrentApplicationUserModelId;
    let mut len: u32 = 0;
    unsafe {
        if GetCurrentApplicationUserModelId(&mut len, None) != ERROR_INSUFFICIENT_BUFFER || len == 0 {
            return None; // APPMODEL_ERROR_NO_APPLICATION: not packaged
        }
        let mut buf = vec![0u16; len as usize];
        if GetCurrentApplicationUserModelId(&mut len, Some(PWSTR(buf.as_mut_ptr()))) != ERROR_SUCCESS {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]))
    }
}

const PROGID: &str = r"Software\Classes\Paperlight.Pdf";
const APP_KEY: &str = r"Software\Classes\Applications\paperlight.exe";
const CAPS: &str = r"Software\Paperlight\Capabilities";

fn reg_set(key: &str, name: Option<&str>, value: &str) -> bool {
    use windows::Win32::System::Registry::{RegSetKeyValueW, REG_SZ};
    let data: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let k = HSTRING::from(key);
    let n = name.map(HSTRING::from);
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &k,
            n.as_ref().map(|h| PCWSTR(h.as_ptr())).unwrap_or(PCWSTR::null()),
            REG_SZ.0,
            Some(data.as_ptr() as *const _),
            (data.len() * 2) as u32,
        )
        .is_ok()
    }
}

/// The exe that Paperlight's ProgId opens, if it is registered and that file still exists.
fn registered_exe() -> Option<std::path::PathBuf> {
    reg_string(HKEY_CURRENT_USER, r"Software\RegisteredApplications", "Paperlight")?;
    let cmd = reg_string(HKEY_CURRENT_USER, &format!(r"{PROGID}\shell\open\command"), "")?;
    let exe = cmd.trim_start().strip_prefix('"').and_then(|s| s.split('"').next()).map(std::path::PathBuf::from)?;
    exe.exists().then_some(exe)
}

/// Register Paperlight as a PDF app for the current user (the same keys the installer writes:
/// src-tauri/nsis/hooks.nsh), unless an existing registration still points at a real exe.
pub fn ensure_registered() {
    if registered_exe().is_some() {
        return;
    }
    let Ok(me) = std::env::current_exe() else { return };
    let exe = me.to_string_lossy().into_owned();
    let open = format!("\"{exe}\" \"%1\"");
    reg_set(PROGID, None, "PDF Document");
    reg_set(&format!(r"{PROGID}\DefaultIcon"), None, &format!("\"{exe}\",0"));
    reg_set(&format!(r"{PROGID}\shell\open\command"), None, &open);
    reg_set(r"Software\Classes\.pdf\OpenWithProgids", Some("Paperlight.Pdf"), "");
    reg_set(APP_KEY, Some("FriendlyAppName"), "Paperlight");
    reg_set(&format!(r"{APP_KEY}\SupportedTypes"), Some(".pdf"), "");
    reg_set(&format!(r"{APP_KEY}\shell\open\command"), None, &open);
    reg_set(CAPS, Some("ApplicationName"), "Paperlight");
    reg_set(CAPS, Some("ApplicationDescription"), "A light, fast PDF viewer and editor.");
    reg_set(CAPS, Some("ApplicationIcon"), &format!("\"{exe}\",0"));
    reg_set(&format!(r"{CAPS}\FileAssociations"), Some(".pdf"), "Paperlight.Pdf");
    reg_set(r"Software\RegisteredApplications", Some("Paperlight"), CAPS);
    notify_assoc_changed();
}

/// `paperlight.exe --unregister` (used by the Scoop uninstaller): remove the registration, but only
/// if it belongs to this exe; an installed copy's registration is left alone.
pub fn unregister() {
    use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegDeleteTreeW};
    let Ok(me) = std::env::current_exe() else { return };
    match registered_exe() {
        Some(exe) if same_file(&exe, &me) => {}
        _ => return,
    }
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(PROGID));
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(APP_KEY));
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(r"Software\Paperlight"));
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(r"Software\Classes\.pdf\OpenWithProgids"), &HSTRING::from("Paperlight.Pdf"));
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(r"Software\RegisteredApplications"), &HSTRING::from("Paperlight"));
    }
    notify_assoc_changed();
}

fn notify_assoc_changed() {
    use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// Only web and mail links leave the app; anything else (file:, javascript:, ...) is refused.
pub fn open_external(url: &str) -> Result<(), String> {
    let l = url.trim().to_ascii_lowercase();
    if l.starts_with("http://") || l.starts_with("https://") || l.starts_with("mailto:") {
        shell_open(url.trim())
    } else {
        Err("Only web and e-mail links can be opened.".into())
    }
}

pub fn reveal_in_explorer(path: &str) -> Result<(), String> {
    let arg = format!("/select,\"{path}\"");
    std::process::Command::new("explorer.exe").arg(arg).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Give memory back to Windows (called when minimised for a while).
pub fn trim_working_set() {
    use windows::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let _ = K32EmptyWorkingSet(GetCurrentProcess());
    }
}

/// Paperlight's own install folder (for the "installed" check in tests and diagnostics).
pub fn exe_dir() -> Option<std::path::PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()))
}
