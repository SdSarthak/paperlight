//! Windows 11 Snap Layouts for the custom title bar.
//!
//! The WebView covers the whole client area, so Windows never learns where our maximize button
//! is. A tiny invisible child window sits on top of that button and answers WM_NCHITTEST with
//! HTMAXBUTTON itself (the approach Windows Terminal uses for its drag bar). That is what makes
//! Windows show the snap-layout flyout on hover. It must answer itself: HTTRANSPARENT would pass
//! the hit test on only to windows of the same thread, and the WebView's windows below belong to
//! another process, so the hit test would end in the page. The overlay also reports hover to the
//! UI (the page cannot see it) and toggles maximize/restore on click.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::OnceLock;

use tauri::Emitter;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetParent, IsZoomed, RegisterClassW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow,
    HTMAXBUTTON, HWND_TOP, LWA_ALPHA, SWP_NOACTIVATE, SW_MAXIMIZE, SW_RESTORE, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_SIZE, WNDCLASSW,
    WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_VISIBLE,
};

static OVERLAY: AtomicIsize = AtomicIsize::new(0);
// The overlay takes the mouse over the maximize button, so the WebView never sees the hover:
// the UI is told instead (event "snap-hover") and highlights the button itself.
static HOVER: AtomicBool = AtomicBool::new(false);
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
const WM_NCMOUSEMOVE: u32 = 0x00A0;
const WM_NCMOUSELEAVE: u32 = 0x02A2;

fn set_hover(on: bool) {
    if HOVER.swap(on, Ordering::Relaxed) != on {
        if let Some(app) = APP.get() {
            let _ = app.emit("snap-hover", on);
        }
    }
}

// Must match the title bar layout in src/app/TitleBar.svelte: buttons are 46 x 32 CSS px,
// maximize is the second from the right.
const BTN_W: i32 = 46;
const BTN_H: i32 = 32;

fn max_button_rect(hwnd: HWND) -> RECT {
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as i32;
    let s = |v: i32| v * dpi / 96;
    RECT { left: rc.right - s(BTN_W * 2), top: 0, right: rc.right - s(BTN_W), bottom: s(BTN_H) }
}

/// Non-client mouse messages for the maximize button. `track` is the window the mouse is over
/// (for leave tracking), `top` the main window that is maximized or restored.
fn button_msg(track: HWND, top: HWND, msg: u32, wp: WPARAM) -> Option<LRESULT> {
    let on_button = wp.0 as u32 == HTMAXBUTTON;
    match msg {
        WM_NCMOUSEMOVE if on_button => {
            if !HOVER.load(Ordering::Relaxed) {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: track, dwHoverTime: 0 };
                unsafe {
                    let _ = TrackMouseEvent(&mut t);
                }
            }
            set_hover(true);
            Some(LRESULT(0))
        }
        WM_NCMOUSEMOVE => {
            set_hover(false);
            None
        }
        WM_NCMOUSELEAVE => {
            set_hover(false);
            None
        }
        WM_NCLBUTTONDOWN if on_button => Some(LRESULT(0)),
        WM_NCLBUTTONUP if on_button => {
            set_hover(false);
            unsafe {
                let _ = ShowWindow(top, if IsZoomed(top).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
            }
            Some(LRESULT(0))
        }
        _ => None,
    }
}

unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCHITTEST {
        return LRESULT(HTMAXBUTTON as isize);
    }
    let top = unsafe { GetParent(hwnd) }.unwrap_or_default();
    if let Some(r) = button_msg(hwnd, top, msg, wp) {
        return r;
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    match msg {
        WM_NCHITTEST => {
            let pt = POINT { x: (lp.0 & 0xffff) as i16 as i32, y: ((lp.0 >> 16) & 0xffff) as i16 as i32 };
            let mut c = pt;
            unsafe {
                let _ = ScreenToClient(hwnd, &mut c);
            }
            let r = max_button_rect(hwnd);
            if c.x >= r.left && c.x < r.right && c.y >= r.top && c.y < r.bottom {
                return LRESULT(HTMAXBUTTON as isize);
            }
        }
        WM_NCMOUSEMOVE | WM_NCMOUSELEAVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONUP => {
            if let Some(r) = button_msg(hwnd, hwnd, msg, wp) {
                return r;
            }
        }
        WM_SIZE => {
            let ov = OVERLAY.load(Ordering::Relaxed);
            if ov != 0 {
                let r = max_button_rect(hwnd);
                unsafe {
                    let _ = SetWindowPos(HWND(ov as *mut _), Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE);
                }
            }
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

/// Install on the main window (custom title bar only).
pub fn install(app: &tauri::AppHandle, hwnd: HWND) {
    let _ = APP.set(app.clone());
    unsafe {
        let Ok(hinst) = GetModuleHandleW(PCWSTR::null()) else {
            crate::perf::mark("snap: no module handle");
            return;
        };
        let class = w!("PaperlightSnapOverlay");
        let wc = WNDCLASSW { lpfnWndProc: Some(overlay_proc), hInstance: hinst.into(), lpszClassName: class, ..Default::default() };
        RegisterClassW(&wc);
        let r = max_button_rect(hwnd);
        let Ok(ov) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE,
            class,
            w!(""),
            WS_CHILD | WS_VISIBLE,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            Some(hwnd),
            None,
            Some(hinst.into()),
            None,
        ) else {
            // e.g. a manifest without <compatibility>: layered child windows need Windows 8+ mode
            crate::perf::mark("snap: overlay window not created");
            return;
        };
        // fully transparent but still part of the window tree
        let _ = SetLayeredWindowAttributes(ov, windows::Win32::Foundation::COLORREF(0), 1, LWA_ALPHA);
        let _ = SetWindowPos(ov, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE);
        OVERLAY.store(ov.0 as isize, Ordering::Relaxed);
        let ok = SetWindowSubclass(hwnd, Some(main_proc), 0x504c, 0).as_bool();
        crate::perf::mark(if ok { "snap: installed" } else { "snap: subclass failed" });
    }
}
