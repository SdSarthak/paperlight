//! Startup timing. Times are measured from process creation (GetProcessTimes), so they include
//! everything Windows does before main(). Written to %LOCALAPPDATA%\Paperlight\perf.log only
//! when PAPERLIGHT_PERF=1 (the acceptance tests set it); otherwise nothing touches the disk.

use std::io::Write;
use std::sync::OnceLock;

fn enabled() -> bool {
    static E: OnceLock<bool> = OnceLock::new();
    *E.get_or_init(|| std::env::var("PAPERLIGHT_PERF").map(|v| v == "1").unwrap_or(false) || cfg!(debug_assertions))
}

/// Milliseconds since this process was created.
pub fn since_start_ms() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    unsafe {
        let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        if GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u).is_err() {
            return 0.0;
        }
        let now = GetSystemTimeAsFileTime();
        let to = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
        (to(now).saturating_sub(to(c))) as f64 / 10_000.0
    }
}

/// Next to the WebView2 profile (%LOCALAPPDATA%\app.paperlight.desktop), never in the install folder.
pub fn log_path() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    base.join("app.paperlight.desktop").join("perf.log")
}

pub fn mark(label: &str) {
    if !enabled() {
        return;
    }
    let line = format!("{:>9.1} ms  {}\n", since_start_ms(), label);
    if cfg!(debug_assertions) {
        eprint!("[perf] {line}");
    }
    let p = log_path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // keep the log tiny
    if std::fs::metadata(&p).map(|m| m.len() > 256 * 1024).unwrap_or(false) {
        let _ = std::fs::remove_file(&p);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = f.write_all(line.as_bytes());
    }
}
