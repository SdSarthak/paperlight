//! WebView2 specifics: memory target, hardened settings, and HTML/Markdown/TXT/URL -> PDF via
//! PrintToPdf in a hidden window that is destroyed right after (it would otherwise keep the
//! app alive). Helper windows get no IPC permissions (capabilities name only "main").

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Environment6, ICoreWebView2Settings, ICoreWebView2Settings4, ICoreWebView2Settings5, ICoreWebView2Settings6,
    ICoreWebView2_19, ICoreWebView2_2, ICoreWebView2_7, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT,
};
use webview2_com::PrintToPdfCompletedHandler;
use windows::core::{Interface, HSTRING};

use crate::commands::blocking;
use crate::engine::{info, manager, EResult, OpenError};
use crate::settings::{self, SavedSignature};

fn app_slot() -> &'static OnceLock<AppHandle> {
    static A: OnceLock<AppHandle> = OnceLock::new();
    &A
}

pub fn set_app(app: AppHandle) {
    let _ = app_slot().set(app);
}

/// Ask WebView2 to use less memory (minimised) or go back to normal.
pub fn set_memory_target(w: &WebviewWindow, low: bool) {
    let _ = w.with_webview(move |wv| unsafe {
        if let Ok(core) = wv.controller().CoreWebView2() {
            if let Ok(c19) = core.cast::<ICoreWebView2_19>() {
                let _ = c19.SetMemoryUsageTargetLevel(if low {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                });
            }
        }
    });
}

/// Hardened WebView settings for the main window: no browser context menu, no browser
/// shortcuts (reload, browser find/print, devtools), no autofill or password saving, no zoom
/// (the app does its own), no status bar.
pub fn harden(w: &WebviewWindow) {
    let release = !cfg!(debug_assertions);
    let _ = w.with_webview(move |wv| unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else { return };
        let Ok(s) = core.Settings() else { return };
        apply_settings(&s, release);
    });
}

unsafe fn apply_settings(s: &ICoreWebView2Settings, release: bool) {
    let _ = s.SetIsStatusBarEnabled(false);
    let _ = s.SetIsZoomControlEnabled(false);
    let _ = s.SetIsBuiltInErrorPageEnabled(false);
    if release {
        let _ = s.SetAreDefaultContextMenusEnabled(false);
        let _ = s.SetAreDevToolsEnabled(false);
    }
    if let Ok(s4) = s.cast::<ICoreWebView2Settings4>() {
        let _ = s4.SetIsGeneralAutofillEnabled(false);
        let _ = s4.SetIsPasswordAutosaveEnabled(false);
    }
    if let Ok(s5) = s.cast::<ICoreWebView2Settings5>() {
        let _ = s5.SetIsPinchZoomEnabled(false);
    }
    if let Ok(s6) = s.cast::<ICoreWebView2Settings6>() {
        let _ = s6.SetIsSwipeNavigationEnabled(false);
    }
    if release {
        if let Ok(s3) = s.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings3>() {
            let _ = s3.SetAreBrowserAcceleratorKeysEnabled(false);
        }
    }
}

pub fn after_create(w: &WebviewWindow) {
    set_app(w.app_handle().clone());
    harden(w);
}

// ---------- HTML / Markdown / TXT / URL -> PDF ----------

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

const PAGE_CSS: &str = "body{font-family:'Segoe UI',Arial,sans-serif;font-size:11pt;line-height:1.5;color:#111;margin:0}\
pre,code{font-family:Consolas,'Courier New',monospace;font-size:10pt}pre{white-space:pre-wrap;word-wrap:break-word}\
table{border-collapse:collapse}td,th{border:1px solid #bbb;padding:4px 8px}img{max-width:100%}h1,h2,h3{line-height:1.25}";

fn temp_html(name: &str, body: &str) -> EResult<PathBuf> {
    let p = crate::office::temp_dir().join(format!("{name}-{}.html", std::process::id()));
    let doc = format!("<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>{PAGE_CSS}</style></head><body>{body}</body></html>");
    std::fs::write(&p, doc).map_err(|e| e.to_string())?;
    Ok(p)
}

/// Local HTML / Markdown / TXT file -> PDF (scripts disabled: these render as static pages).
pub fn file_to_pdf(src: &Path, dest: &Path) -> EResult<()> {
    let ext = src.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let (page, cleanup) = match ext.as_str() {
        "md" | "markdown" => {
            let md = std::fs::read_to_string(src).map_err(|e| e.to_string())?;
            let mut out = String::new();
            let parser = pulldown_cmark::Parser::new_ext(&md, pulldown_cmark::Options::all());
            pulldown_cmark::html::push_html(&mut out, parser);
            (temp_html("md", &out)?, true)
        }
        "txt" => {
            let bytes = std::fs::read(src).map_err(|e| e.to_string())?;
            let text = String::from_utf8(bytes.clone()).unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect());
            (temp_html("txt", &format!("<pre>{}</pre>", html_escape(&text)))?, true)
        }
        _ => (src.to_path_buf(), false),
    };
    let url = tauri::Url::from_file_path(std::fs::canonicalize(&page).map_err(|e| e.to_string())?.to_string_lossy().trim_start_matches(r"\\?\"))
        .map_err(|_| "bad path".to_string())?;
    let r = print_url_to_pdf(url, dest, false);
    if cleanup {
        let _ = std::fs::remove_file(&page);
    }
    r
}

static N: AtomicU32 = AtomicU32::new(0);

fn print_url_to_pdf(url: tauri::Url, dest: &Path, scripts: bool) -> EResult<()> {
    let app = app_slot().get().ok_or("app not ready")?.clone();
    let label = format!("pdfgen{}", N.fetch_add(1, Ordering::SeqCst));
    let (tx, rx) = crossbeam_channel::bounded::<EResult<()>>(1);
    let dest_s = dest.to_string_lossy().into_owned();
    let target = url.clone();
    let tx_load = tx.clone();
    let started = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let started2 = started.clone();
    let w = WebviewWindowBuilder::new(&app, &label, WebviewUrl::External("about:blank".parse().unwrap()))
        .visible(false)
        .inner_size(900.0, 1200.0)
        .skip_taskbar(true)
        .on_navigation(|u| matches!(u.scheme(), "http" | "https" | "file" | "about" | "data"))
        .on_page_load(move |w, payload| {
            if payload.event() != PageLoadEvent::Finished || payload.url().scheme() == "about" {
                return;
            }
            if started2.swap(true, Ordering::SeqCst) {
                return;
            }
            let tx = tx_load.clone();
            let dest = dest_s.clone();
            // let late images/fonts settle
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(600));
                let tx_err = tx.clone();
                let tx_fail = tx.clone();
                let r = w.with_webview(move |wv| unsafe {
                    let result = (|| -> windows::core::Result<()> {
                        let core = wv.controller().CoreWebView2()?;
                        let c7: ICoreWebView2_7 = core.cast()?;
                        let env = core.cast::<ICoreWebView2_2>()?.Environment()?;
                        let env6: ICoreWebView2Environment6 = env.cast()?;
                        let ps = env6.CreatePrintSettings()?;
                        let _ = ps.SetShouldPrintBackgrounds(true);
                        let _ = ps.SetShouldPrintHeaderAndFooter(false);
                        let _ = ps.SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT);
                        let _ = ps.SetPageWidth(8.27);
                        let _ = ps.SetPageHeight(11.69);
                        for m in [0.5f64] {
                            let _ = ps.SetMarginTop(m);
                            let _ = ps.SetMarginBottom(m);
                            let _ = ps.SetMarginLeft(m);
                            let _ = ps.SetMarginRight(m);
                        }
                        let tx_done = tx.clone();
                        let handler = PrintToPdfCompletedHandler::create(Box::new(move |hr, ok| {
                            let _ = tx_done.send(match (hr, ok) {
                                (Ok(()), true) => Ok(()),
                                _ => Err("The page could not be converted to PDF.".to_string()),
                            });
                            Ok(())
                        }));
                        c7.PrintToPdf(&HSTRING::from(dest.as_str()), &ps, &handler)?;
                        Ok(())
                    })();
                    if let Err(e) = result {
                        let _ = tx_err.send(Err(format!("PDF conversion failed: {e}")));
                    }
                });
                if r.is_err() {
                    let _ = tx_fail.send(Err("PDF conversion failed".into()));
                }
            });
        })
        .build()
        .map_err(|e| e.to_string())?;
    // Scripts off for local files (static rendering); then navigate.
    let target_s = target.to_string();
    let _ = w.with_webview(move |wv| unsafe {
        if let Ok(core) = wv.controller().CoreWebView2() {
            if let Ok(s) = core.Settings() {
                let _ = s.SetIsScriptEnabled(scripts);
                let _ = s.SetAreDefaultScriptDialogsEnabled(false);
                apply_settings(&s, true);
            }
            let _ = core.Navigate(&HSTRING::from(target_s.as_str()));
        }
    });
    let r = rx.recv_timeout(Duration::from_secs(90)).unwrap_or_else(|_| Err("The page took too long to load.".into()));
    let _ = w.destroy();
    if r.is_ok() && !dest.exists() {
        return Err("The page could not be converted to PDF.".into());
    }
    r
}

/// Web page -> new PDF document (opened as an unsaved tab).
#[tauri::command]
pub async fn url_to_pdf(url: String) -> EResult<info::DocInfo> {
    blocking(move || {
        let u: tauri::Url = url.trim().parse().map_err(|_| "That is not a valid web address.".to_string())?;
        if !matches!(u.scheme(), "http" | "https") {
            return Err("Only http and https addresses can be converted.".into());
        }
        let tmp = crate::office::temp_dir().join(format!("web-{}-{}.pdf", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        print_url_to_pdf(u.clone(), &tmp, true)?;
        let host = u.host_str().map(|h| h.to_string());
        let t2 = tmp.clone();
        let h = manager()
            .open_new(move || {
                let doc = crate::engine::pages::open_as_pdf(&t2, None)?;
                Ok((doc, None, Some("web".into())))
            })
            .map_err(|e| match e {
                OpenError::NeedsPassword => "password".to_string(),
                OpenError::Other(m) => m,
            })?;
        // A page from the internet is treated like a downloaded file.
        let zone = crate::security::ZoneInfo { zone_id: 3, host: host.clone(), raw: format!("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl={}\r\n", u) };
        h.call(move |st| st.zone = Some(zone))?;
        let _ = std::fs::remove_file(&tmp);
        let revs = h.page_revs.read().clone();
        h.call(move |st| info::doc_info(st, revs))?
    })
    .await
}

#[tauri::command]
pub fn signatures_get() -> Vec<SavedSignature> {
    settings::signatures()
}

#[tauri::command]
pub fn signatures_set(list: Vec<SavedSignature>) -> EResult<()> {
    settings::save_signatures(&list)
}
