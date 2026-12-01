// Page layout + zoom arithmetic. The fit-width formula must stay identical to
// `predicted_scale` in src-tauri/src/lib.rs so the pre-rendered startup tiles are reused.

export const PAD = 24; // px around pages
export const GAP = 12; // px between pages
export const PT_TO_CSS = 96 / 72; // 100% zoom = real size

export type LayoutMode = "continuous" | "single" | "two" | "cover";
export type ZoomMode = "fit-width" | "fit-page" | "custom";

export function roundScale(s: number) {
  return Math.round(s * 10000) / 10000;
}

/** CSS px per point for fit-width. */
export function fitWidth(viewerW: number, pageW: number, layout: LayoutMode) {
  const spread = layout === "two" || layout === "cover";
  const avail = viewerW - 2 * PAD - (spread ? GAP : 0);
  return roundScale(Math.min(avail / (pageW * (spread ? 2 : 1)), 8));
}

export function fitPage(viewerW: number, viewerH: number, pageW: number, pageH: number, layout: LayoutMode) {
  const spread = layout === "two" || layout === "cover";
  const w = fitWidth(viewerW, pageW, layout);
  const h = (viewerH - 2 * PAD) / pageH;
  return roundScale(Math.min(w, h, spread ? 8 : 8));
}

export function scaleM(cssScale: number, dpr: number) {
  return Math.round(cssScale * dpr * 1000);
}

export interface Placed {
  page: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Layout {
  pages: Placed[];
  width: number;
  height: number;
  /** spreads (for single/two modes, which show one spread at a time) */
  spreads: number[][];
}

/**
 * Place pages. Sizes are page-space points (rotation of the view applied by the caller by
 * swapping w/h for 90/270).
 */
export function layoutPages(sizes: [number, number][], scale: number, mode: LayoutMode, viewerW: number): Layout {
  const s = scale;
  const spreads: number[][] = [];
  if (mode === "two") {
    for (let i = 0; i < sizes.length; i += 2) spreads.push(i + 1 < sizes.length ? [i, i + 1] : [i]);
  } else if (mode === "cover") {
    if (sizes.length) spreads.push([0]);
    for (let i = 1; i < sizes.length; i += 2) spreads.push(i + 1 < sizes.length ? [i, i + 1] : [i]);
  } else {
    for (let i = 0; i < sizes.length; i++) spreads.push([i]);
  }
  const pages: Placed[] = new Array(sizes.length);
  let y = PAD;
  let maxW = 0;
  for (const sp of spreads) {
    const ws = sp.map((p) => sizes[p][0] * s);
    const hs = sp.map((p) => sizes[p][1] * s);
    const rowW = ws.reduce((a, b) => a + b, 0) + GAP * (sp.length - 1);
    maxW = Math.max(maxW, rowW);
    const rowH = Math.max(...hs);
    let x = Math.max(PAD, (viewerW - rowW) / 2);
    // a lone cover/last page on the right half of a spread layout
    if (mode === "cover" && sp.length === 1 && sp[0] === 0) x = Math.max(PAD, viewerW / 2 + GAP / 2);
    sp.forEach((p, k) => {
      pages[p] = { page: p, x, y: y + (rowH - hs[k]) / 2, w: ws[k], h: hs[k] };
      x += ws[k] + GAP;
    });
    y += rowH + GAP;
  }
  const width = Math.max(viewerW, maxW + 2 * PAD);
  return { pages, width, height: y - GAP + PAD, spreads };
}

/** First/last page whose box intersects [top, bottom]. Pages are sorted by y. */
export function visibleRange(pages: Placed[], top: number, bottom: number): [number, number] {
  if (!pages.length) return [0, -1];
  let lo = 0;
  let hi = pages.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (pages[mid].y + pages[mid].h < top) lo = mid + 1;
    else hi = mid;
  }
  let first = lo;
  // spreads: step back to include the left page of the same row
  while (first > 0 && pages[first - 1].y + pages[first - 1].h >= top) first--;
  let last = first;
  while (last + 1 < pages.length && pages[last + 1].y <= bottom) last++;
  return [first, last];
}

/** The page that owns most of the viewport's upper half (the "current page"). */
export function currentPage(pages: Placed[], top: number, height: number): number {
  const probe = top + Math.min(height * 0.35, 260);
  let best = 0;
  for (let i = 0; i < pages.length; i++) {
    const p = pages[i];
    if (p.y <= probe) best = i;
    else break;
  }
  return best;
}

/** Parse "1-3, 5, 8-" style ranges (1-based, inclusive) into 0-based page indices. */
export function parseRanges(input: string, count: number): number[] | null {
  const out: number[] = [];
  const s = input.trim();
  if (!s) return null;
  for (const part of s.split(/[,;]+/)) {
    const p = part.trim();
    if (!p) continue;
    const m = p.match(/^(\d*)\s*-\s*(\d*)$/);
    if (m) {
      const a = m[1] ? parseInt(m[1], 10) : 1;
      const b = m[2] ? parseInt(m[2], 10) : count;
      if (a < 1 || b > count || a > b) return null;
      for (let i = a; i <= b; i++) out.push(i - 1);
    } else if (/^\d+$/.test(p)) {
      const n = parseInt(p, 10);
      if (n < 1 || n > count) return null;
      out.push(n - 1);
    } else return null;
  }
  return out;
}

export function formatBytes(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / 1048576).toFixed(1)} MB`;
  return `${(n / 1073741824).toFixed(2)} GB`;
}
