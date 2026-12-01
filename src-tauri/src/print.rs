//! Printing through GDI. Each page is rendered by MuPDF in horizontal bands at up to 300 dpi
//! and sent with StretchDIBits, so memory stays small even for huge pages and long documents.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, WebviewWindow};
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::Graphics::Gdi::{
    CreateDCW, DeleteDC, GetDeviceCaps, ResetDCW, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DEVMODEW, DIB_RGB_COLORS,
    DMCOLOR_COLOR, DMCOLOR_MONOCHROME, DMORIENT_LANDSCAPE, DMORIENT_PORTRAIT, DM_COLOR, DM_COPIES, DM_ORIENTATION, HDC, HORZRES,
    LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH, SRCCOPY, VERTRES,
};
use windows::Win32::Graphics::Printing::{
    ClosePrinter, DocumentPropertiesW, EnumPrintersW, GetDefaultPrinterW, OpenPrinterW, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL,
    PRINTER_HANDLE, PRINTER_INFO_4W,
};
use windows::Win32::Storage::Xps::{EndDoc, EndPage, StartDocW, StartPage, AbortDoc, DOCINFOW};

use crate::commands::blocking;
use crate::engine::{manager, render, EResult};

const DM_IN_BUFFER: u32 = 8;
const DM_IN_PROMPT: u32 = 4;
const DM_OUT_BUFFER: u32 = 2;

fn cancel() -> &'static AtomicBool {
    static C: OnceLock<AtomicBool> = OnceLock::new();
    C.get_or_init(|| AtomicBool::new(false))
}

/// DEVMODE chosen in "Printer properties", per printer, for this session.
fn devmodes() -> &'static Mutex<HashMap<String, Vec<u8>>> {
    static D: OnceLock<Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();
    D.get_or_init(|| Mutex::new(HashMap::new()))
}

fn wide_to_string(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { p.to_string().unwrap_or_default() }
}

#[derive(Serialize)]
pub struct Printer {
    pub name: String,
    pub is_default: bool,
}

#[tauri::command]
pub fn printers() -> EResult<Vec<Printer>> {
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let (mut needed, mut returned) = (0u32, 0u32);
    unsafe {
        let _ = EnumPrintersW(flags, PCWSTR::null(), 4, None, &mut needed, &mut returned);
    }
    let mut buf = vec![0u8; needed as usize + 16];
    unsafe {
        EnumPrintersW(flags, PCWSTR::null(), 4, Some(&mut buf), &mut needed, &mut returned).map_err(|e| e.to_string())?;
    }
    let mut def = vec![0u16; 512];
    let mut size = def.len() as u32;
    let default = unsafe {
        if GetDefaultPrinterW(Some(PWSTR(def.as_mut_ptr())), &mut size).as_bool() {
            String::from_utf16_lossy(&def[..size.saturating_sub(1) as usize])
        } else {
            String::new()
        }
    };
    let infos = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const PRINTER_INFO_4W, returned as usize) };
    let mut out: Vec<Printer> = infos
        .iter()
        .map(|i| {
            let name = wide_to_string(i.pPrinterName);
            Printer { is_default: name == default, name }
        })
        .collect();
    out.sort_by_key(|p| (!p.is_default, p.name.to_lowercase()));
    Ok(out)
}

fn open_printer(name: &str) -> EResult<PRINTER_HANDLE> {
    let mut h = PRINTER_HANDLE::default();
    unsafe { OpenPrinterW(&HSTRING::from(name), &mut h, None) }.map_err(|e| format!("Could not open printer {name}: {e}"))?;
    Ok(h)
}

/// Default DEVMODE for a printer (or the one picked in its properties dialog).
fn devmode_for(name: &str, hwnd: HWND, prompt: bool) -> EResult<Vec<u8>> {
    let h = open_printer(name)?;
    let hname = HSTRING::from(name);
    let size = unsafe { DocumentPropertiesW(Some(hwnd), h, &hname, None, None, 0) };
    if size <= 0 {
        unsafe {
            let _ = ClosePrinter(h);
        }
        return Err("The printer driver did not answer.".into());
    }
    let mut out = vec![0u8; size as usize];
    let input = devmodes().lock().get(name).cloned();
    let mut mode = DM_OUT_BUFFER;
    if input.is_some() {
        mode |= DM_IN_BUFFER;
    }
    if prompt {
        mode |= DM_IN_PROMPT;
    }
    let r = unsafe {
        DocumentPropertiesW(
            Some(hwnd),
            h,
            &hname,
            Some(out.as_mut_ptr() as *mut DEVMODEW),
            input.as_ref().map(|v| v.as_ptr() as *const DEVMODEW),
            mode,
        )
    };
    unsafe {
        let _ = ClosePrinter(h);
    }
    if r < 0 {
        return Err("The printer settings could not be read.".into());
    }
    // IDCANCEL (2) from the prompt keeps the old settings.
    if prompt && r == 2 {
        return input.ok_or_else(|| "cancelled".into());
    }
    Ok(out)
}

#[tauri::command]
pub async fn printer_properties(window: WebviewWindow, printer: String) -> EResult<()> {
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    blocking(move || {
        let dm = devmode_for(&printer, HWND(hwnd as *mut _), true)?;
        devmodes().lock().insert(printer, dm);
        Ok(())
    })
    .await
}

#[derive(Deserialize, Clone, Debug)]
pub struct PrintOptions {
    pub printer: String,
    pub pages: Vec<usize>,
    pub copies: u32,
    #[serde(default)]
    pub collate: bool,
    /// "fit" | "actual" | "shrink"
    pub scaling: String,
    /// "auto" | "portrait" | "landscape"
    pub orientation: String,
    pub grayscale: bool,
    pub annotations: bool,
    pub title: String,
}

#[derive(Serialize, Clone)]
struct PrintProgress {
    done: usize,
    total: usize,
}

struct Dc(HDC);
impl Drop for Dc {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}

fn set_orientation(dm: &mut [u8], landscape: bool) {
    let d = unsafe { &mut *(dm.as_mut_ptr() as *mut DEVMODEW) };
    d.dmFields |= DM_ORIENTATION;
    // writing a Copy union field is safe (only reading one needs unsafe)
    d.Anonymous1.Anonymous1.dmOrientation = if landscape { DMORIENT_LANDSCAPE as i16 } else { DMORIENT_PORTRAIT as i16 };
}

#[tauri::command]
pub fn print_cancel() {
    cancel().store(true, Ordering::SeqCst);
}

#[tauri::command]
pub async fn print_doc(app: AppHandle, window: WebviewWindow, id: u32, options: PrintOptions) -> EResult<usize> {
    cancel().store(false, Ordering::SeqCst);
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    blocking(move || print_job(app, HWND(hwnd as *mut _), id, options)).await
}

fn print_job(app: AppHandle, hwnd: HWND, id: u32, o: PrintOptions) -> EResult<usize> {
    let h = manager().get(id)?;
    if o.pages.is_empty() {
        return Err("No pages to print.".into());
    }
    let mut dm = devmode_for(&o.printer, hwnd, false)?;
    {
        let d = unsafe { &mut *(dm.as_mut_ptr() as *mut DEVMODEW) };
        d.dmFields |= DM_COPIES | DM_COLOR;
        d.Anonymous1.Anonymous1.dmCopies = 1;
        d.dmColor = if o.grayscale { DMCOLOR_MONOCHROME } else { DMCOLOR_COLOR };
    }
    let sizes = h.call(|st| st.sizes.clone())?;
    let first_landscape = sizes.get(o.pages[0]).map(|s| s[0] > s[1]).unwrap_or(false);
    match o.orientation.as_str() {
        "landscape" => set_orientation(&mut dm, true),
        "portrait" => set_orientation(&mut dm, false),
        _ => set_orientation(&mut dm, first_landscape),
    }
    let hdc = unsafe { CreateDCW(PCWSTR::null(), &HSTRING::from(o.printer.as_str()), PCWSTR::null(), Some(dm.as_ptr() as *const DEVMODEW)) };
    if hdc.is_invalid() {
        return Err(format!("Could not start printing on {}.", o.printer));
    }
    let dc = Dc(hdc);
    let title = HSTRING::from(if o.title.is_empty() { "Paperlight" } else { o.title.as_str() });
    // Test hook: print straight to a file (used with "Microsoft Print to PDF").
    let out_file = std::env::var("PAPERLIGHT_TEST_PRINT_TO").ok().map(HSTRING::from);
    let di = DOCINFOW {
        cbSize: std::mem::size_of::<DOCINFOW>() as i32,
        lpszDocName: PCWSTR(title.as_ptr()),
        lpszOutput: out_file.as_ref().map(|s| PCWSTR(s.as_ptr())).unwrap_or(PCWSTR::null()),
        lpszDatatype: PCWSTR::null(),
        fwType: 0,
    };
    if unsafe { StartDocW(dc.0, &di) } <= 0 {
        return Err("The printer refused the job.".into());
    }

    let mut sequence: Vec<usize> = Vec::new();
    let copies = o.copies.clamp(1, 999) as usize;
    if o.collate {
        for _ in 0..copies {
            sequence.extend(o.pages.iter().copied());
        }
    } else {
        for &p in &o.pages {
            sequence.extend(std::iter::repeat(p).take(copies));
        }
    }
    let total = sequence.len();
    let mut done = 0;
    let mut current_landscape: Option<bool> = None;
    let mut dl_cache: Option<(usize, Arc<mupdf::DisplayList>)> = None;
    for &page in &sequence {
        if cancel().load(Ordering::SeqCst) {
            unsafe {
                AbortDoc(dc.0);
            }
            return Err("Printing was cancelled.".into());
        }
        let [pw, ph] = sizes.get(page).copied().unwrap_or([612.0, 792.0]);
        if o.orientation == "auto" {
            let land = pw > ph;
            if current_landscape != Some(land) {
                set_orientation(&mut dm, land);
                unsafe {
                    ResetDCW(dc.0, dm.as_ptr() as *const DEVMODEW);
                }
                current_landscape = Some(land);
            }
        }
        if unsafe { StartPage(dc.0) } <= 0 {
            return Err("The printer stopped responding.".into());
        }
        let dl = match &dl_cache {
            Some((p, dl)) if *p == page => dl.clone(),
            _ => {
                let with_annots = o.annotations;
                let dl = h.call(move |st| -> EResult<Arc<mupdf::DisplayList>> {
                    let p = st.doc.load_page(page as i32).map_err(crate::engine::err)?;
                    Ok(Arc::new(p.to_display_list(with_annots).map_err(crate::engine::err)?))
                })??;
                dl_cache = Some((page, dl.clone()));
                dl
            }
        };
        draw_page(dc.0, &dl, pw, ph, &o)?;
        if unsafe { EndPage(dc.0) } <= 0 {
            return Err("The printer stopped responding.".into());
        }
        done += 1;
        let _ = app.emit("print-progress", PrintProgress { done, total });
    }
    unsafe {
        EndDoc(dc.0);
    }
    Ok(done)
}

fn draw_page(hdc: HDC, dl: &mupdf::DisplayList, pw: f32, ph: f32, o: &PrintOptions) -> EResult<()> {
    let caps = |i| unsafe { GetDeviceCaps(Some(hdc), i) };
    let (dpi_x, dpi_y) = (caps(LOGPIXELSX).max(72) as f32, caps(LOGPIXELSY).max(72) as f32);
    let (area_w, area_h) = (caps(HORZRES) as f32, caps(VERTRES) as f32);
    let (phys_w, phys_h) = (caps(PHYSICALWIDTH) as f32, caps(PHYSICALHEIGHT) as f32);
    let (off_x, off_y) = (caps(PHYSICALOFFSETX) as f32, caps(PHYSICALOFFSETY) as f32);

    // Size of the page on paper, in device pixels.
    let actual = (pw / 72.0 * dpi_x, ph / 72.0 * dpi_y);
    let fit = (area_w / actual.0).min(area_h / actual.1);
    let factor = match o.scaling.as_str() {
        "actual" => 1.0,
        "shrink" => fit.min(1.0),
        _ => fit,
    };
    let (dw, dh) = (actual.0 * factor, actual.1 * factor);
    // centre on the physical sheet, then convert to printable-area coordinates
    let x = ((phys_w - dw) / 2.0 - off_x).max(0.0).min((area_w - dw).max(0.0));
    let y = ((phys_h - dh) / 2.0 - off_y).max(0.0).min((area_h - dh).max(0.0));

    // Raster at most 300 dpi (sharp on paper, small in memory); GDI scales to device resolution.
    let raster_dpi = dpi_x.min(300.0);
    let scale = raster_dpi / 72.0 * factor.min(1.0).max(0.05);
    let full_w = (pw * scale).ceil() as i32;
    let full_h = (ph * scale).ceil() as i32;
    let band = ((24 << 20) / (full_w.max(1) * 3)).clamp(64, full_h.max(64));
    let mut y0 = 0;
    while y0 < full_h {
        let y1 = (y0 + band).min(full_h);
        let tile = mupdf::IRect::new(0, y0, full_w, y1);
        let pix = render::render_tile(dl, scale, tile).map_err(crate::engine::err)?;
        let (w, hgt, mut rgb) = render::packed_rgb(&pix);
        if o.grayscale {
            for px in rgb.chunks_exact_mut(3) {
                let g = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32) as u8;
                px.copy_from_slice(&[g, g, g]);
            }
        }
        // DIB rows: BGR, 4-byte aligned; negative height = top-down
        let row = (w as usize * 3 + 3) & !3;
        let mut bits = vec![0u8; row * hgt as usize];
        for r in 0..hgt as usize {
            for c in 0..w as usize {
                let s = (r * w as usize + c) * 3;
                let d = r * row + c * 3;
                bits[d] = rgb[s + 2];
                bits[d + 1] = rgb[s + 1];
                bits[d + 2] = rgb[s];
            }
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(hgt as i32),
                biPlanes: 1,
                biBitCount: 24,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let dest_y = y + dh * (y0 as f32 / full_h as f32);
        let dest_h = dh * ((y1 - y0) as f32 / full_h as f32);
        unsafe {
            StretchDIBits(
                hdc,
                x.round() as i32,
                dest_y.round() as i32,
                dw.round() as i32,
                dest_h.round().max(1.0) as i32,
                0,
                0,
                w as i32,
                hgt as i32,
                Some(bits.as_ptr() as *const _),
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
        y0 = y1;
    }
    Ok(())
}

#[allow(dead_code)]
fn _unused(_: HANDLE) {}
