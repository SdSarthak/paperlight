# Paperlight

A light, fast PDF app for Windows 11. View, comment, fill & sign, edit, organise, convert,
protect, compress, OCR and print, without the size, background services or AI add-ons of the
big PDF suites.

## Why Paperlight?

Paperlight started with two options that both fell short. The PDF view in the browser is just a
tab, with few real tools. The full PDF suite takes about a gigabyte, is slow on big files, runs
helpers in the background, and keeps adding AI features and upsells. The aim was one app with the
tools people actually use, one that opens every PDF quickly and then gets out of the way.

Measured on one Windows 11 PC, with the same files opened in Paperlight and in Adobe Acrobat:

| | Paperlight | Adobe Acrobat |
|---|---|---|
| Space on disk | **34 MB** (7 MB download) | 1,007 MB |
| Time to open a PDF | **about 0.5 s**; 0.9 s at worst over 40 cold starts, including a 1,000-page and a 200 MB file | 2.3 to 3.3 s to show its window |
| Memory with a 1,000-page file (working set) | **417–499 MB**; Task Manager shows 112–188 MB, because WebView2 shares memory between its processes | 515 MB |
| Left running after you close it | **nothing** | background helpers |
| Account, telemetry, AI features, upsells | **none** | yes |

What sets it apart:

- **Fast on big files too.** Paperlight starts reading your PDF and drawing the first page while
  its window is still opening, so a 200 MB file opens about as fast as a one-page one.
- **Quiet.** No account, telemetry, updater, background service or tray icon. Nothing keeps
  running after you close it. The only network use is the "Web page to PDF" feature, and only
  when you use it.
- **Safe with downloaded files.**
  - Windows marks files from the internet as downloaded. Paperlight keeps that mark on everything
    you make from such a file (saved copies, extracted pages, exported images), so Windows keeps
    treating them with care.
  - Files attached inside a PDF are checked by Windows Security when you save them, and you get a
    warning before saving a program or script.
  - Document scripts stay off until you allow them, and links ask before they open.
  - Macros cannot run while Word, Excel or PowerPoint files are converted.
  - Paperlight also turns on Windows protections so that a malicious file cannot get it to load
    outside code or fonts.
- **Uses what your PC already has.** Text recognition (OCR) uses the engine built into Windows,
  and Office conversions use your installed Microsoft Office. Nothing large is bundled, which is
  how it stays at 34 MB.
- **No administrator rights.** It installs for your Windows account only, never shows a
  permission prompt, and stops asking to be your PDF app once it is.
- **Every feature is checked automatically.** All 157 features have an automated test, and the
  results are published in [ACCEPTANCE.md](ACCEPTANCE.md). Saved files are re-read with different
  PDF and Office libraries, so a bug cannot pass by agreeing with itself.
- **Free and open source.** It does what you would expect to pay for: true redaction (the
  content is deleted, not just covered up), editing existing text, form calculations, signatures.

## Install

1. Download `Paperlight_<version>_x64-setup.exe` from the
   [latest release](https://github.com/SdSarthak/paperlight/releases/latest).
2. Run it. It installs for your user account only and never asks for administrator rights.
3. **"Windows protected your PC"?** The installer is not code-signed yet, so Windows SmartScreen
   does not know it. Click **More info → Run anyway**. Each release lists the installer's
   SHA-256 so you can check the download first:
   `Get-FileHash .\Paperlight_<version>_x64-setup.exe`.
4. To open every PDF in Paperlight, click **Set as default** on its Home screen. Windows asks you
   to confirm once. Paperlight stops asking once it is your PDF app.

Uninstall from **Settings → Apps**. Your settings are kept in `%APPDATA%\Paperlight` in case
you reinstall. Delete that folder to remove them too.

**Requirements:** Windows 11 (x64). Windows 10 with the WebView2 runtime may work but is not
tested. Converting to and from Word, Excel and PowerPoint uses Microsoft Office when it is
installed; everything else works without it.

## What it does

| | |
|---|---|
| **View** | Tabs, continuous / single / two-page layouts, zoom modes, thumbnails, outline, search, links with back/forward, night mode, reading mode, read aloud, reopens where you left off |
| **Comment** | Highlight, underline, strike-through, notes, text boxes, pen and eraser, shapes, stamps, comments panel, undo/redo |
| **Fill & Sign** | Form fields, text anywhere, ✓ ✗ • and date marks, drawn / typed / image signatures, flatten |
| **Edit** | Edit existing text, add text and images, links, header & footer, page numbers, watermark, crop |
| **Organise** | Reorder, rotate, delete, duplicate, insert, replace, extract, split, combine files |
| **Convert** | To Word, Excel, PowerPoint, images, text, HTML; from Office files, images, text, Markdown, HTML, web pages, EPUB, XPS |
| **Protect** | Passwords (AES-256) and permissions, true redaction (removes the content), remove hidden information |
| **Also** | Compress, OCR (Windows' built-in text recognition), print with preview |

Every feature has an automated check: see [ACCEPTANCE.md](ACCEPTANCE.md) for the latest results.

## Limitations

- **Windows only.** Converting to and from Word, Excel and PowerPoint needs Microsoft Office
  installed.
- **The installer is not code-signed yet,** so Windows SmartScreen warns the first time you run it
  (see [Install](#install)).
- **Not supported:** dynamic XFA forms (used by some government forms) and signing with digital
  certificates. Drawn, typed and image signatures work.

## Build from source

See [docs/BUILDING.md](docs/BUILDING.md). Paperlight is Tauri 2 (Rust) + WebView2 + Svelte, with
[MuPDF](https://mupdf.com) as the PDF engine.

## Licence

Paperlight is free software under the [GNU Affero General Public License v3.0 or later](LICENSE).
It is built on MuPDF by Artifex Software, which is also AGPL. Third-party components and their
licences are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Paperlight is an independent project. It is not affiliated with Adobe, Microsoft or Artifex.
