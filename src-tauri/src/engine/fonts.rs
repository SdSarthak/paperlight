//! Font lookup for fonts a PDF names but does not embed. Instead of enumerating every installed
//! font (font-kit through DirectWrite takes ~2 s on first use, which used to delay the first
//! page), names are mapped straight to files in C:\Windows\Fonts. Font files are read once and
//! kept in memory only while referenced by MuPDF's own store.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mupdf::{CjkFontOrdering, Font, FontHints, FontLoader};
use parking_lot::Mutex;

fn fonts_dir() -> PathBuf {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    PathBuf::from(windir).join("Fonts")
}

fn cache() -> &'static Mutex<HashMap<String, Option<Arc<Vec<u8>>>>> {
    static C: OnceLock<Mutex<HashMap<String, Option<Arc<Vec<u8>>>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn file_bytes(file: &str) -> Option<Arc<Vec<u8>>> {
    let mut c = cache().lock();
    if let Some(v) = c.get(file) {
        return v.clone();
    }
    let v = std::fs::read(fonts_dir().join(file)).ok().map(Arc::new);
    c.insert(file.to_string(), v.clone());
    v
}

fn load(name: &str, file: &str, index: i32) -> Option<Font> {
    let bytes = file_bytes(file)?;
    if index > 0 {
        Font::from_bytes_with_index(name, index, &bytes).ok()
    } else {
        Font::from_bytes(name, &bytes).ok()
    }
}

/// [regular, bold, italic, bold-italic] file names per family key.
const FAMILIES: &[(&str, [&str; 4])] = &[
    ("arialnarrow", ["ARIALN.TTF", "ARIALNB.TTF", "ARIALNI.TTF", "ARIALNBI.TTF"]),
    ("arialblack", ["ariblk.ttf", "ariblk.ttf", "ariblk.ttf", "ariblk.ttf"]),
    ("arial", ["arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf"]),
    ("timesnewroman", ["times.ttf", "timesbd.ttf", "timesi.ttf", "timesbi.ttf"]),
    ("couriernew", ["cour.ttf", "courbd.ttf", "couri.ttf", "courbi.ttf"]),
    ("calibri", ["calibri.ttf", "calibrib.ttf", "calibrii.ttf", "calibriz.ttf"]),
    ("cambriamath", ["cambria.ttc", "cambriab.ttf", "cambriai.ttf", "cambriaz.ttf"]),
    ("cambria", ["cambria.ttc", "cambriab.ttf", "cambriai.ttf", "cambriaz.ttf"]),
    ("candara", ["Candara.ttf", "Candarab.ttf", "Candarai.ttf", "Candaraz.ttf"]),
    ("consolas", ["consola.ttf", "consolab.ttf", "consolai.ttf", "consolaz.ttf"]),
    ("constantia", ["constan.ttf", "constanb.ttf", "constani.ttf", "constanz.ttf"]),
    ("corbel", ["corbel.ttf", "corbelb.ttf", "corbeli.ttf", "corbelz.ttf"]),
    ("georgia", ["georgia.ttf", "georgiab.ttf", "georgiai.ttf", "georgiaz.ttf"]),
    ("segoeui", ["segoeui.ttf", "segoeuib.ttf", "segoeuii.ttf", "segoeuiz.ttf"]),
    ("tahoma", ["tahoma.ttf", "tahomabd.ttf", "tahoma.ttf", "tahomabd.ttf"]),
    ("trebuchet", ["trebuc.ttf", "trebucbd.ttf", "trebucit.ttf", "trebucbi.ttf"]),
    ("verdana", ["verdana.ttf", "verdanab.ttf", "verdanai.ttf", "verdanaz.ttf"]),
    ("garamond", ["GARA.TTF", "GARABD.TTF", "GARAIT.TTF", "GARABD.TTF"]),
    ("bookantiqua", ["BKANT.TTF", "ANTQUAB.TTF", "ANTQUAI.TTF", "ANTQUABI.TTF"]),
    ("palatino", ["pala.ttf", "palab.ttf", "palai.ttf", "palabi.ttf"]),
    ("centurygothic", ["GOTHIC.TTF", "GOTHICB.TTF", "GOTHICI.TTF", "GOTHICBI.TTF"]),
    ("century", ["CENTURY.TTF", "CENTURY.TTF", "CENTURY.TTF", "CENTURY.TTF"]),
    ("comicsans", ["comic.ttf", "comicbd.ttf", "comici.ttf", "comicz.ttf"]),
    ("impact", ["impact.ttf", "impact.ttf", "impact.ttf", "impact.ttf"]),
    ("lucidaconsole", ["lucon.ttf", "lucon.ttf", "lucon.ttf", "lucon.ttf"]),
    ("lucidasans", ["l_10646.ttf", "l_10646.ttf", "l_10646.ttf", "l_10646.ttf"]),
    ("franklingothic", ["framd.ttf", "framd.ttf", "framdit.ttf", "framdit.ttf"]),
    ("gillsans", ["GIL_____.TTF", "GILB____.TTF", "GILI____.TTF", "GILBI___.TTF"]),
    ("wingdings", ["wingding.ttf", "wingding.ttf", "wingding.ttf", "wingding.ttf"]),
    ("webdings", ["webdings.ttf", "webdings.ttf", "webdings.ttf", "webdings.ttf"]),
    ("simsun", ["simsun.ttc", "simsun.ttc", "simsun.ttc", "simsun.ttc"]),
    ("simhei", ["simhei.ttf", "simhei.ttf", "simhei.ttf", "simhei.ttf"]),
    ("microsoftyahei", ["msyh.ttc", "msyhbd.ttc", "msyh.ttc", "msyhbd.ttc"]),
    ("microsoftjhenghei", ["msjh.ttc", "msjhbd.ttc", "msjh.ttc", "msjhbd.ttc"]),
    ("mingliu", ["mingliub.ttc", "mingliub.ttc", "mingliub.ttc", "mingliub.ttc"]),
    ("msgothic", ["msgothic.ttc", "msgothic.ttc", "msgothic.ttc", "msgothic.ttc"]),
    ("msmincho", ["msmincho.ttc", "msmincho.ttc", "msmincho.ttc", "msmincho.ttc"]),
    ("yugothic", ["YuGothR.ttc", "YuGothB.ttc", "YuGothR.ttc", "YuGothB.ttc"]),
    ("meiryo", ["meiryo.ttc", "meiryob.ttc", "meiryo.ttc", "meiryob.ttc"]),
    ("malgun", ["malgun.ttf", "malgunbd.ttf", "malgun.ttf", "malgunbd.ttf"]),
    ("batang", ["batang.ttc", "batang.ttc", "batang.ttc", "batang.ttc"]),
    ("gulim", ["gulim.ttc", "gulim.ttc", "gulim.ttc", "gulim.ttc"]),
    ("nirmala", ["Nirmala.ttc", "NirmalaB.ttc", "Nirmala.ttc", "NirmalaB.ttc"]),
    ("mangal", ["mangal.ttf", "mangalb.ttf", "mangal.ttf", "mangalb.ttf"]),
    ("leelawadee", ["LeelawUI.ttf", "LeelaUIb.ttf", "LeelawUI.ttf", "LeelaUIb.ttf"]),
    ("ebrima", ["ebrima.ttf", "ebrimabd.ttf", "ebrima.ttf", "ebrimabd.ttf"]),
    ("sylfaen", ["sylfaen.ttf", "sylfaen.ttf", "sylfaen.ttf", "sylfaen.ttf"]),
];

/// The 14 standard PDF fonts: MuPDF's built-in versions have the exact metrics, keep them.
fn is_base14(n: &str) -> bool {
    matches!(
        n,
        "helvetica" | "helveticabold" | "helveticaoblique" | "helveticaboldoblique" | "timesroman" | "timesbold" | "timesitalic"
            | "timesbolditalic" | "courier" | "courierbold" | "courieroblique" | "courierboldoblique" | "symbol" | "zapfdingbats"
    )
}

fn normalise(name: &str) -> String {
    let n = match name.find('+') {
        Some(6) => &name[7..],
        _ => name,
    };
    n.to_ascii_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

fn style_index(n: &str, hints: &FontHints) -> usize {
    let bold = hints.bold || n.contains("bold") || n.contains("black") || n.contains("heavy") || n.contains("semibold");
    let italic = hints.italic || n.contains("italic") || n.contains("oblique");
    match (bold, italic) {
        (false, false) => 0,
        (true, false) => 1,
        (false, true) => 2,
        (true, true) => 3,
    }
}

pub struct WinFontLoader;

impl FontLoader for WinFontLoader {
    fn load_font(&self, name: &str, hints: FontHints) -> Option<Font> {
        let n = normalise(name);
        if is_base14(&n) {
            return None;
        }
        let n = n.trim_end_matches("mt").trim_end_matches("ps").to_string();
        let n = n.replace("ps", "").replace("mt", "");
        for (key, files) in FAMILIES {
            if n.contains(key) {
                let f = files[style_index(&n, &hints)];
                return load(name, f, 0).or_else(|| load(name, files[0], 0));
            }
        }
        None
    }

    fn load_cjk_font(&self, name: &str, ordering: CjkFontOrdering, serif: bool) -> Option<Font> {
        let candidates: &[(&str, i32)] = match (ordering, serif) {
            (CjkFontOrdering::AdobeGb, true) => &[("simsun.ttc", 0), ("msyh.ttc", 0)],
            (CjkFontOrdering::AdobeGb, false) => &[("msyh.ttc", 0), ("simhei.ttf", 0), ("simsun.ttc", 0)],
            (CjkFontOrdering::AdobeCns, true) => &[("mingliub.ttc", 0), ("msjh.ttc", 0)],
            (CjkFontOrdering::AdobeCns, false) => &[("msjh.ttc", 0), ("mingliub.ttc", 0)],
            (CjkFontOrdering::AdobeJapan, true) => &[("msmincho.ttc", 0), ("yumin.ttf", 0), ("YuGothR.ttc", 0)],
            (CjkFontOrdering::AdobeJapan, false) => &[("YuGothR.ttc", 0), ("msgothic.ttc", 0), ("meiryo.ttc", 0)],
            (CjkFontOrdering::AdobeKorea, true) => &[("batang.ttc", 0), ("malgun.ttf", 0)],
            (CjkFontOrdering::AdobeKorea, false) => &[("malgun.ttf", 0), ("gulim.ttc", 0)],
        };
        candidates.iter().find_map(|(f, i)| load(name, f, *i))
    }

    fn load_fallback_font(&self, script: u32, _language: u32, hints: FontHints) -> Option<Font> {
        let files: &[&str] = match script {
            1 | 2 | 3 | 0 => &[if hints.serif { "times.ttf" } else { "arial.ttf" }, "seguisym.ttf"],
            4 => &["sylfaen.ttf"],
            5 | 6 => &["arial.ttf", "segoeui.ttf"],
            9..=17 => &["Nirmala.ttc", "mangal.ttf"],
            18 => &["Nirmala.ttc", "iskpota.ttf"],
            19 | 20 => &["LeelawUI.ttf", "tahoma.ttf"],
            21 => &["himalaya.ttf"],
            22 => &["mmrtext.ttf"],
            23 => &["sylfaen.ttf"],
            24 => &["malgun.ttf", "gulim.ttc"],
            25 => &["ebrima.ttf", "nyala.ttf"],
            30 => &["LeelawUI.ttf", "KhmerUI.ttf"],
            32 | 33 => &["YuGothR.ttc", "msgothic.ttc"],
            35 => &["msyh.ttc", "simsun.ttc", "YuGothR.ttc"],
            _ => &["seguisym.ttf", "seguiemj.ttf", "arial.ttf"],
        };
        files.iter().find_map(|f| load("fallback", f, 0))
    }
}

pub fn install() {
    mupdf::set_font_loader(WinFontLoader);
}
