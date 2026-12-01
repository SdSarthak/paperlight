//! Settings, recent files and per-file view state in %APPDATA%\Paperlight (a few KB).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

pub fn roaming_dir() -> PathBuf {
    // tests point this somewhere disposable so they never touch real settings or signatures
    if let Ok(d) = std::env::var("PAPERLIGHT_DATA_DIR") {
        if !d.is_empty() {
            return PathBuf::from(d);
        }
    }
    let base = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    base.join("Paperlight")
}

pub fn local_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    base.join("Paperlight")
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct WindowState {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub maximized: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct ViewState {
    pub page: usize,
    /// "fit-width" | "fit-page" | "custom"
    pub zoom_mode: String,
    /// CSS pixels per point when zoom_mode == "custom"
    pub scale: f64,
    /// scroll offset inside the page, 0..1
    pub offset: f64,
    pub layout: String,
    pub rotation: i32,
    pub last_opened: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    /// "system" | "light" | "dark"
    pub theme: String,
    pub author: String,
    pub window: Option<WindowState>,
    pub sidebar_open: bool,
    pub sidebar_width: u32,
    pub sidebar_tab: String,
    /// default zoom for new files: "fit-width" | "fit-page" | "actual"
    pub default_zoom: String,
    /// default page layout: "continuous" | "single" | "two" | "cover"
    pub default_layout: String,
    pub night_mode: bool,
    pub smooth_scroll: bool,
    pub restore_position: bool,
    pub native_titlebar: bool,
    /// last viewer geometry (used to pre-render the first page before the UI is up)
    pub viewer_w: f64,
    pub viewer_h: f64,
    pub dpr: f64,
    pub recent: Vec<String>,
    pub views: HashMap<String, ViewState>,
    pub default_app_prompted: bool,
    pub tool_colors: HashMap<String, String>,
    pub tile_format: String,
    pub ocr_language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            author: std::env::var("USERNAME").unwrap_or_else(|_| "User".into()),
            window: None,
            sidebar_open: false,
            sidebar_width: 240,
            sidebar_tab: "thumbs".into(),
            default_zoom: "fit-width".into(),
            default_layout: "continuous".into(),
            night_mode: false,
            smooth_scroll: true,
            restore_position: true,
            native_titlebar: false,
            viewer_w: 0.0,
            viewer_h: 0.0,
            dpr: 1.0,
            recent: Vec::new(),
            views: HashMap::new(),
            default_app_prompted: false,
            tool_colors: HashMap::new(),
            tile_format: "bmp".into(),
            ocr_language: String::new(),
        }
    }
}

fn store() -> &'static Mutex<Settings> {
    static S: OnceLock<Mutex<Settings>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(load_from_disk()))
}

fn path() -> PathBuf {
    roaming_dir().join("settings.json")
}

fn load_from_disk() -> Settings {
    std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn get() -> Settings {
    store().lock().clone()
}

pub fn update(f: impl FnOnce(&mut Settings)) -> Settings {
    let mut s = store().lock();
    f(&mut s);
    // bounded history
    s.recent.truncate(30);
    if s.views.len() > 300 {
        let mut v: Vec<(String, u64)> = s.views.iter().map(|(k, v)| (k.clone(), v.last_opened)).collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.1));
        let keep: std::collections::HashSet<String> = v.into_iter().take(250).map(|e| e.0).collect();
        s.views.retain(|k, _| keep.contains(k));
    }
    let snapshot = s.clone();
    drop(s);
    save(&snapshot);
    snapshot
}

fn save(s: &Settings) {
    let dir = roaming_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(s) {
        let tmp = dir.join("settings.json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, path());
        }
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn add_recent(path: &str) {
    let p = path.to_string();
    update(|s| {
        s.recent.retain(|r| !r.eq_ignore_ascii_case(&p));
        s.recent.insert(0, p.clone());
        let v = s.views.entry(p.to_lowercase()).or_default();
        v.last_opened = now_secs();
    });
}

pub fn view_of(path: &str) -> Option<ViewState> {
    store().lock().views.get(&path.to_lowercase()).cloned()
}

// ---------- signatures (kept separately; can hold images) ----------

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SavedSignature {
    pub id: String,
    /// "signature" | "initials"
    pub kind: String,
    /// "ink" (strokes in a 0..1 box) or "image" (PNG data URL)
    pub mode: String,
    #[serde(default)]
    pub strokes: Vec<Vec<[f32; 2]>>,
    #[serde(default)]
    pub aspect: f32,
    #[serde(default)]
    pub png: String,
    #[serde(default)]
    pub color: String,
}

fn sig_path() -> PathBuf {
    roaming_dir().join("signatures.json")
}

pub fn signatures() -> Vec<SavedSignature> {
    std::fs::read_to_string(sig_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_signatures(list: &[SavedSignature]) -> Result<(), String> {
    let dir = roaming_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string(list).map_err(|e| e.to_string())?;
    std::fs::write(sig_path(), json).map_err(|e| e.to_string())
}
