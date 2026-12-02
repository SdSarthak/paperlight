# Changelog

## 1.0.1

Fixes:

- **Fill & Sign:** form fields can now be filled directly in Fill & Sign. Before, the mode's
  Add text tool made fields unclickable, and forms could only be filled from View.
- **Tool labels no longer overlap** on wide windows. Labels appear only when the whole row fits;
  otherwise the strip shows icons, and the names stay in the tooltips.
- **Narrow windows:** the toolbar now adapts. Modes switch to icons, the page and zoom arrows hide
  (page and zoom stay editable), and Find and Print move into the More menu. A tool strip that
  still does not fit gets a thin scrollbar, and the mouse wheel scrolls it sideways.
- **Resizing** no longer triggers script errors in the page view and thumbnails.
- **Building from source:** `tools/dev-setup.ps1` and `tools/setup-vendor.ps1` now work in Windows
  PowerShell 5.1 and can safely be run again.

New automated checks: every mode at six window widths (800 to 1920 px), a watch for script errors
across the whole test run, and filling a form in Fill & Sign with its default tool.

## 1.0.0

First public release.

- **View:** tabs, continuous / single / two-page layouts, zoom modes, thumbnails, outline,
  attachments, search, links with back/forward, night and reading modes, read aloud, reopens
  where you left off, reloads when the file changes on disk.
- **Comment:** highlight, underline, strike-through, squiggly, notes, text boxes, pen and eraser,
  shapes, stamps, comments panel, undo/redo.
- **Fill & Sign:** form fields, form calculations (opt-in), text anywhere, ✓ ✗ • and date marks,
  signatures and initials (drawn, typed or image), flatten.
- **Edit:** edit existing text, add text and images, links, header & footer, page numbers,
  watermark, crop.
- **Organise:** reorder, rotate, delete, duplicate, insert, replace, extract, split, combine.
- **Convert:** to Word, Excel, PowerPoint, images, text, HTML; from Office files, images, text,
  Markdown, HTML, web pages, EPUB, XPS, CBZ.
- **Protect:** AES-256 passwords and permissions, true redaction, remove hidden information.
- **Also:** compress, OCR with Windows' built-in recognition, print with preview.
- Light and dark mode following Windows, Snap Layouts, per-user install without administrator
  rights, about 35 MB installed, first page in about half a second.
