# Paperlight acceptance report

**157 of 157 features pass** · 0 fail · 0 without a check

## Measurements

| Startup (first page on screen, from process start) | median | worst | runs |
|---|---|---|---|
| 1-page | 607 ms | 907 ms | 10 |
| 1000-page | 528 ms | 643 ms | 10 |
| 200MB-images | 529 ms | 622 ms | 10 |
| no file (Home) | 475 ms | 609 ms | 10 |
| first launch right after install | 749 ms | | 1 |

**RAM** (paperlight.exe + its 7 WebView2 processes, 1,000-page file):

| | open | after scrolling 400 pages | minimised |
|---|---|---|---|
| private memory (Task Manager's Memory column) | 112 MB | 188 MB | 120 MB |
| working set (includes pages shared between the processes) | 417 MB | 499 MB | 363 MB |

**Acrobat on the same files:** 1-page: window after 3317 ms, 213 MB working set; 1000-page: window after 2287 ms, 515 MB working set
**Disk:** install 22.8 MB + settings & WebView2 profile 11.1 MB = **33.9 MB** (Acrobat: 1,007 MB).

## View

| Feature | Result | Evidence |
|---|---|---|
| Open a PDF (file → tab, first page rendered) (`view.open`) | PASS | 5 pages, 4 tiles painted |
| Several documents in tabs, switch and close (`view.tabs`) | PASS | 2 tabs, switched to text.pdf, closed one -> 1 |
| Recent files list on Home (`view.recent`) | PASS | 2 recent files incl. text.pdf, form.pdf |
| Reopens at the last page and zoom (`view.restore_position`) | PASS | reopened at page 4, 150% |
| Continuous layout (`view.layout.continuous`) | PASS | page tops (24, 351), (723, 351) |
| Single page layout (`view.layout.single`) | PASS | 1 page shown; next -> [1] |
| Two-page layout (`view.layout.two`) | PASS | pages 1+2 side by side (24, 103) (24, 600) |
| Two pages with cover (`view.layout.cover`) | PASS | cover alone, then 2+3 (24, 600) (723, 103) (723, 600) |
| Fit width (`view.zoom.fit_width`) | PASS | page 1140px in a 1188px viewer |
| Fit page (`view.zoom.fit_page`) | PASS | page 687px in a 735px viewer |
| Actual size (100%) (`view.zoom.actual`) | PASS | page 793px = 595pt at 96dpi |
| Zoom in / out and typed percentage (`view.zoom.steps`) | PASS | zoom in -> 110%; typed 150 -> 1190px |
| Marquee zoom tool (`view.zoom.marquee`) | PASS | scale 0.82 -> 4.75 |
| Rotate view (`view.rotate_view`) | PASS | [793, 1123] -> [1123, 793] |
| Page number box, next / previous, Home / End (`view.page_nav`) | PASS | typed 3, next, End, Home all landed on the right page |
| Thumbnails sidebar, click to jump (`view.thumbnails`) | PASS | 5 thumbnails; clicking #4 went to page 4 |
| Bookmarks sidebar, click to jump (`view.outline`) | PASS | 5 top-level bookmarks; 'Chapter 3' -> page 3 |
| Attachments sidebar lists embedded files (`view.attachments`) | PASS | 2 attachments listed |
| Find with result list and highlights (`view.search`) | PASS | 15 hits (PyMuPDF finds 15); 6 highlighted on screen |
| Find: match case (`view.search.case`) | PASS | match case: 0 vs case-insensitive matches |
| Find: whole words (`view.search.whole_word`) | PASS | 'Corp' whole word 0, partial 15 |
| Select text; copied text matches the document (`view.select_copy`) | PASS | selected 'Paperlight renders every page with MuPDF. The quick brown fo…' all words in the PDF text |
| Internal links jump to the right page (`view.links.internal`) | PASS | link on page 1 -> page 3 |
| Back / forward after following a link (`view.links.back_forward`) | PASS | back -> page 1, forward -> page 3 |
| Document properties dialog (`view.properties`) | PASS | title, author, page count shown |
| Password-protected files open only with the password (`view.password_open`) | PASS | wrong password refused; 'secret' opened it |
| Reading mode hides the chrome (`view.reading_mode`) | PASS | chrome hidden in reading mode and back after |
| Night mode inverts pages (`view.night_mode`) | PASS | page filter: invert(0.92) hue-rotate(180deg) |
| Read aloud speaks sentence by sentence (`view.read_aloud`) | PASS | speech started and advanced to sentence 1+: 'The quick brown fox jumps over the lazy dog.' |
| Reloads when the file changes on disk (`view.auto_reload`) | PASS | file changed on disk (page added) -> tab reloaded with 6 pages |
| 1,000-page file opens and scrolls (`view.big_file`) | PASS | 1,000 pages; jumped to page 900 and painted in 0.3s |
| Opens images / CBZ as documents (`view.other_formats`) | PASS | PNG -> 1 page, CBZ -> 3 pages |
| CJK text renders and is searchable (`view.cjk`) | PASS | '你好' found 1x |

## Comment

| Feature | Result | Evidence |
|---|---|---|
| Highlight selected text (`comment.highlight`) | PASS | Highlight created from a text selection |
| Underline selected text (`comment.underline`) | PASS | Underline created from a text selection |
| Strikethrough selected text (`comment.strikeout`) | PASS | StrikeOut created from a text selection |
| Squiggly underline (`comment.squiggly`) | PASS | Squiggly created from a text selection |
| Sticky note with text (`comment.note`) | PASS | sticky note placed and its text saved |
| Text box (`comment.freetext`) | PASS | text box with typed text |
| Pen drawing (`comment.pen`) | PASS | Ink drawn by mouse |
| Eraser removes a drawing (`comment.eraser`) | PASS | click beside a stroke (inside its box) kept it: True; click on the line erased it; one drag erased two strokes; eraser also in Fill & Sign: True |
| Rectangle (`comment.rect`) | PASS | Square drawn by mouse |
| Ellipse (`comment.ellipse`) | PASS | Circle drawn by mouse |
| Line (`comment.line`) | PASS | Line drawn by mouse |
| Arrow (`comment.arrow`) | PASS | Line drawn by mouse |
| Polygon (`comment.polygon`) | PASS | 3-point polygon by clicks + double-click |
| Standard stamp (`comment.stamp`) | PASS | Approved stamp placed |
| Image stamp (`comment.image_stamp`) | PASS | image stamp placed (movable annotation) |
| Comments sidebar lists and jumps (`comment.sidebar`) | PASS | 12 comments listed |
| Change colour / opacity / width / text (`comment.properties`) | PASS | colour, opacity, width, text changed |
| Move a comment (`comment.move`) | PASS | [78.76, 658.52] -> [98.76, 688.52] |
| Resize a comment (`comment.resize`) | PASS | width now 200pt |
| Delete a comment (`comment.delete`) | PASS | ellipse deleted from the properties panel |
| Undo / redo across mixed edits restores the pages (`comment.undo_redo`) | PASS | 10 mixed edits undone: pages identical (max diff 0.00); redone: 6 comments, footer back |
| Ctrl+S appends an incremental update (`comment.save_incremental`) | PASS | saved file = original 8252 bytes + appended update (980 bytes) |

## Fill & Sign

| Feature | Result | Evidence |
|---|---|---|
| Fill a text field (`fill.text`) | PASS | typed into 'full_name' |
| Fill a multi-line field (`fill.multiline`) | PASS | two lines in 'notes' |
| Tick a checkbox (`fill.checkbox`) | PASS | 'agree' ticked |
| Choose a radio button (`fill.radio`) | PASS | radio group value: Yes |
| Choose from a dropdown (`fill.combo`) | PASS | dropdown -> Japan |
| Multi-select list box (`fill.list_multi`) | PASS | selected ['Rust', 'PDF'] |
| Add text anywhere (non-interactive forms) (`fill.add_text`) | PASS | text placed on the page |
| Check, cross and dot marks (`fill.marks`) | PASS | marks: ['Ink', 'Ink', 'Circle'] |
| Date mark (`fill.date`) | PASS | date text '1/12/2026' |
| Drawn signature placed and saved for reuse (`fill.signature_draw`) | PASS | drawn signature placed as ink; 1 saved for reuse |
| Typed signature placed (`fill.signature_type`) | PASS | typed initials placed as an image |
| Flatten fields and comments (`fill.flatten`) | PASS | 0 fields, 0 comments; values now page text |
| Clear form (`fill.reset`) | PASS | after Clear form: '' |

## Edit

| Feature | Result | Evidence |
|---|---|---|
| Edit existing text in place (`edit.text`) | PASS | new text in, old text gone, drawing below unchanged (diff 0.00) |
| Add text to the page content (`edit.add_text`) | PASS | text is part of the page (no annotation) |
| Add an image (`edit.add_image`) | PASS | image added to the page |
| Delete an image (`edit.delete_image`) | PASS | image gone, text kept |
| Replace an image (`edit.replace_image`) | PASS | page 2 shows the new image |
| Add a link (`edit.link_add`) | PASS | link to https://paperlight.example/ saved |
| Remove a link (`edit.link_remove`) | PASS | link removed |
| Header on every page (`edit.header`) | PASS | on all 5 pages |
| Footer on every page (`edit.footer`) | PASS | on all 5 pages |
| Page numbers (`edit.page_numbers`) | PASS | 'Page n of 5' on each page |
| Watermark (`edit.watermark`) | PASS | watermark on all 5 pages |
| Crop pages (`edit.crop`) | PASS | page 1 now 350.0x450.0 pt |

## Organize

| Feature | Result | Evidence |
|---|---|---|
| Rotate pages (`organize.rotate`) | PASS | rotations [0, 0, 0, 0, 0, 90] |
| Delete pages (`organize.delete`) | PASS | page 5 deleted |
| Reorder pages (`organize.reorder`) | PASS | order [4, 0, 4, 3, 2, 1] |
| Duplicate pages (`organize.duplicate`) | PASS | page 4 duplicated: [4, 0, 4, 3, 2, 1] |
| Insert a blank page (`organize.insert_blank`) | PASS | blank page at position 2 |
| Insert pages from another file (`organize.insert_file`) | PASS | table.pdf appended |
| Replace a page (`organize.replace`) | PASS | page 1 replaced by cjk.pdf page 1 |
| Extract pages to a new PDF (`organize.extract`) | PASS | [2, 3] |
| Split every N pages (`organize.split_every`) | PASS | ['every2 (1).pdf', 'every2 (2).pdf', 'every2 (3).pdf'] |
| Split by ranges (`organize.split_ranges`) | PASS | 1-2; 3-5 |
| Split at bookmarks (`organize.split_bookmarks`) | PASS | 5 files at 5 bookmarks |
| Combine PDF + Word + image into one PDF (`organize.combine`) | PASS | 7 pages: PDF 5 + Word 1 + JPG 1 |

## Convert

| Feature | Result | Evidence |
|---|---|---|
| Export to Word (`convert.to_docx`) | PASS | via word; docx contains the text |
| Export to Excel (`convert.to_xlsx`) | PASS | 13 cells incl. Apples, 2.50 |
| Export to PowerPoint (`convert.to_pptx`) | PASS | 5 slides, 5 pictures |
| Export pages as PNG (`convert.to_png`) | PASS | 2 files, PNG (1240, 1755) |
| Export pages as JPEG (`convert.to_jpg`) | PASS | 2 files, JPEG (1240, 1755) |
| Export pages as TIFF (`convert.to_tiff`) | PASS | 2 files, TIFF (1240, 1755) |
| Export as text (`convert.to_txt`) | PASS | text file contains page 3 marker |
| Export as HTML (`convert.to_html`) | PASS | HTML with the document text |
| Extract embedded images (`convert.extract_images`) | PASS | 1 image file(s) |
| Create PDF from Word (`convert.from_docx`) | PASS | 1 page(s) with WORDMARKER |
| Create PDF from Excel (`convert.from_xlsx`) | PASS | 1 page(s) with EXCELMARKER |
| Create PDF from PowerPoint (`convert.from_pptx`) | PASS | 2 page(s) with PPTMARKER |
| Create PDF from JPG / PNG (`convert.from_images`) | PASS | 2 page(s) |
| Create PDF from WebP and multi-page TIFF (`convert.from_webp_tiff`) | PASS | 3 page(s) |
| Create PDF from TXT / Markdown / HTML (`convert.from_text`) | PASS | TXT, Markdown, HTML converted; page script did not run |
| Create PDF from a web page (local fixture server) (`convert.from_url`) | PASS | web page saved as PDF; treated as downloaded |
| Create PDF from CBZ (`convert.from_cbz`) | PASS | 3 page(s) |
| Compress: smaller, same pages and text, visually close (`convert.compress`) | PASS | 13.0 MB -> 0.25 MB, SSIM 0.999 |
| OCR makes a scanned page searchable (`convert.ocr`) | PASS | 22/22 words searchable after OCR (22 recognised) |
| No Office process left after conversions; open PowerPoint untouched (`convert.office_cleanup`) | PASS | Office processes before ['WINWORD.EXE'], after [] |

## Protect

| Feature | Result | Evidence |
|---|---|---|
| Password protect (AES-256) (`protect.password`) | PASS | needs password; Standard V5 R6 256-bit AES |
| Permissions are written (`protect.permissions`) | PASS | print allowed, copy blocked (bits -1564) |
| Remove password (`protect.remove_password`) | PASS | opens without a password |
| Redact an area (`protect.redact_area`) | PASS | nothing left inside the redacted area ('') |
| Redact selected text (`protect.redact_text`) | PASS | 'Acme' gone everywhere |
| Find & redact: words gone from text and content streams (`protect.search_redact`) | PASS | 'BLUEHERON' gone from text and raw content streams |
| Remove hidden information (`protect.sanitize`) | PASS | metadata {'format': 'PDF 1.7'}; attachments [] |

## Print

| Feature | Result | Evidence |
|---|---|---|
| Print to a printer (Microsoft Print to PDF): pages and range (`print.pages`) | PASS | printed 2 pages (1 and 3); page 3 matches the original (diff 3.7) |
| Print dialog with preview and options (`print.dialog`) | PASS | 2 printers; preview of 5 pages |

## Interface & theme

| Feature | Result | Evidence |
|---|---|---|
| Windows 11 Snap Layouts on the maximize button (`ui.snap_layouts`) | PASS | topmost window over the maximize button: PaperlightSnapOverlay, answers WM_NCHITTEST = 9 (HTMAXBUTTON=9); close button = 1 (1 = page); real cursor over the button reached Paperlight as its maximize button: True |
| Knows when it is already the default PDF app and stops asking (`ui.default_app_detect`) | PASS | Windows opens .pdf with Paperlight.Pdf; Paperlight says default=True; 'Set as default' card on Home: False |
| Command palette runs commands (`ui.command_palette`) | PASS | Ctrl+K, typed 'fit page', Enter -> zoom changed |
| Keyboard shortcuts (`ui.shortcuts`) | PASS | Ctrl+2 fit-width, Ctrl+1 100%, F4 sidebar True |
| Mode bar switches tool strips (`ui.modes`) | PASS | {'comment': True, 'fill': True, 'edit': True, 'convert': True, 'protect': True, 'organize': True} |
| Theme follows the Windows setting (`ui.theme.follow_system`) | PASS | Windows dark=True, app theme=dark |
| Theme switches live when Windows changes (`ui.theme.live_switch`) | PASS | Windows switched to light; app followed without restart |
| Settings Light / Dark override (`ui.theme.override`) | PASS | light->light, dark->dark, system->dark |
| Dark cold start: first frame already dark (`ui.theme.first_frame`) | PASS | 3 cold starts, 309 frames captured in the first 2 s after each window appeared; brightest frame at 664 ms: mean 32/255, 0.0% near-white pixels (a white flash would be ~100%) |
| Screenshots of every mode, dialog and panel in light and dark (`ui.screens`) | PASS | 42 screenshots in %TEMP%\paperlight\e2e\screens (reviewed by hand) |
| Text contrast WCAG AA in both themes (`ui.contrast`) | PASS | lowest text contrast: light 5.93, dark 7.95 (AA needs 4.5) |

## Security

| Feature | Result | Evidence |
|---|---|---|
| Document scripts do not run by default (`security.js_off`) | PASS | after open: full_name='', calc_total='' (scripts would write SCRIPT_RAN / CALC_RAN); warning bar shown |
| Scripts run only after enabling (`security.js_opt_in`) | PASS | after 'Enable form calculations': calc_total='CALC_RAN', full_name='SCRIPT_RAN' |
| Launch actions are never executed (`security.launch_blocked`) | PASS | links offered: []; no program started |
| External links ask before opening (`security.link_confirm`) | PASS | external link shows https://example.com/ and waits for confirmation (nothing opened) |
| Downloaded files are recognised (`security.motw_detect`) | PASS | from_internet=True, origin=files.example.org |
| Files derived from downloads keep the mark (`security.motw_propagate`) | PASS | Mark-of-the-Web on derived files: {'dl-saveas.pdf': True, 'dl-extract.pdf': True, 'dl-01.png': True} |
| Attachments are saved through Windows attachment services (`security.attachment_scan`) | PASS | saved via attachment services; zone: '[ZoneTransfer]\nZoneId=3\nHostUrl=about:in' |
| Executable attachments get a warning (`security.attachment_warn`) | PASS | tool.exe flagged; warning shown before saving: 'This attachment can run code "tool.exe" is a program or script. Only save it if you trust ' |
| Process mitigations active (`security.mitigations`) | PASS | {'cfa_enabled': False, 'font_disable_flags': 1, 'image_load_flags': 7, 'safe_dll_search': True} |
| Malformed / hostile files do not crash the app (`security.malformed`) | PASS | app alive after hostile files: {'bad-truncated.pdf': 'ok', 'bad-garbage.pdf': 'error', 'bad-empty.pdf': 'error', 'bad-xref.pdf': 'ok', 'bad-huge-page.pdf': 'ok'} |
| Office conversions run with macros force-disabled (`security.office_macros`) | PASS | Word AutomationSecurity read back = 3 (3 = force disable) |
| Document text is never rendered as HTML (`security.no_html_injection`) | PASS | {@html} only in ['src\\app\\Icon.svelte:8'] (bundled icons, never document content) |
| Main window cannot navigate away (`security.navigation_locked`) | PASS | still at tauri.localhost |

## System (installed app)

| Feature | Result | Evidence |
|---|---|---|
| Per-user install, no elevation (`system.install_no_uac`) | PASS | installer manifest asInvoker=True; ran from a non-elevated process (admin=False) in 4.2s; exit 0; installed to %LOCALAPPDATA%\Paperlight |
| File association + Default Apps registration (`system.registry`) | PASS | ProgId command="%LOCALAPPDATA%\Paperlight\paperlight.exe" "%1"; OpenWithProgids=True; RegisteredApplications=Software\Paperlight\Capabilities; Capabilities .pdf=Paperlight.Pdf; HKLM untouched=True; UserChoice still Acrobat.Document.DC (Windows lets only the user change it) |
| Default apps settings link targets Paperlight (`system.default_app_link`) | PASS | Settings opened on Paperlight's default-apps page (UI Automation sees 'Paperlight'); the one 'Set default' click is left to the user |
| Launching with a file opens it (`system.open_with_arg`) | PASS | double-click equivalent: first page painted at 592.2 ms; tab 'text.pdf' present |
| Second launch adds a tab to the same window (`system.single_instance`) | PASS | second launch exited after 0.13s; 1 paperlight.exe; tabs: ['text.pdf Close (Ctrl+W)', 'form.pdf Close (Ctrl+W)'] |
| First page on screen within 3 s on every launch (`system.startup_time`) | PASS | every launch <= 3 s (worst 907 ms): {'1-page': {'median_ms': 607, 'max_ms': 907, 'runs': 10, 'all_ms': [907, 762, 548, 547, 544, 691, 704, 582, 526, 632]}, '1000-page': {'median_ms': 528, 'max_ms': 643, 'runs': 10, 'all_ms': [643, 548, 571, 545, 504, 544, 513, 504, 504, 507]}, '200MB-images': {'median_ms': 529, 'max_ms': 622, 'runs': 10, 'all_ms': [506, 556, 528, 529, 516, 516, 511, 545, 530, 622]}, 'no file (Home)': {'median_ms': 475, 'max_ms': 609, 'runs': 10, 'all_ms': [609, 580, 471, 483, 472, 460, 440, 513, 478, 473]}} |
| No process left after closing (`system.nothing_after_close`) | PASS | closing the window ended paperlight.exe and all its WebView2 processes |
| On exit removes only its own temporary files (`system.temp_cleanup`) | PASS | on exit: own scratch folder run-7608 removed (True); run-3 of a Paperlight that no longer runs removed (True); someone else's file in %TEMP%/Paperlight kept (True) |
| No services, tasks or Run keys added (`system.no_background`) | PASS | new services [], scheduled tasks [], Run keys [] (none expected) |
| Installed size + data ≤ 100 MB (`system.size`) | PASS | install 22.8 MB + settings & WebView2 profile 11.1 MB = 33.9 MB (limit 100 MB; Acrobat is 1,007 MB) |
| Memory use while reading and when minimised (`system.ram`) | PASS | paperlight.exe + 7 WebView2 processes: private (Task Manager) 112 MB open, 188 MB after scrolling 400 pages, 120 MB minimised; working set 417 / 499 / 363 MB |
| Uninstall removes everything and restores the previous handler (`system.uninstall`) | PASS | left behind: nothing; .pdf still opens with Acrobat.Document.DC (as before install: Acrobat.Document.DC) |

## Supporting checks

- `comment.oracle_types`: PASS — PyMuPDF sees ['FreeText', 'Highlight', 'Line', 'Polygon', 'Square', 'Squiggly', 'Stamp', 'StrikeOut', 'Text', 'Underline']; pypdf sees ['/FreeText', '/Highlight', '/Line', '/Link', '/Polygon', '/Popup', '/Square', '/Squiggly', '/Stamp', '/StrikeOut', '/Text', '/Underline']
- `fill.oracle`: PASS — PyMuPDF {'full_name': 'Ada Lovelace', 'country': 'Japan', 'agree': 'Yes'}; pypdf full_name=Ada Lovelace
- `convert.office_cleanup.user_ppt`: PASS — user's PowerPoint (pid [12832]) still running after the export; export has 5 slides
