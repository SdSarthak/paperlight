// Every user action lives here, so toolbar buttons, menus, shortcuts and the command palette
// all share one implementation.
import { open as openDialogNative, save as saveDialogNative } from "@tauri-apps/plugin-dialog";
import { api, type Changed, type DocInfo, type OpenResult, type ViewState } from "./ipc";
import { activeTab, app, DocTab, dismissToast, tabs, toast, ui, updateToast, type Mode, type Tool } from "./state.svelte";
import { fitPage, fitWidth, PT_TO_CSS, roundScale, type LayoutMode } from "./layout";

// ---------- dialogs ----------

export interface DialogSpec {
  name: string;
  props: Record<string, unknown>;
  resolve: (v: unknown) => void;
}
export const dialogs = $state({ stack: [] as DialogSpec[] });

export function showDialog<T = unknown>(name: string, props: Record<string, unknown> = {}): Promise<T | undefined> {
  return new Promise((resolve) => {
    dialogs.stack.push({ name, props, resolve: resolve as (v: unknown) => void });
  });
}
export function closeDialog(spec: DialogSpec, value?: unknown) {
  const i = dialogs.stack.indexOf(spec);
  if (i >= 0) dialogs.stack.splice(i, 1);
  spec.resolve(value);
}

export function confirmDialog(opts: { title: string; message: string; ok?: string; cancel?: string; extra?: string; danger?: boolean }) {
  return showDialog<"ok" | "extra" | undefined>("confirm", opts);
}

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return String(e);
}

export function fail(e: unknown) {
  toast("error", errorText(e), {}, 7000);
}

// ---------- open / tabs ----------

const PDF_FILTERS = [
  { name: "PDF and supported files", extensions: ["pdf", "xps", "oxps", "epub", "cbz", "fb2", "png", "jpg", "jpeg", "tif", "tiff", "bmp", "gif", "svg"] },
  { name: "PDF", extensions: ["pdf"] },
  { name: "All files", extensions: ["*"] },
];

export async function openPicker() {
  const sel = await openDialogNative({ multiple: true, filters: PDF_FILTERS, title: "Open" });
  if (!sel) return;
  await openPaths(Array.isArray(sel) ? sel : [sel]);
}

export async function openPaths(paths: string[]) {
  // already open? just switch
  const fresh: string[] = [];
  for (const p of paths) {
    const i = tabs.list.findIndex((t) => t.path && t.path.toLowerCase() === p.toLowerCase());
    if (i >= 0) tabs.active = i;
    else fresh.push(p);
  }
  if (!fresh.length) return;
  const t = fresh.length > 1 ? toast("progress", `Opening ${fresh.length} files…`) : 0;
  try {
    const results = await api.openFiles(fresh);
    await handleOpenResults(results);
  } catch (e) {
    fail(e);
  } finally {
    if (t) dismissToast(t);
  }
}

export async function handleOpenResults(results: OpenResult[]) {
  for (const r of results) {
    if (r.status === "ok") addTab(r.info, r.view);
    else if (r.status === "needs_password") await askPasswordAndOpen(r.path);
    else toast("error", `${baseName(r.path)}: ${r.message}`, {}, 8000);
  }
}

async function askPasswordAndOpen(path: string) {
  let message = "";
  for (let attempt = 0; attempt < 5; attempt++) {
    const pw = await showDialog<string>("password", { name: baseName(path), message });
    if (pw === undefined) return;
    const [r] = await api.openFiles([path], pw);
    if (r.status === "ok") {
      addTab(r.info, r.view);
      return;
    }
    if (r.status === "error") {
      fail(r.message);
      return;
    }
    message = "That password is not correct.";
  }
}

export function baseName(p: string) {
  return p.split(/[\\/]/).pop() ?? p;
}

export function addTab(info: DocInfo, view: ViewState | null) {
  const tab = new DocTab(info);
  const s = app.settings;
  const restore = s?.restore_position !== false && view;
  tab.layout = ((restore && view?.layout) || s?.default_layout || "continuous") as LayoutMode;
  const zm = (restore && view?.zoom_mode) || s?.default_zoom || "fit-width";
  tab.zoomMode = zm === "custom" ? "custom" : zm === "fit-page" ? "fit-page" : zm === "actual" ? "custom" : "fit-width";
  if (zm === "actual") tab.scale = PT_TO_CSS;
  if (zm === "custom" && view?.scale) tab.scale = view.scale;
  if (restore && view) {
    tab.page = Math.min(view.page, info.sizes.length - 1);
    tab.offset = view.offset ?? 0;
    tab.rotation = view.rotation ?? 0;
  }
  tabs.list.push(tab);
  tabs.active = tabs.list.length - 1;
  if (ui.mode === "organize") ui.mode = "view";
  return tab;
}

export function persistView(tab: DocTab) {
  if (!tab.path || tab.info.source_format) return;
  api
    .saveView(tab.path, {
      page: tab.page,
      zoom_mode: tab.zoomMode,
      scale: tab.scale,
      offset: tab.offset,
      layout: tab.layout,
      rotation: tab.rotation,
      last_opened: 0,
    })
    .catch(() => {});
}

export async function closeTab(index: number, force = false): Promise<boolean> {
  const tab = tabs.list[index];
  if (!tab) return true;
  if (tab.dirty && !force) {
    tabs.active = index;
    const r = await confirmDialog({
      title: "Save changes?",
      message: `Do you want to save the changes to ${tab.name}?`,
      ok: "Save",
      extra: "Don't save",
      cancel: "Cancel",
    });
    if (r === undefined) return false;
    if (r === "ok") {
      const saved = await saveTab(tab);
      if (!saved) return false;
    }
  }
  persistView(tab);
  tabs.list.splice(index, 1);
  api.closeDoc(tab.id).catch(() => {});
  if (tabs.active >= tabs.list.length) tabs.active = tabs.list.length - 1;
  else if (index < tabs.active) tabs.active--;
  return true;
}

export async function closeAllAndExit() {
  for (let i = tabs.list.length - 1; i >= 0; i--) {
    if (!(await closeTab(i))) return;
  }
  await api.appExit();
}

// ---------- applying changes ----------

export function applyChanged<T>(tab: DocTab, r: Changed<T>): T {
  tab.applyChange(r.change, r.sizes, r.journal);
  return r.value;
}

export async function run<T>(tab: DocTab, f: () => Promise<Changed<T>>): Promise<T | undefined> {
  try {
    return applyChanged(tab, await f());
  } catch (e) {
    fail(e);
    return undefined;
  }
}

export async function undo() {
  const t = activeTab();
  if (!t || !t.journal.can_undo) return;
  await run(t, () => api.undo(t.id));
}
export async function redo() {
  const t = activeTab();
  if (!t || !t.journal.can_redo) return;
  await run(t, () => api.redo(t.id));
}

// ---------- save ----------

export async function pickSavePath(defaultName: string, ext = "pdf", title = "Save as"): Promise<string | null> {
  const filters =
    ext === "pdf"
      ? [{ name: "PDF", extensions: ["pdf"] }]
      : [{ name: ext.toUpperCase(), extensions: [ext] }];
  const p = await saveDialogNative({ defaultPath: defaultName, filters, title });
  return p ?? null;
}

export function suggestName(tab: DocTab, suffix = "", ext = "pdf") {
  const base = tab.name.replace(/\.[^.]+$/, "");
  const dir = tab.path ? tab.path.replace(/[\\/][^\\/]*$/, "") : "";
  const name = `${base}${suffix}.${ext}`;
  return dir ? `${dir}\\${name}` : name;
}

export async function saveTab(tab: DocTab, saveAs = false): Promise<boolean> {
  let dest: string | null = null;
  if (saveAs || !tab.path || tab.info.source_format) {
    dest = await pickSavePath(suggestName(tab));
    if (!dest) return false;
  }
  const t = toast("progress", "Saving…");
  try {
    const saved = await api.save(tab.id, { dest, incremental: !dest });
    tab.setInfo(saved.info);
    tab.applyChange(saved.change, saved.info.sizes);
    tab.dirty = false;
    tab.journal = await api.journal(tab.id);
    dismissToast(t);
    toast("success", saved.result.incremental ? "Saved" : `Saved to ${baseName(saved.result.path)}`, {}, 2200);
    return true;
  } catch (e) {
    dismissToast(t);
    fail(e);
    return false;
  }
}

export async function saveActive(saveAs = false) {
  const t = activeTab();
  if (t) await saveTab(t, saveAs);
}

// ---------- view ----------

export function viewerSize(): [number, number] {
  const el = document.querySelector<HTMLElement>(".viewer-scroll");
  return el ? [el.clientWidth, el.clientHeight] : [window.innerWidth - 40, window.innerHeight - 120];
}

export function effectiveScale(tab: DocTab): number {
  const [w, h] = viewerSize();
  const sizes = tab.viewSizes();
  const ref = sizes[tab.page] ?? sizes[0] ?? [612, 792];
  if (tab.zoomMode === "fit-width") return fitWidth(w, ref[0], tab.layout);
  if (tab.zoomMode === "fit-page") return fitPage(w, h, ref[0], ref[1], tab.layout);
  return tab.scale;
}

const ZOOM_STEPS = [0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4, 5, 6.4];

export function setZoom(tab: DocTab, percent: number) {
  const p = Math.max(5, Math.min(800, percent));
  tab.zoomMode = "custom";
  tab.scale = roundScale((p / 100) * PT_TO_CSS);
}

export function zoomStep(dir: 1 | -1) {
  const t = activeTab();
  if (!t) return;
  const cur = effectiveScale(t) / PT_TO_CSS;
  const next = dir > 0 ? ZOOM_STEPS.find((z) => z > cur + 0.001) ?? 8 : [...ZOOM_STEPS].reverse().find((z) => z < cur - 0.001) ?? 0.1;
  setZoom(t, next * 100);
}

export function setZoomMode(mode: "fit-width" | "fit-page" | "actual") {
  const t = activeTab();
  if (!t) return;
  if (mode === "actual") setZoom(t, 100);
  else t.zoomMode = mode;
}

export function rotateView(delta: number) {
  const t = activeTab();
  if (t) t.rotation = (((t.rotation + delta) % 360) + 360) % 360;
}

export function setLayout(l: LayoutMode) {
  const t = activeTab();
  if (t) {
    t.layout = l;
    t.go(t.page);
  }
}

export function nextPage(d = 1) {
  const t = activeTab();
  if (!t) return;
  const step = t.layout === "two" || t.layout === "cover" ? 2 : 1;
  t.go(t.page + d * step);
}

export function goBack() {
  const t = activeTab();
  if (!t || !t.history.length) return;
  const h = t.history.pop()!;
  t.future.push({ page: t.page, y: 0 });
  t.go(h.page, h.y);
}
export function goForward() {
  const t = activeTab();
  if (!t || !t.future.length) return;
  const h = t.future.pop()!;
  t.history.push({ page: t.page, y: 0 });
  t.go(h.page, h.y);
}

export function setMode(m: Mode) {
  ui.mode = m;
  const defaults: Record<Mode, Tool> = {
    view: "select",
    comment: "highlight",
    fill: "fill-text",
    edit: "edit-text",
    organize: "select",
    convert: "select",
    protect: "select",
  };
  ui.tool = defaults[m];
  const t = activeTab();
  if (t) t.selected = null;
}

export function setTool(tool: Tool) {
  // A tool button always selects its tool (Escape goes back to the pointer).
  ui.tool = tool;
}

export async function toggleFullscreen() {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const w = getCurrentWindow();
  const fs = await w.isFullscreen();
  await w.setFullscreen(!fs);
  ui.reading = !fs;
}

export function toggleNight() {
  ui.night = !ui.night;
  api.saveSettings({ night_mode: ui.night }).then((s) => (app.settings = s)).catch(() => {});
}

export function toggleSidebar(tab?: typeof ui.sidebarTab) {
  if (tab && ui.sidebarTab !== tab) {
    ui.sidebarTab = tab;
    ui.sidebarOpen = true;
  } else ui.sidebarOpen = !ui.sidebarOpen;
  api.saveSettings({ sidebar_open: ui.sidebarOpen, sidebar_tab: ui.sidebarTab }).then((s) => (app.settings = s)).catch(() => {});
}

export function openSearch() {
  ui.sidebarTab = "search";
  ui.sidebarOpen = true;
  setTimeout(() => document.querySelector<HTMLInputElement>("#search-input")?.select(), 30);
}

// ---------- links ----------

export async function openLink(uri: string) {
  const ok = await confirmDialog({
    title: "Open this link?",
    message: `This document wants to open:\n\n${uri}\n\nOnly continue if you trust the document and the address.`,
    ok: "Open link",
    cancel: "Cancel",
  });
  if (ok === "ok") api.openExternal(uri).catch(fail);
}

// ---------- long jobs ----------

export async function withProgress<T>(text: string, f: () => Promise<T>, done?: (v: T) => string): Promise<T | undefined> {
  const t = toast("progress", text);
  try {
    const v = await f();
    dismissToast(t);
    if (done) toast("success", done(v));
    return v;
  } catch (e) {
    dismissToast(t);
    fail(e);
    return undefined;
  }
}

export function showInFolder(path: string) {
  return { label: "Show in folder", run: () => api.revealInExplorer(path).catch(fail) };
}

export { updateToast };
