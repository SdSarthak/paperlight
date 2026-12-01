# Building Paperlight

## Prerequisites (Windows 11 x64)

| Tool | Notes |
|---|---|
| Visual Studio 2022 or its Build Tools | "Desktop development with C++": MSVC **v143** and a Windows 11 SDK. MuPDF is built with the v143 toolset (newer toolsets fail: mupdf-rs #252). |
| Rust (stable, `x86_64-pc-windows-msvc`) | https://rustup.rs |
| Node.js 22 | for the UI build |
| LLVM / clang | `libclang` for the MuPDF bindings: `winget install LLVM.LLVM` |
| Git, PowerShell | |

If `libclang` is not in `C:\Program Files\LLVM\bin`, tell Cargo where it is in a **local**
`src-tauri\.cargo\config.toml` (git-ignored, merged with the repo's `.cargo\config.toml`):

```toml
[env]
LIBCLANG_PATH = "D:\\path\\to\\llvm\\bin"
```

## Build

```powershell
tools\dev-setup.ps1        # checks the tools above, fetches the MuPDF bindings and npm packages
npx tauri build            # installer: target\release\bundle\nsis\Paperlight_<version>_x64-setup.exe
```

`dev-setup.ps1` is safe to run again at any time. It is the one command to get a fresh clone, or a
cleaned-up checkout, building again. `tools\dev-setup.ps1 -Tests` also prepares the test tools.

## Making changes

| What | How |
|---|---|
| Try a change while you edit | `npx tauri dev` opens Paperlight from your checkout. UI changes (`src\`) appear instantly; Rust changes (`src-tauri\`) rebuild and restart it. The first run builds a debug MuPDF (about 10 minutes). |
| Check it | Run the test groups for the area you changed: `python -I tests\e2e\run_e2e.py comment`, for example. Run every group only for big changes. |
| Ship it | [RELEASING.md](RELEASING.md): bump the version, add to the changelog, push a `v…` tag. GitHub builds the release. |
| No toolchain at hand | Edit on any machine, or on github.com, and push to `master`. The **Build** workflow compiles it, and the run's page offers the installer as a download for 14 days. |

The first build compiles MuPDF and takes 10 to 15 minutes. Later builds take a few minutes. The
release profile uses thin LTO and one codegen unit, so linking alone takes a while.

`vendor\patches` holds Paperlight's changes to the vendored code:

- `paperlight-mupdf-rs.patch`: extra C shims and save options in the mupdf-rs bindings.
- `mupdf-1.27.2-js-getfield.patch`: a MuPDF 1.27.2 bug fix. `Doc.getField` was missing a NULL
  terminator, so form scripts could never find a field.

## Tests

Every feature in `tests\features.json` must have a passing check. `tests\report.py` fails if
one has none.

```powershell
python -m pip install pymupdf pypdf python-docx openpyxl python-pptx pillow selenium
cargo install tauri-driver
# Microsoft Edge WebDriver matching your WebView2 runtime, unpacked to %TEMP%\paperlight\driver
python -I tools\make-fixtures.py --huge          # test corpus (about 220 MB)
python -I tests\e2e\run_e2e.py [group ...]       # drives the real app; groups: view comment fill edit organize convert pptopen protect print ui firstframe security
python -I tests\system\run_system.py <setup.exe> # installs it and measures startup, RAM, size; add --with-uninstall to test uninstalling too
python -I tests\report.py                        # writes ACCEPTANCE.md
```

The test runners refuse to start while Paperlight is open, so they never close a window with
your work in it. The `convert` group needs Microsoft Office. The UI checks briefly move the
mouse pointer (Snap Layouts) and switch the Windows light/dark setting, then restore both.

## Layout

| Path | What |
|---|---|
| `src\` | UI (Svelte 5): `app\` shell, `viewer\` pages and layers, `panels\`, `modes\`, `dialogs\`, `lib\` state, IPC, commands |
| `src-tauri\src\engine\` | PDF engine on MuPDF: one thread per document, tiles, text, annotations, forms, pages, save, edit, convert, fonts |
| `src-tauri\src\` | `office.rs` (Word/Excel/PowerPoint over COM), `ocr.rs` (Windows OCR), `print.rs` (GDI), `webview.rs` (HTML/URL → PDF), `security.rs`, `snap.rs`, `protocol.rs` (page tiles) |
| `src-tauri\nsis\` | installer hooks: registers Paperlight as a PDF app for the current user |
| `packaging\` | winget, Scoop and Microsoft Store (MSIX) packaging |
| `tests\` | `features.json`, `e2e\`, `oracle\` (independent file checks), `system\` (installed app), `report.py` |
