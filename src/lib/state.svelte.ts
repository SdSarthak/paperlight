// Global reactive state (Svelte 5 runes).
import type {
  AnnotInfo, ChangeSet, DefaultAppStatus, DocInfo, FieldInfo, Hit, Journal, LinkInfo, OfficeStatus, PageText, Settings,
} from "./ipc";
import type { LayoutMode, ZoomMode } from "./layout";

export type Mode = "view" | "comment" | "fill" | "edit" | "organize" | "convert" | "protect";

export type Tool =
  | "select" | "hand" | "marquee"
  | "highlight" | "underline" | "strikeout" | "squiggly" | "note" | "freetext" | "pen" | "eraser"
  | "rect" | "ellipse" | "line" | "arrow" | "polygon" | "stamp" | "image-stamp"
  | "fill-text" | "check" | "cross" | "dot" | "date" | "signature" | "initials"
  | "edit-text" | "add-text" | "add-image" | "edit-image" | "link" | "crop"
  | "redact-area" | "redact-text";

export interface Toast {
  id: number;
  kind: "info" | "success" | "error" | "progress";
  text: string;
  progress?: number;
  action?: { label: string; run: () => void };
  cancel?: () => void;
}

export const app = $state({
  ready: false,
  dark: false,
  systemDark: false,
  accent: "#0067c0",
  version: "",
  testMode: false,
  perf: false,
  settings: null as Settings | null,
  defaultApp: null as DefaultAppStatus | null,
  office: null as OfficeStatus | null,
  maximized: false,
  focused: true,
});

export const ui = $state({
  mode: "view" as Mode,
  tool: "select" as Tool,
  sidebarOpen: false,
  sidebarTab: "thumbs" as "thumbs" | "outline" | "comments" | "search" | "attachments",
  palette: false,
  reading: false,
  night: false,
  toasts: [] as Toast[],
  /** tool options */
  color: "#ffd400",
  strokeColor: "#e5484d",
  textColor: "#1a1a1c",
  opacity: 1,
  width: 2,
  fontSize: 12,
  font: "sans",
  stamp: "Approved",
  pendingImage: null as { path?: string; png?: string; w: number; h: number } | null,
  pendingSignature: null as string | null,
  dragOver: false,
});

let toastSeq = 1;
export function toast(kind: Toast["kind"], text: string, extra: Partial<Toast> = {}, ms = 4200): number {
  const id = toastSeq++;
  ui.toasts.push({ id, kind, text, ...extra });
  if (kind !== "progress" && ms > 0) setTimeout(() => dismissToast(id), ms);
  return id;
}
export function updateToast(id: number, patch: Partial<Toast>) {
  const t = ui.toasts.find((x) => x.id === id);
  if (t) Object.assign(t, patch);
}
export function dismissToast(id: number) {
  const i = ui.toasts.findIndex((x) => x.id === id);
  if (i >= 0) ui.toasts.splice(i, 1);
}

interface Cached<T> {
  rev: number;
  data: T;
}

export interface SearchState {
  query: string;
  caseSensitive: boolean;
  wholeWord: boolean;
  hits: Hit[];
  current: number;
  running: boolean;
  scanned: number;
  token: number;
}

export interface Selection {
  page: number;
  id: number;
}

export class DocTab {
  id: number;
  info = $state<DocInfo>(null as unknown as DocInfo);
  sizes = $state<[number, number][]>([]);
  revs = $state<number[]>([]);
  scale = $state(1);
  zoomMode = $state<ZoomMode>("fit-width");
  layout = $state<LayoutMode>("continuous");
  rotation = $state(0);
  page = $state(0);
  /** scroll offset inside the current page (0..1), for restore */
  offset = 0;
  dirty = $state(false);
  journal = $state<Journal>({ can_undo: false, can_redo: false, undo_label: null, redo_label: null, dirty: false });
  /** organize-mode page selection */
  pageSel = $state<number[]>([]);
  selected = $state<Selection | null>(null);
  editingAnnot = $state<Selection | null>(null);
  search = $state<SearchState>({ query: "", caseSensitive: false, wholeWord: false, hits: [], current: -1, running: false, scanned: 0, token: 0 });
  history: { page: number; y: number }[] = [];
  future: { page: number; y: number }[] = [];
  lastMtime = 0;
  scriptsBar = $state(false);
  internetBar = $state(false);
  /** bump to make page layers refetch */
  epoch = $state(0);
  /** pending scroll request handled by the viewer */
  scrollTo = $state<{ page: number; y?: number; x?: number; smooth?: boolean; token: number } | null>(null);

  text = new Map<number, Cached<PageText>>();
  annots = new Map<number, Cached<AnnotInfo[]>>();
  fields = new Map<number, Cached<FieldInfo[]>>();
  links = new Map<number, Cached<LinkInfo[]>>();

  constructor(info: DocInfo) {
    this.id = info.id;
    this.setInfo(info);
  }

  setInfo(info: DocInfo) {
    this.info = info;
    this.sizes = info.sizes;
    this.revs = info.page_revs;
    this.journal = { can_undo: info.can_undo, can_redo: info.can_redo, undo_label: null, redo_label: null, dirty: false };
    this.internetBar = info.from_internet;
    this.scriptsBar = info.has_scripts && !info.scripts_enabled;
  }

  get name() {
    return this.info.name;
  }
  get path() {
    return this.info.path;
  }
  get count() {
    return this.sizes.length;
  }
  label(i: number) {
    return this.info.labels?.[i] ?? String(i + 1);
  }

  /** Sizes as shown (view rotation swaps width/height). */
  viewSizes(): [number, number][] {
    if (this.rotation % 180 === 0) return this.sizes;
    return this.sizes.map(([w, h]) => [h, w]);
  }

  applyChange(cs: ChangeSet, sizes?: [number, number][] | null, journal?: Journal) {
    if (sizes) this.sizes = sizes;
    this.revs = cs.page_revs;
    if (cs.pages) {
      for (const p of cs.pages) {
        this.text.delete(p);
        this.annots.delete(p);
        this.fields.delete(p);
        this.links.delete(p);
      }
    } else {
      this.text.clear();
      this.annots.clear();
      this.fields.clear();
      this.links.clear();
      if (this.page >= this.sizes.length) this.page = Math.max(0, this.sizes.length - 1);
    }
    if (journal) this.journal = journal;
    this.dirty = true;
    this.epoch++;
  }

  cached<T>(map: Map<number, Cached<T>>, page: number): T | undefined {
    const c = map.get(page);
    return c && c.rev === this.revs[page] ? c.data : undefined;
  }

  go(page: number, y?: number, smooth = false) {
    const p = Math.max(0, Math.min(this.count - 1, page));
    this.scrollTo = { page: p, y, smooth, token: Math.random() };
  }

  pushHistory(page: number, y: number) {
    this.history.push({ page, y });
    if (this.history.length > 100) this.history.shift();
    this.future = [];
  }
}

export const tabs = $state({
  list: [] as DocTab[],
  /** -1 = Home */
  active: -1,
});

export function activeTab(): DocTab | null {
  return tabs.active >= 0 ? tabs.list[tabs.active] ?? null : null;
}
