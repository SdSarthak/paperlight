// Typed wrappers for every Rust command. Coordinates are page-space points (top-left origin).
import { invoke } from "@tauri-apps/api/core";

export type R4 = [number, number, number, number];
export type Q8 = [number, number, number, number, number, number, number, number];

export interface Permissions { print: boolean; copy: boolean; modify: boolean; annotate: boolean; form: boolean; assemble: boolean }
export interface DocInfo {
  id: number; path: string | null; name: string; source_format: string | null;
  sizes: [number, number][]; page_revs: number[]; title: string;
  has_outline: boolean; has_forms: boolean; has_xfa: boolean; is_encrypted: boolean;
  permissions: Permissions; labels: string[] | null; attachments: number;
  can_undo: boolean; can_redo: boolean;
  from_internet: boolean; origin: string | null; has_scripts: boolean; scripts_enabled: boolean;
}
export interface ViewState { page: number; zoom_mode: string; scale: number; offset: number; layout: string; rotation: number; last_opened: number }
export type OpenResult =
  | { status: "ok"; info: DocInfo; view: ViewState | null }
  | { status: "needs_password"; path: string }
  | { status: "error"; path: string; message: string };

export interface Settings {
  theme: "system" | "light" | "dark"; author: string;
  window: { x: number; y: number; w: number; h: number; maximized: boolean } | null;
  sidebar_open: boolean; sidebar_width: number; sidebar_tab: string;
  default_zoom: string; default_layout: string; night_mode: boolean; smooth_scroll: boolean;
  restore_position: boolean; native_titlebar: boolean; viewer_w: number; viewer_h: number; dpr: number;
  recent: string[]; default_app_prompted: boolean; tool_colors: Record<string, string>; tile_format: string; ocr_language: string;
}
export interface DefaultAppStatus { registered: boolean; is_default: boolean; current_progid: string | null }
export interface Startup {
  dark: boolean; accent: string | null; settings: Settings; opened: OpenResult[]; perf: boolean;
  version: string; default_app: DefaultAppStatus; test_mode: boolean;
}
export interface ChangeSet { rev: number; pages: number[] | null; page_revs: number[] }
export interface Journal { can_undo: boolean; can_redo: boolean; undo_label: string | null; redo_label: string | null; dirty: boolean }
export interface Changed<T> { value: T; change: ChangeSet; journal: Journal; sizes: [number, number][] | null }

export interface TLine {
  t: string; b: R4; c: number[]; size: number; font: string; bold: boolean; italic: boolean;
  serif: boolean; mono: boolean; color: string; dir: [number, number]; block: number;
}
export interface PageText { page: number; lines: TLine[]; images: R4[] }
export interface Hit { page: number; quads: Q8[]; before: string; text: string; after: string }
export interface SearchChunk { hits: Hit[]; next: number | null; page_count: number }
export interface OutlineItem { title: string; page: number | null; y: number | null; uri: string | null; children: OutlineItem[] }
export interface Metadata {
  title: string; author: string; subject: string; keywords: string; creator: string; producer: string;
  created: string; modified: string; format: string; encryption: string; page_count: number;
  file_size: number; path: string | null; page_size: [number, number] | null; fonts: string[];
}
export interface Attachment { name: string; filename: string; size: number; mime: string | null }
export interface LinkInfo { rect: R4; uri: string | null; page: number | null; y: number | null }
export interface AnnotInfo {
  id: number; page: number; kind: string; rect: R4; color: string | null; fill: string | null;
  opacity: number; width: number; contents: string; author: string; modified: string;
  quads: Q8[]; vertices: [number, number][]; ink: [number, number][][]; line: R4 | null;
  line_end: string | null; line_start: string | null; icon: string | null;
  font_size: number | null; text_color: string | null; image: boolean;
}
export type NewAnnot =
  | { type: "markup"; subtype: "highlight" | "underline" | "strikeout" | "squiggly"; quads: Q8[]; color: string; opacity: number; contents?: string }
  | { type: "note"; at: [number, number]; text: string; color: string; icon?: string }
  | { type: "free_text"; rect: R4; text: string; color: string; size: number; font?: string; fill?: string | null; border?: string | null }
  | { type: "ink"; strokes: [number, number][][]; color: string; width: number; opacity: number }
  | { type: "shape"; shape: "rect" | "ellipse"; rect: R4; color: string; fill?: string | null; width: number; opacity: number }
  | { type: "line"; a: [number, number]; b: [number, number]; color: string; width: number; opacity: number; arrow_end?: boolean; arrow_start?: boolean }
  | { type: "polygon"; points: [number, number][]; color: string; fill?: string | null; width: number; opacity: number; closed: boolean }
  | { type: "stamp"; rect: R4; label: string; color: string }
  | { type: "image"; rect: R4; png_base64?: string; path?: string; contents?: string }
  | { type: "redact"; quads?: Q8[]; rect?: R4 | null };
export interface AnnotChanges {
  color?: string; fill?: string; clear_fill?: boolean; opacity?: number; width?: number; contents?: string;
  font_size?: number; text_color?: string; rect?: R4; offset?: [number, number]; icon?: string;
}
export interface FieldInfo {
  id: number; page: number; name: string; kind: string; rect: R4; value: string; options: [string, string][];
  on_state: string | null; readonly: boolean; required: boolean; multiline: boolean; password: boolean;
  multiselect: boolean; editable_combo: boolean; max_len: number | null; font_size: number; align: number;
  selected: string[]; signed: boolean;
}
export interface TextStyle { font: string; size: number; color: string; bold?: boolean; italic?: boolean; align?: number; serif?: boolean; mono?: boolean }
export interface Stamp {
  kind: "header" | "footer" | "page_numbers" | "watermark"; text: string; align?: string; size: number; color: string;
  opacity?: number; margin?: number; angle?: number; font?: string; pages?: number[]; start?: number;
}
export interface SaveRequest {
  dest?: string | null; incremental?: boolean;
  protect?: { user_password: string; owner_password: string; allow_print: boolean; allow_copy: boolean; allow_edit: boolean; allow_annotate: boolean; allow_forms: boolean } | null;
  remove_protection?: boolean; compress?: { dpi: number; threshold_dpi: number; jpeg_quality: number } | null; sanitize?: boolean;
}
export interface SaveResult { path: string; bytes_before: number; bytes_after: number; incremental: boolean; reopened: boolean }
export interface Saved { result: SaveResult; info: DocInfo; change: ChangeSet }
export interface RecentEntry { path: string; name: string; folder: string; exists: boolean; modified: number; size: number }
export interface Printer { name: string; is_default: boolean }
export interface PrintOptions {
  printer: string; pages: number[]; copies: number; collate: boolean; scaling: string; orientation: string;
  grayscale: boolean; annotations: boolean; title: string;
}
export interface OcrLang { tag: string; name: string }
export interface OcrResult { pages_done: number; pages_skipped: number; words: number; cancelled: boolean; change: ChangeSet | null }
export interface OfficeStatus { word: boolean; excel: boolean; powerpoint: boolean }
export interface SavedSignature { id: string; kind: string; mode: string; strokes: [number, number][][]; aspect: number; png: string; color: string }
export interface SecurityStatus { safe_dll_search: boolean; image_load_flags: number; font_disable_flags: number; cfa_enabled: boolean }

const call = <T>(cmd: string, args?: Record<string, unknown>) => invoke<T>(cmd, args);

export const api = {
  startup: () => call<Startup>("startup"),
  perfMark: (label: string) => call<void>("perf_mark", { label }),
  sinceStart: () => call<number>("since_start"),
  openFiles: (paths: string[], password?: string) => call<OpenResult[]>("open_files", { paths, password: password ?? null }),
  closeDoc: (id: number) => call<void>("close_doc", { id }),
  docInfo: (id: number) => call<DocInfo>("doc_info", { id }),
  setViewport: (id: number, first: number, last: number) => call<void>("set_viewport", { id, first, last }),
  getSettings: () => call<Settings>("get_settings"),
  saveSettings: (patch: Partial<Settings>) => call<Settings>("save_settings", { patch }),
  saveView: (path: string, view: ViewState) => call<void>("save_view", { path, view }),
  removeRecent: (path: string) => call<Settings>("remove_recent", { path }),
  recentFiles: () => call<RecentEntry[]>("recent_files"),
  appExit: () => call<void>("app_exit"),
  defaultAppStatus: () => call<DefaultAppStatus>("default_app_status"),
  openDefaultAppsSettings: () => call<void>("open_default_apps_settings"),
  openExternal: (url: string) => call<void>("open_external", { url }),
  revealInExplorer: (path: string) => call<void>("reveal_in_explorer", { path }),
  fileExists: (path: string) => call<boolean>("file_exists", { path }),
  fileMtime: (path: string) => call<number>("file_mtime", { path }),
  trimMemory: (low: boolean) => call<void>("trim_memory", { low }),
  memoryStats: () => call<{ tile_cache_bytes: number; open_docs: number }>("memory_stats"),
  pageText: (id: number, page: number) => call<PageText>("page_text", { id, page }),
  search: (id: number, query: string, caseSensitive: boolean, wholeWord: boolean, from: number, count: number) =>
    call<SearchChunk>("search", { id, query, caseSensitive, wholeWord, from, count }),
  plainText: (id: number, from: number, to: number) => call<string>("plain_text", { id, from, to }),
  outline: (id: number) => call<OutlineItem[]>("outline", { id }),
  metadata: (id: number) => call<Metadata>("metadata", { id }),
  attachments: (id: number) => call<Attachment[]>("attachments", { id }),
  saveAttachment: (id: number, name: string, dest: string) => call<void>("save_attachment", { id, name, dest }),
  isDangerousName: (name: string) => call<boolean>("is_dangerous_name", { name }),
  enableScripts: (id: number) => call<Changed<null>>("enable_scripts", { id }),
  links: (id: number, page: number) => call<LinkInfo[]>("links", { id, page }),
  annotsPage: (id: number, page: number) => call<AnnotInfo[]>("annots_page", { id, page }),
  annotsAll: (id: number) => call<AnnotInfo[]>("annots_all", { id }),
  annotCreate: (id: number, page: number, spec: NewAnnot) => call<Changed<AnnotInfo>>("annot_create", { id, page, spec }),
  annotUpdate: (id: number, page: number, annot: number, changes: AnnotChanges) => call<Changed<AnnotInfo>>("annot_update", { id, page, annot, changes }),
  annotDelete: (id: number, page: number, annot: number) => call<Changed<null>>("annot_delete", { id, page, annot }),
  applyRedactions: (id: number) => call<Changed<number[]>>("apply_redactions", { id }),
  flatten: (id: number, annotsToo: boolean, fields: boolean) => call<Changed<null>>("flatten", { id, annotsToo, fields }),
  fieldsPage: (id: number, page: number) => call<FieldInfo[]>("fields_page", { id, page }),
  fieldSet: (id: number, page: number, field: number, value: string, values?: string[] | null) =>
    call<Changed<FieldInfo[]>>("field_set", { id, page, field, value, values: values ?? null }),
  fieldsReset: (id: number) => call<Changed<null>>("fields_reset", { id }),
  pagesWithFields: (id: number) => call<number[]>("pages_with_fields", { id }),
  undo: (id: number) => call<Changed<null>>("undo", { id }),
  redo: (id: number) => call<Changed<null>>("redo", { id }),
  journal: (id: number) => call<Journal>("journal", { id }),
  pagesRotate: (id: number, pages: number[], delta: number) => call<Changed<null>>("pages_rotate", { id, pages, delta }),
  pagesDelete: (id: number, pages: number[]) => call<Changed<null>>("pages_delete", { id, pages }),
  pagesReorder: (id: number, order: number[]) => call<Changed<null>>("pages_reorder", { id, order }),
  pagesDuplicate: (id: number, pages: number[]) => call<Changed<null>>("pages_duplicate", { id, pages }),
  pagesInsertBlank: (id: number, at: number, size?: [number, number] | null) => call<Changed<null>>("pages_insert_blank", { id, at, size: size ?? null }),
  pagesInsertFile: (id: number, at: number, path: string, password?: string) => call<Changed<number>>("pages_insert_file", { id, at, path, password: password ?? null }),
  pagesReplace: (id: number, page: number, path: string, srcPage: number) => call<Changed<null>>("pages_replace", { id, page, path, srcPage }),
  pagesExtract: (id: number, pages: number[], dest: string) => call<void>("pages_extract", { id, pages, dest }),
  pagesSplit: (id: number, ranges: number[][], dir: string, stem: string) => call<string[]>("pages_split", { id, ranges, dir, stem }),
  pagesCrop: (id: number, pages: number[], rect: R4) => call<Changed<null>>("pages_crop", { id, pages, rect }),
  editText: (id: number, page: number, edit: { quads: Q8[]; rect: R4; text: string; style: TextStyle }) =>
    call<Changed<boolean>>("edit_text", { id, page, edit }),
  addText: (id: number, page: number, rect: R4, text: string, style: TextStyle) => call<Changed<null>>("add_text", { id, page, rect, text, style }),
  imageSize: (path: string) => call<[number, number]>("image_size", { path }),
  addImage: (id: number, page: number, rect: R4, source: { path?: string; png_base64?: string }) =>
    call<Changed<null>>("add_image", { id, page, rect, source: { path: source.path ?? null, png_base64: source.png_base64 ?? null } }),
  deleteImage: (id: number, page: number, rect: R4) => call<Changed<null>>("delete_image", { id, page, rect }),
  addLink: (id: number, page: number, rect: R4, uri: string | null, targetPage: number | null) => call<Changed<null>>("add_link", { id, page, rect, uri, targetPage }),
  removeLinks: (id: number, page: number, rect: R4) => call<Changed<number>>("remove_links", { id, page, rect }),
  stamp: (id: number, spec: Stamp) => call<Changed<number[]>>("stamp", { id, spec }),
  save: (id: number, request: SaveRequest) => call<Saved>("save", { id, request }),
  createPdf: (paths: string[]) => call<DocInfo>("create_pdf", { paths }),
  urlToPdf: (url: string) => call<DocInfo>("url_to_pdf", { url }),
  exportImages: (id: number, pages: number[], dir: string, stem: string, format: string, dpi: number) =>
    call<string[]>("export_images", { id, pages, dir, stem, format, dpi }),
  exportText: (id: number, dest: string) => call<void>("export_text", { id, dest }),
  exportHtml: (id: number, dest: string) => call<void>("export_html", { id, dest }),
  extractImages: (id: number, dir: string, stem: string) => call<string[]>("extract_images", { id, dir, stem }),
  officeStatus: () => call<OfficeStatus>("office_status"),
  exportOffice: (id: number, format: string, dest: string) => call<string>("export_office", { id, format, dest }),
  officeSecurityCheck: () => call<{ automation_security: number }>("office_security_check"),
  ocrLanguages: () => call<OcrLang[]>("ocr_languages"),
  ocrRun: (id: number, pages: number[], lang: string | null, force: boolean) => call<OcrResult>("ocr_run", { id, pages, lang, force }),
  ocrCancel: () => call<void>("ocr_cancel"),
  printers: () => call<Printer[]>("printers"),
  printDoc: (id: number, options: PrintOptions) => call<number>("print_doc", { id, options }),
  printCancel: () => call<void>("print_cancel"),
  printerProperties: (printer: string) => call<void>("printer_properties", { printer }),
  signaturesGet: () => call<SavedSignature[]>("signatures_get"),
  signaturesSet: (list: SavedSignature[]) => call<void>("signatures_set", { list }),
  securityStatus: () => call<SecurityStatus>("security_status"),
};

/** URL of one tile of a page (served by the Rust renderer). */
export function tileUrl(doc: number, page: number, rev: number, scaleM: number, tx: number, ty: number, fmt: string) {
  return `http://plt.localhost/t/${doc}/${page}/${rev}/${scaleM}/${tx}/${ty}.${fmt}`;
}

/** URL of a whole page rendered at a pixel width (thumbnails, previews). */
export function pageUrl(doc: number, page: number, rev: number, width: number) {
  return `http://plt.localhost/p/${doc}/${page}/${rev}/${Math.round(width)}.png`;
}

export const TILE = 512;
