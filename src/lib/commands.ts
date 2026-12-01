// Command registry: one entry per feature. The command palette (Ctrl+K) lists these, keyboard
// shortcuts dispatch through them, and the acceptance tests map feature ids onto them.
import { api } from "./ipc";
import { activeTab, app, tabs, ui } from "./state.svelte";
import * as A from "./actions.svelte";
import { readAloudState } from "./readaloud.svelte";

export interface Command {
  id: string;
  title: string;
  group: string;
  keys?: string[];
  icon?: string;
  needsDoc?: boolean;
  enabled?: () => boolean;
  run: () => unknown;
}

const doc = () => activeTab();
const hasDoc = () => !!activeTab();
const withDoc = (f: (t: NonNullable<ReturnType<typeof activeTab>>) => unknown) => () => {
  const t = doc();
  if (t) f(t);
};

let cache: Command[] | null = null;

export function commands(): Command[] {
  if (cache) return cache;
  cache = [
    // File
    { id: "file.open", title: "Open…", group: "File", keys: ["Ctrl+O"], icon: "folder_open", run: A.openPicker },
    { id: "file.save", title: "Save", group: "File", keys: ["Ctrl+S"], icon: "save", needsDoc: true, enabled: hasDoc, run: () => A.saveActive(false) },
    { id: "file.saveas", title: "Save as…", group: "File", keys: ["Ctrl+Shift+S"], icon: "save", needsDoc: true, enabled: hasDoc, run: () => A.saveActive(true) },
    { id: "file.print", title: "Print…", group: "File", keys: ["Ctrl+P"], icon: "print", needsDoc: true, enabled: hasDoc, run: withDoc((t) => A.showDialog("print", { tab: t })) },
    { id: "file.close", title: "Close tab", group: "File", keys: ["Ctrl+W", "Ctrl+F4"], icon: "dismiss", enabled: hasDoc, run: () => tabs.active >= 0 && A.closeTab(tabs.active) },
    { id: "file.properties", title: "Document properties", group: "File", keys: ["Ctrl+D"], icon: "info", needsDoc: true, enabled: hasDoc, run: withDoc((t) => A.showDialog("properties", { tab: t })) },
    { id: "file.home", title: "Home", group: "File", icon: "apps", run: () => (tabs.active = -1) },
    { id: "app.settings", title: "Settings", group: "App", keys: ["Ctrl+,"], icon: "settings", run: () => A.showDialog("settings") },
    { id: "app.defaultapp", title: "Make Paperlight the default PDF app", group: "App", icon: "pin", run: () => api.openDefaultAppsSettings().catch(A.fail) },
    { id: "app.palette", title: "Command palette", group: "App", keys: ["Ctrl+K", "Ctrl+Shift+P"], icon: "keyboard", run: () => (ui.palette = !ui.palette) },
    { id: "app.exit", title: "Exit", group: "App", keys: ["Alt+F4"], icon: "dismiss", run: A.closeAllAndExit },

    // Edit
    { id: "edit.undo", title: "Undo", group: "Edit", keys: ["Ctrl+Z"], icon: "arrow_undo", enabled: () => !!doc()?.journal.can_undo, run: A.undo },
    { id: "edit.redo", title: "Redo", group: "Edit", keys: ["Ctrl+Y", "Ctrl+Shift+Z"], icon: "arrow_redo", enabled: () => !!doc()?.journal.can_redo, run: A.redo },
    {
      id: "edit.delete", title: "Delete selected comment", group: "Edit", keys: ["Delete"], icon: "delete",
      enabled: () => !!doc()?.selected,
      run: withDoc(async (t) => {
        const s = t.selected;
        if (!s) return;
        t.selected = null;
        await A.run(t, () => api.annotDelete(t.id, s.page, s.id));
      }),
    },
    { id: "edit.search", title: "Find", group: "Edit", keys: ["Ctrl+F"], icon: "search", needsDoc: true, enabled: hasDoc, run: A.openSearch },

    // View
    { id: "view.zoomin", title: "Zoom in", group: "View", keys: ["Ctrl+="], icon: "zoom_in", enabled: hasDoc, run: () => A.zoomStep(1) },
    { id: "view.zoomout", title: "Zoom out", group: "View", keys: ["Ctrl+-"], icon: "zoom_out", enabled: hasDoc, run: () => A.zoomStep(-1) },
    { id: "view.fitpage", title: "Fit page", group: "View", keys: ["Ctrl+0"], icon: "page_fit", enabled: hasDoc, run: () => A.setZoomMode("fit-page") },
    { id: "view.actual", title: "Actual size", group: "View", keys: ["Ctrl+1"], icon: "zoom_fit", enabled: hasDoc, run: () => A.setZoomMode("actual") },
    { id: "view.fitwidth", title: "Fit width", group: "View", keys: ["Ctrl+2"], icon: "arrow_maximize", enabled: hasDoc, run: () => A.setZoomMode("fit-width") },
    { id: "view.rotatecw", title: "Rotate view clockwise", group: "View", keys: ["Ctrl+Shift+="], icon: "arrow_rotate_clockwise", enabled: hasDoc, run: () => A.rotateView(90) },
    { id: "view.rotateccw", title: "Rotate view counterclockwise", group: "View", keys: ["Ctrl+Shift+-"], icon: "arrow_rotate_counterclockwise", enabled: hasDoc, run: () => A.rotateView(-90) },
    { id: "view.continuous", title: "Layout: continuous", group: "View", icon: "dual_screen_vertical_scroll", enabled: hasDoc, run: () => A.setLayout("continuous") },
    { id: "view.single", title: "Layout: single page", group: "View", icon: "document_one_page", enabled: hasDoc, run: () => A.setLayout("single") },
    { id: "view.two", title: "Layout: two pages", group: "View", icon: "book_open", enabled: hasDoc, run: () => A.setLayout("two") },
    { id: "view.cover", title: "Layout: two pages with cover", group: "View", icon: "book_open", enabled: hasDoc, run: () => A.setLayout("cover") },
    { id: "view.sidebar", title: "Show / hide sidebar", group: "View", keys: ["F4", "Ctrl+B"], icon: "panel_left", enabled: hasDoc, run: () => A.toggleSidebar() },
    { id: "view.thumbs", title: "Page thumbnails", group: "View", icon: "grid", enabled: hasDoc, run: () => A.toggleSidebar("thumbs") },
    { id: "view.outline", title: "Bookmarks", group: "View", icon: "document_bullet_list", enabled: hasDoc, run: () => A.toggleSidebar("outline") },
    { id: "view.comments", title: "Comments list", group: "View", icon: "comment", enabled: hasDoc, run: () => A.toggleSidebar("comments") },
    { id: "view.attachments", title: "Attachments", group: "View", icon: "attach", enabled: hasDoc, run: () => A.toggleSidebar("attachments") },
    { id: "view.reading", title: "Reading mode (full screen)", group: "View", keys: ["F11", "Ctrl+L"], icon: "full_screen_maximize", enabled: hasDoc, run: A.toggleFullscreen },
    { id: "view.night", title: "Night mode (dark pages)", group: "View", keys: ["Ctrl+Shift+N"], icon: "weather_moon", enabled: hasDoc, run: A.toggleNight },
    { id: "view.readaloud", title: "Read aloud", group: "View", keys: ["Ctrl+Shift+Y"], icon: "speaker_2", enabled: hasDoc, run: () => (readAloudState.on = !readAloudState.on) },
    { id: "nav.next", title: "Next page", group: "Go", keys: ["PageDown"], icon: "chevron_down", enabled: hasDoc, run: () => A.nextPage(1) },
    { id: "nav.prev", title: "Previous page", group: "Go", keys: ["PageUp"], icon: "chevron_up", enabled: hasDoc, run: () => A.nextPage(-1) },
    { id: "nav.back", title: "Back", group: "Go", keys: ["Alt+ArrowLeft"], icon: "arrow_left", enabled: () => !!doc()?.history.length, run: A.goBack },
    { id: "nav.forward", title: "Forward", group: "Go", keys: ["Alt+ArrowRight"], icon: "arrow_right", enabled: () => !!doc()?.future.length, run: A.goForward },
    { id: "nav.goto", title: "Go to page…", group: "Go", keys: ["Ctrl+G"], icon: "document_page_number", enabled: hasDoc, run: () => document.querySelector<HTMLInputElement>("#page-input")?.select() },

    // Tools
    { id: "tool.select", title: "Select tool", group: "Tools", keys: ["V"], icon: "cursor", enabled: hasDoc, run: () => (ui.tool = "select") },
    { id: "tool.hand", title: "Hand tool", group: "Tools", keys: ["H"], icon: "hand_left", enabled: hasDoc, run: () => (ui.tool = "hand") },
    { id: "tool.marquee", title: "Marquee zoom", group: "Tools", keys: ["Z"], icon: "zoom_in", enabled: hasDoc, run: () => (ui.tool = "marquee") },

    // Modes
    { id: "mode.view", title: "View mode", group: "Modes", icon: "eye", enabled: hasDoc, run: () => A.setMode("view") },
    { id: "mode.comment", title: "Comment mode", group: "Modes", icon: "comment", enabled: hasDoc, run: () => A.setMode("comment") },
    { id: "mode.fill", title: "Fill & Sign mode", group: "Modes", icon: "signature", enabled: hasDoc, run: () => A.setMode("fill") },
    { id: "mode.edit", title: "Edit mode", group: "Modes", icon: "edit", enabled: hasDoc, run: () => A.setMode("edit") },
    { id: "mode.organize", title: "Organize pages", group: "Modes", icon: "grid", enabled: hasDoc, run: () => A.setMode("organize") },
    { id: "mode.convert", title: "Convert mode", group: "Modes", icon: "arrow_export_ltr", enabled: hasDoc, run: () => A.setMode("convert") },
    { id: "mode.protect", title: "Protect mode", group: "Modes", icon: "shield_lock", enabled: hasDoc, run: () => A.setMode("protect") },

    // Convert / create
    { id: "convert.word", title: "Export to Word (.docx)", group: "Convert", icon: "document_text", enabled: hasDoc, run: withDoc((t) => A.showDialog("export", { tab: t, format: "docx" })) },
    { id: "convert.excel", title: "Export to Excel (.xlsx)", group: "Convert", icon: "table", enabled: hasDoc, run: withDoc((t) => A.showDialog("export", { tab: t, format: "xlsx" })) },
    { id: "convert.ppt", title: "Export to PowerPoint (.pptx)", group: "Convert", icon: "slide_text", enabled: hasDoc, run: withDoc((t) => A.showDialog("export", { tab: t, format: "pptx" })) },
    { id: "convert.image", title: "Export pages as images", group: "Convert", icon: "image", enabled: hasDoc, run: withDoc((t) => A.showDialog("export", { tab: t, format: "png" })) },
    { id: "convert.text", title: "Export as text", group: "Convert", icon: "document_text", enabled: hasDoc, run: withDoc((t) => A.showDialog("export", { tab: t, format: "txt" })) },
    { id: "convert.html", title: "Export as HTML", group: "Convert", icon: "code", enabled: hasDoc, run: withDoc((t) => A.showDialog("export", { tab: t, format: "html" })) },
    { id: "convert.extractimages", title: "Extract embedded images", group: "Convert", icon: "image_multiple", enabled: hasDoc, run: withDoc((t) => A.showDialog("export", { tab: t, format: "images" })) },
    { id: "convert.create", title: "Create PDF from files…", group: "Convert", keys: ["Ctrl+N"], icon: "document_add", run: () => A.showDialog("create", { mode: "create" }) },
    { id: "convert.combine", title: "Combine files into one PDF…", group: "Convert", icon: "document_multiple", run: () => A.showDialog("create", { mode: "combine" }) },
    { id: "convert.web", title: "Web page to PDF…", group: "Convert", icon: "globe", run: () => A.showDialog("url") },
    { id: "convert.compress", title: "Compress PDF…", group: "Convert", icon: "arrow_minimize", enabled: hasDoc, run: withDoc((t) => A.showDialog("compress", { tab: t })) },
    { id: "convert.ocr", title: "Recognize text (OCR)…", group: "Convert", icon: "scan_text", enabled: hasDoc, run: withDoc((t) => A.showDialog("ocr", { tab: t })) },

    // Edit content
    { id: "content.header", title: "Add header", group: "Edit", icon: "document_header", enabled: hasDoc, run: withDoc((t) => A.showDialog("stamp", { tab: t, kind: "header" })) },
    { id: "content.footer", title: "Add footer", group: "Edit", icon: "document_footer", enabled: hasDoc, run: withDoc((t) => A.showDialog("stamp", { tab: t, kind: "footer" })) },
    { id: "content.pagenumbers", title: "Add page numbers", group: "Edit", icon: "document_page_number", enabled: hasDoc, run: withDoc((t) => A.showDialog("stamp", { tab: t, kind: "page_numbers" })) },
    { id: "content.watermark", title: "Add watermark", group: "Edit", icon: "text_font", enabled: hasDoc, run: withDoc((t) => A.showDialog("stamp", { tab: t, kind: "watermark" })) },

    // Organize
    { id: "pages.split", title: "Split document…", group: "Pages", icon: "document_split_hint", enabled: hasDoc, run: withDoc((t) => A.showDialog("split", { tab: t })) },
    { id: "pages.insertfile", title: "Insert pages from file…", group: "Pages", icon: "document_add", enabled: hasDoc, run: withDoc((t) => A.showDialog("insert", { tab: t })) },

    // Forms
    { id: "form.reset", title: "Clear form", group: "Forms", icon: "arrow_undo", enabled: () => !!doc()?.info.has_forms, run: withDoc((t) => A.run(t, () => api.fieldsReset(t.id))) },
    { id: "form.signature", title: "Manage signatures…", group: "Forms", icon: "signature", run: () => A.showDialog("signature", {}) },

    // Protect
    { id: "protect.password", title: "Protect with password…", group: "Protect", icon: "lock_closed", enabled: hasDoc, run: withDoc((t) => A.showDialog("protect", { tab: t })) },
    {
      id: "protect.unlock", title: "Remove password", group: "Protect", icon: "lock_open",
      enabled: () => !!doc()?.info.is_encrypted,
      run: withDoc(async (t) => {
        const ok = await A.confirmDialog({ title: "Remove password?", message: `${t.name} will be saved without a password. Anyone with the file can open it.`, ok: "Remove password" });
        if (ok !== "ok") return;
        await A.withProgress("Removing password…", async () => {
          const s = await api.save(t.id, { remove_protection: true });
          t.setInfo(s.info);
          t.applyChange(s.change, s.info.sizes);
          t.dirty = false;
        }, () => "Password removed");
      }),
    },
    {
      id: "protect.apply", title: "Apply redactions", group: "Protect", icon: "shield_checkmark", enabled: hasDoc,
      run: withDoc(async (t) => {
        const ok = await A.confirmDialog({
          title: "Apply redactions?",
          message: "Everything under the redaction marks will be permanently removed - text, images and drawings. This cannot be undone after you save.",
          ok: "Apply", danger: true,
        });
        if (ok !== "ok") return;
        const pages = await A.run(t, () => api.applyRedactions(t.id));
        if (pages && pages.length) {
          const { toast } = await import("./state.svelte");
          toast("success", `Redacted ${pages.length} page${pages.length > 1 ? "s" : ""}. Save to make it permanent.`);
        }
      }),
    },
    { id: "protect.searchredact", title: "Find & redact…", group: "Protect", icon: "document_search", enabled: hasDoc, run: withDoc((t) => A.showDialog("search-redact", { tab: t })) },
    {
      id: "protect.sanitize", title: "Remove hidden information…", group: "Protect", icon: "shield_lock", enabled: hasDoc,
      run: withDoc(async (t) => {
        const ok = await A.confirmDialog({
          title: "Remove hidden information?",
          message: "Removes metadata (author, dates, software), XMP data, attachments, scripts and automatic actions. A cleaned copy will be saved.",
          ok: "Choose where to save",
        });
        if (ok !== "ok") return;
        const dest = await A.pickSavePath(A.suggestName(t, " (clean)"));
        if (!dest) return;
        await A.withProgress("Removing hidden information…", async () => {
          const s = await api.save(t.id, { dest, sanitize: true });
          t.setInfo(s.info);
          t.applyChange(s.change, s.info.sizes);
          t.dirty = false;
          return s.result.path;
        }, (p) => `Saved ${A.baseName(p)}`);
      }),
    },
    {
      id: "protect.flatten", title: "Flatten comments and form fields", group: "Protect", icon: "square_multiple", enabled: hasDoc,
      run: withDoc(async (t) => {
        const ok = await A.confirmDialog({ title: "Flatten?", message: "Comments and filled form fields become part of the page and can no longer be edited.", ok: "Flatten" });
        if (ok === "ok") await A.run(t, () => api.flatten(t.id, true, true));
      }),
    },
  ];
  return cache!;
}

export function runCommand(id: string) {
  const c = commands().find((x) => x.id === id);
  if (c && (c.enabled?.() ?? true)) return c.run();
}

export function shortcutOf(id: string) {
  return commands().find((c) => c.id === id)?.keys?.[0] ?? "";
}

// keep app referenced for future use in enabled() checks
void app;
