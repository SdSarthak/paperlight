//! Paperlight: a light, fast PDF app (Tauri 2 + MuPDF).

pub mod commands;
pub mod engine;
pub mod office;
pub mod ocr;
pub mod perf;
pub mod platform;
pub mod print;
pub mod protocol;
pub mod security;
pub mod settings;
pub mod snap;
pub mod webview;

use std::path::PathBuf;
use std::sync::OnceLock;
use std::thread::JoinHandle;

use parking_lot::Mutex;
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use commands::OpenResult;

type Boot = Mutex<Option<JoinHandle<Vec<OpenResult>>>>;

fn boot() -> &'static Boot {
    static B: OnceLock<Boot> = OnceLock::new();
    B.get_or_init(|| Mutex::new(None))
}

/// Results of opening the files given on the command line (started before the window exists).
pub fn take_boot_results() -> Vec<OpenResult> {
    let h = boot().lock().take();
    match h {
        Some(h) => h.join().unwrap_or_default(),
        None => Vec::new(),
    }
}

fn file_args(args: impl Iterator<Item = String>, cwd: Option<&str>) -> Vec<PathBuf> {
    args.filter(|a| !a.starts_with("--") && !a.starts_with('-'))
        .map(|a| {
            let p = PathBuf::from(&a);
            match (p.is_absolute(), cwd) {
                (false, Some(c)) => PathBuf::from(c).join(p),
                _ => p,
            }
        })
        .filter(|p| p.is_file())
        .collect()
}

/// Same arithmetic as the UI (src/viewer/layout.ts) so the pre-rendered tiles are the ones the
/// UI will ask for.
fn predicted_scale(page_w: f32, view: Option<&settings::ViewState>, s: &settings::Settings) -> Option<f64> {
    if s.viewer_w < 200.0 {
        return None;
    }
    const PAD: f64 = 24.0;
    let css = match view.map(|v| v.zoom_mode.as_str()).unwrap_or(s.default_zoom.as_str()) {
        "custom" => view.map(|v| v.scale).filter(|v| *v > 0.0)?,
        "fit-page" | "actual" => return None,
        _ => ((s.viewer_w - 2.0 * PAD) / page_w as f64).min(8.0),
    };
    let css = (css * 10000.0).round() / 10000.0;
    Some(css * s.dpr.max(1.0))
}

fn start_boot_open(files: Vec<PathBuf>) {
    if files.is_empty() {
        return;
    }
    let h = std::thread::Builder::new()
        .name("boot-open".into())
        .spawn(move || {
            perf::mark("boot open thread started");
            let s = settings::get();
            let mut out = Vec::new();
            for (i, f) in files.iter().enumerate() {
                let r = commands::open_one(f, None);
                if i == 0 {
                    if let OpenResult::Ok { info, view } = &r {
                        perf::mark(&format!("document parsed: {} pages", info.sizes.len()));
                        let page = view.as_ref().filter(|_| s.restore_position).map(|v| v.page).unwrap_or(0).min(info.sizes.len().saturating_sub(1));
                        let fmt = if s.tile_format == "png" { engine::render::Fmt::Png } else { engine::render::Fmt::Bmp };
                        if let (Some(sz), Ok(h)) = (info.sizes.get(page), engine::manager().get(info.id)) {
                            if let Some(scale) = predicted_scale(sz[0], view.as_ref(), &s) {
                                let rows = ((s.viewer_h.max(600.0) * s.dpr.max(1.0)) / engine::render::TILE as f64).ceil() as u32 + 1;
                                engine::render::prerender(h, page, scale as f32, rows, fmt);
                            }
                        }
                    }
                }
                out.push(r);
            }
            out
        })
        .ok();
    *boot().lock() = h;
}

pub fn run() {
    // Before anything else loads: safe DLL search, image-load and font mitigations.
    security::harden_process();
    security::quiet_c_stdio();
    // `paperlight.exe --unregister`: remove a portable copy's PDF-app registration (Scoop uninstall)
    // and exit without opening a window.
    if std::env::args().nth(1).as_deref() == Some("--unregister") {
        platform::unregister();
        return;
    }
    perf::mark("main entered");
    // MuPDF resource store cap (decoded fonts/images); keeps memory flat on big documents.
    let _ = mupdf::set_store_max_size(64 << 20);
    // Non-embedded fonts come straight from C:\Windows\Fonts (no slow system-wide enumeration).
    engine::fonts::install();

    let files = file_args(std::env::args().skip(1), None);
    start_boot_open(files);

    let s = settings::get();
    let dark = match s.theme.as_str() {
        "dark" => true,
        "light" => false,
        _ => platform::system_dark(),
    };

    let app = tauri::Builder::default()
        // Must be first: a second launch hands its files over and exits before any webview starts.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            let files: Vec<String> = file_args(argv.into_iter().skip(1), Some(&cwd))
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
            let _ = app.emit("open-files", files);
        }))
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("plt", |_ctx, request, responder| {
            protocol::handle(request, responder);
        })
        .invoke_handler(tauri::generate_handler![
            commands::startup,
            commands::perf_mark,
            commands::since_start,
            commands::open_files,
            commands::close_doc,
            commands::doc_info,
            commands::set_viewport,
            commands::get_settings,
            commands::save_settings,
            commands::save_view,
            commands::remove_recent,
            commands::recent_files,
            commands::app_exit,
            commands::default_app_status,
            commands::open_default_apps_settings,
            commands::open_external,
            commands::reveal_in_explorer,
            commands::file_exists,
            commands::file_mtime,
            commands::trim_memory,
            commands::memory_stats,
            commands::page_text,
            commands::search,
            commands::plain_text,
            commands::outline,
            commands::metadata,
            commands::attachments,
            commands::save_attachment,
            commands::is_dangerous_name,
            commands::enable_scripts,
            security::security_status,
            office::office_security_check,
            commands::links,
            commands::annots_page,
            commands::annots_all,
            commands::annot_create,
            commands::annot_update,
            commands::annot_delete,
            commands::apply_redactions,
            commands::flatten,
            commands::fields_page,
            commands::field_set,
            commands::fields_reset,
            commands::pages_with_fields,
            commands::undo,
            commands::redo,
            commands::journal,
            commands::pages_rotate,
            commands::pages_delete,
            commands::pages_reorder,
            commands::pages_duplicate,
            commands::pages_insert_blank,
            commands::pages_insert_file,
            commands::pages_replace,
            commands::pages_extract,
            commands::pages_split,
            commands::pages_crop,
            commands::edit_text,
            commands::add_text,
            commands::image_size,
            commands::add_image,
            commands::delete_image,
            commands::add_link,
            commands::remove_links,
            commands::stamp,
            commands::save,
            commands::create_pdf,
            commands::export_images,
            commands::export_text,
            commands::export_html,
            commands::extract_images,
            office::office_status,
            office::export_office,
            ocr::ocr_languages,
            ocr::ocr_run,
            ocr::ocr_cancel,
            print::printers,
            print::print_doc,
            print::printer_properties,
            webview::url_to_pdf,
            print::print_cancel,
            webview::signatures_get,
            webview::signatures_set,
        ])
        .setup(move |app| {
            perf::mark("tauri setup");
            let s = settings::get();
            let mut b = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Paperlight")
                .min_inner_size(640.0, 420.0)
                .decorations(s.native_titlebar)
                .transparent(!s.native_titlebar)
                // Only a forced Settings choice pins the theme: Some(..) also pins WebView2's
                // prefers-color-scheme, and then Windows theme changes never reach the page.
                .theme(match s.theme.as_str() {
                    "dark" => Some(tauri::Theme::Dark),
                    "light" => Some(tauri::Theme::Light),
                    _ => None,
                })
                .background_color(if dark { tauri::window::Color(28, 28, 30, 255) } else { tauri::window::Color(236, 236, 238, 255) })
                // The theme for the very first render, before the UI can ask over IPC: main.ts
                // applies it before mounting, so a dark-mode start never paints a light frame.
                .initialization_script(if dark { "window.__PL_BOOT_DARK__ = true;" } else { "window.__PL_BOOT_DARK__ = false;" })
                .visible(true)
                .focused(true)
                // The main window only ever shows the app itself; any other navigation is refused
                // (links leave through open_external after a confirmation).
                .on_navigation(|u| {
                    matches!(u.scheme(), "tauri") || u.host_str() == Some("tauri.localhost") || (cfg!(debug_assertions) && u.host_str() == Some("localhost"))
                });
            if !s.native_titlebar {
                b = b.effects(tauri::window::EffectsBuilder::new().effect(tauri::window::Effect::Mica).build());
            }
            match &s.window {
                Some(w) if w.w >= 640 && w.h >= 420 => {
                    b = b.inner_size(w.w as f64, w.h as f64).position(w.x as f64, w.y as f64);
                }
                _ => {
                    b = b.inner_size(1200.0, 820.0).center();
                }
            }
            let maximized = s.window.as_ref().map(|w| w.maximized).unwrap_or(false);
            let win = b.build()?;
            if maximized {
                let _ = win.maximize();
            }
            perf::mark("window built");
            webview::after_create(&win);
            if !s.native_titlebar {
                if let Ok(h) = win.hwnd() {
                    snap::install(app.handle(), windows::Win32::Foundation::HWND(h.0 as *mut _));
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Paperlight");

    app.run(|handle, event| match event {
        tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. } if label == "main" => {
            // Nothing stays behind: closing the window ends the process.
            handle.exit(0);
        }
        tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Resized(_), .. } if label == "main" => {
            if let Some(w) = handle.get_webview_window("main") {
                let minimized = w.is_minimized().unwrap_or(false);
                commands::minimized_changed(w, minimized);
            }
        }
        tauri::RunEvent::ExitRequested { .. } => {
            for id in engine::manager().ids() {
                engine::manager().close(id);
            }
            office::cleanup();
            office::remove_temp_dir();
        }
        _ => {}
    });
}
