# Paperlight

A light, fast PDF app for Windows 11. View, comment, fill & sign, edit, organise, convert,
protect, compress, OCR and print, without the size, background services or AI add-ons of the
big PDF suites.

- **Small:** about 7 MB to download, about 35 MB installed.
- **Fast:** the first page is on screen in about half a second, even for a 1,000-page or 200 MB file.
- **Quiet:** no account, no telemetry, no updater, no background service. Nothing keeps running
  after you close it. The only network use is the "Web page → PDF" feature, when you use it.
- **Safe with downloaded files:** document scripts are off unless you turn them on, links ask
  before opening, attachments are scanned by Windows Security when saved, and files from the
  internet keep their "downloaded" mark on everything you save from them.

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

## Build from source

See [docs/BUILDING.md](docs/BUILDING.md). Paperlight is Tauri 2 (Rust) + WebView2 + Svelte, with
[MuPDF](https://mupdf.com) as the PDF engine.

## Licence

Paperlight is free software under the [GNU Affero General Public License v3.0 or later](LICENSE).
It is built on MuPDF by Artifex Software, which is also AGPL. Third-party components and their
licences are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Paperlight is an independent project. It is not affiliated with Adobe, Microsoft or Artifex.
