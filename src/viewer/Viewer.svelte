<script lang="ts">
  import { onMount, untrack } from "svelte";
  import PageView from "./PageView.svelte";
  import { ui, app, type DocTab } from "../lib/state.svelte";
  import { api } from "../lib/ipc";
  import { layoutPages, visibleRange, currentPage, fitWidth, fitPage, roundScale, PT_TO_CSS, PAD, type Layout } from "../lib/layout";
  import * as A from "../lib/actions.svelte";

  let { tab }: { tab: DocTab } = $props();

  let scroller: HTMLDivElement;
  let vw = $state(0);
  let vh = $state(0);
  let scrollTop = $state(0);
  let scrollLeft = $state(0);
  const dpr = $state({ v: window.devicePixelRatio || 1 });

  const sizes = $derived(tab.viewSizes());
  const scale = $derived.by(() => {
    if (!vw) return 1;
    const ref = sizes[tab.page] ?? sizes[0] ?? [612, 792];
    if (tab.zoomMode === "fit-width") return fitWidth(vw, ref[0], tab.layout);
    if (tab.zoomMode === "fit-page") return fitPage(vw, vh, ref[0], ref[1], tab.layout);
    return tab.scale;
  });

  // Tiles follow the zoom with a short delay; until then the old tiles are scaled with CSS.
  let renderScale = $state(0);
  let rsTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const s = scale;
    if (!renderScale) {
      renderScale = s;
      return;
    }
    clearTimeout(rsTimer);
    rsTimer = setTimeout(() => (renderScale = s), 160);
  });

  const single = $derived(tab.layout === "single");
  const layout: Layout = $derived.by(() => {
    if (!single) return layoutPages(sizes, scale, tab.layout, vw);
    // Single page mode: only the current page, centred.
    const p = Math.min(tab.page, sizes.length - 1);
    const l = layoutPages([sizes[p]], scale, "continuous", vw);
    const placed = l.pages[0];
    const pages = sizes.map((_, i) => (i === p ? { ...placed, page: p } : { page: i, x: 0, y: -1e9, w: 0, h: 0 }));
    const height = Math.max(l.height, vh);
    if (placed.h + 2 * PAD < vh) placed.y = (vh - placed.h) / 2;
    return { pages, width: l.width, height, spreads: [[p]] };
  });

  const range = $derived.by((): [number, number] => {
    if (single) return [tab.page, tab.page];
    return visibleRange(layout.pages, scrollTop - 200, scrollTop + vh + 200);
  });

  // ---- keep the renderer informed of what is on screen ----
  let vpTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const [a, b] = range;
    clearTimeout(vpTimer);
    vpTimer = setTimeout(() => api.setViewport(tab.id, Math.max(0, a), Math.max(0, b)).catch(() => {}), 60);
  });

  // ---- current page from scroll position ----
  let programmatic = false;
  function onScroll() {
    scrollTop = scroller.scrollTop;
    scrollLeft = scroller.scrollLeft;
    if (single || programmatic) return;
    const p = currentPage(layout.pages, scrollTop, vh);
    if (p !== tab.page) tab.page = p;
    const pl = layout.pages[p];
    if (pl) tab.offset = Math.max(0, Math.min(1, (scrollTop - pl.y) / pl.h));
  }

  /** false when the jump cannot land yet (page not laid out, or the scroll area not grown to the
   *  document's height in the DOM yet), so the caller tries again next frame. */
  function scrollToPage(page: number, yPt?: number, xPt?: number, smooth = false): boolean {
    if (single) {
      tab.page = page;
      scroller.scrollTop = 0;
      return true;
    }
    const pl = layout.pages[page];
    if (!pl) return false;
    if (scroller.scrollHeight + 1 < layout.height) return false;
    const top = pl.y - PAD / 2 + (yPt !== undefined ? yPt * scale : 0);
    programmatic = true;
    scroller.scrollTo({ top, left: xPt !== undefined ? pl.x + xPt * scale - vw / 3 : scroller.scrollLeft, behavior: smooth ? "smooth" : "auto" });
    scrollTop = scroller.scrollTop;
    tab.page = page;
    setTimeout(() => (programmatic = false), smooth ? 400 : 30);
    return true;
  }

  $effect(() => {
    const req = tab.scrollTo;
    if (!req || !vw) return;
    untrack(() => {
      tab.scrollTo = null;
      // Wait for the layout (and the DOM's scroll height) to reflect the document and any
      // zoom/layout change: right after opening a long file the jump would otherwise be lost.
      let frames = 0;
      const attempt = () => {
        if (tab.scrollTo) return; // a newer jump replaced this one
        if (!scrollToPage(req.page, req.y, req.x, req.smooth) && ++frames < 60) requestAnimationFrame(attempt);
      };
      requestAnimationFrame(attempt);
    });
  });

  // ---- keep the same spot under the eye when the zoom changes ----
  let lastScale = 0;
  let zoomAnchor: { page: number; fx: number; fy: number; vx: number; vy: number } | null = null;
  $effect(() => {
    const s = scale;
    const l = layout;
    untrack(() => {
      if (!lastScale || !scroller) {
        lastScale = s;
        return;
      }
      if (s !== lastScale && !single) {
        const a = zoomAnchor;
        if (a && l.pages[a.page]) {
          const pl = l.pages[a.page];
          scroller.scrollTop = pl.y + a.fy * pl.h - a.vy;
          scroller.scrollLeft = pl.x + a.fx * pl.w - a.vx;
        } else {
          const pl = l.pages[tab.page];
          if (pl) scroller.scrollTop = pl.y + tab.offset * pl.h;
        }
        scrollTop = scroller.scrollTop;
      }
      zoomAnchor = null;
      lastScale = s;
    });
  });

  function anchorAt(clientX: number, clientY: number) {
    const r = scroller.getBoundingClientRect();
    const vx = clientX - r.left;
    const vy = clientY - r.top;
    const y = scroller.scrollTop + vy;
    const x = scroller.scrollLeft + vx;
    const p = Math.max(0, layout.pages.findIndex((pl) => pl.y + pl.h >= y));
    const pl = layout.pages[p];
    if (!pl) return;
    zoomAnchor = { page: p, fx: (x - pl.x) / Math.max(1, pl.w), fy: (y - pl.y) / Math.max(1, pl.h), vx, vy };
  }

  function onWheel(e: WheelEvent) {
    if (e.ctrlKey) {
      e.preventDefault();
      anchorAt(e.clientX, e.clientY);
      const cur = scale / PT_TO_CSS;
      const factor = Math.exp(-e.deltaY * (e.deltaMode === 1 ? 0.05 : 0.0022));
      A.setZoom(tab, Math.round(cur * factor * 1000) / 10);
      return;
    }
    if (single) {
      const atBottom = scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 2;
      const atTop = scroller.scrollTop <= 0;
      if (e.deltaY > 0 && atBottom && tab.page < tab.count - 1) {
        e.preventDefault();
        tab.page++;
      } else if (e.deltaY < 0 && atTop && tab.page > 0) {
        e.preventDefault();
        tab.page--;
      }
    }
  }

  // ---- hand tool + marquee zoom ----
  let drag = $state<{ x: number; y: number; st: number; sl: number } | null>(null);
  let marquee = $state<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
  let spaceHeld = $state(false);
  const handActive = $derived(ui.tool === "hand" || spaceHeld);

  function onPointerDown(e: PointerEvent) {
    if (e.button === 1 || (e.button === 0 && handActive)) {
      e.preventDefault();
      drag = { x: e.clientX, y: e.clientY, st: scroller.scrollTop, sl: scroller.scrollLeft };
      try { scroller.setPointerCapture(e.pointerId); } catch {}
    } else if (e.button === 0 && ui.tool === "marquee") {
      e.preventDefault();
      const r = scroller.getBoundingClientRect();
      const x = e.clientX - r.left + scroller.scrollLeft;
      const y = e.clientY - r.top + scroller.scrollTop;
      marquee = { x0: x, y0: y, x1: x, y1: y };
      try { scroller.setPointerCapture(e.pointerId); } catch {}
    }
  }
  function onPointerMove(e: PointerEvent) {
    if (drag) {
      scroller.scrollTop = drag.st - (e.clientY - drag.y);
      scroller.scrollLeft = drag.sl - (e.clientX - drag.x);
    } else if (marquee) {
      const r = scroller.getBoundingClientRect();
      marquee.x1 = e.clientX - r.left + scroller.scrollLeft;
      marquee.y1 = e.clientY - r.top + scroller.scrollTop;
    }
  }
  function onPointerUp(e: PointerEvent) {
    drag = null;
    if (marquee) {
      const m = marquee;
      marquee = null;
      const w = Math.abs(m.x1 - m.x0);
      const h = Math.abs(m.y1 - m.y0);
      const r = scroller.getBoundingClientRect();
      if (w < 8 || h < 8) {
        anchorAt(e.clientX, e.clientY);
        A.zoomStep(1);
        return;
      }
      const factor = Math.min(vw / w, vh / h) * 0.95;
      const cx = (m.x0 + m.x1) / 2;
      const cy = (m.y0 + m.y1) / 2;
      const p = Math.max(0, layout.pages.findIndex((pl) => pl.y + pl.h >= cy));
      const pl = layout.pages[p];
      if (!pl) return;
      zoomAnchor = { page: p, fx: (cx - pl.x) / pl.w, fy: (cy - pl.y) / pl.h, vx: vw / 2, vy: vh / 2 };
      A.setZoom(tab, (scale * factor * 100) / PT_TO_CSS);
      void r;
    }
  }

  onMount(() => {
    // Applied on the next frame: a new size can change the fit zoom, the page heights and so the
    // scrollbar, which would resize the scroller again inside the same frame (a ResizeObserver loop).
    let raf = 0;
    const ro = new ResizeObserver(() => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => {
        if (!scroller) return; // closed meanwhile
        vw = scroller.clientWidth;
        vh = scroller.clientHeight;
      });
    });
    ro.observe(scroller);
    vw = scroller.clientWidth;
    vh = scroller.clientHeight;
    // restore the reading position
    requestAnimationFrame(() => {
      const pl = layout.pages[tab.page];
      if (pl && !single) {
        scroller.scrollTop = pl.y + tab.offset * pl.h - (tab.offset ? 0 : PAD / 2);
        scrollTop = scroller.scrollTop;
      }
    });
    const mq = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    const onDpr = () => (dpr.v = window.devicePixelRatio || 1);
    mq.addEventListener("change", onDpr);
    const kd = (e: KeyboardEvent) => {
      if (e.code === "Space" && !(e.target as HTMLElement).closest("input,textarea,[contenteditable=true]")) {
        if (!spaceHeld) spaceHeld = true;
        if (e.target === document.body) e.preventDefault();
      }
    };
    const ku = (e: KeyboardEvent) => {
      if (e.code === "Space") spaceHeld = false;
    };
    window.addEventListener("keydown", kd);
    window.addEventListener("keyup", ku);
    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
      mq.removeEventListener("change", onDpr);
      window.removeEventListener("keydown", kd);
      window.removeEventListener("keyup", ku);
      A.persistView(tab);
    };
  });

  const visiblePages = $derived.by(() => {
    const [a, b] = range;
    const out: number[] = [];
    for (let i = Math.max(0, a); i <= Math.min(tab.count - 1, b); i++) out.push(i);
    return out;
  });
</script>

<div
  class="viewer-scroll"
  class:hand={handActive}
  class:dragging={!!drag}
  class:marquee={ui.tool === "marquee"}
  bind:this={scroller}
  onscroll={onScroll}
  onwheel={onWheel}
  onpointerdown={onPointerDown}
  onpointermove={onPointerMove}
  onpointerup={onPointerUp}
  tabindex="-1"
  data-testid="viewer"
>
  <div class="content" style:width="{layout.width}px" style:height="{layout.height}px">
    {#if vw && renderScale}
      {#each visiblePages as p (p)}
        {@const pl = layout.pages[p]}
        {#if pl && pl.w > 0}
          <PageView {tab} page={p} placed={pl} {scale} {renderScale} dpr={dpr.v} viewTop={scrollTop} viewBottom={scrollTop + vh} viewLeft={scrollLeft} viewRight={scrollLeft + vw} />
        {/if}
      {/each}
    {/if}
    {#if marquee}
      <div
        class="marquee-box"
        style:left="{Math.min(marquee.x0, marquee.x1)}px"
        style:top="{Math.min(marquee.y0, marquee.y1)}px"
        style:width="{Math.abs(marquee.x1 - marquee.x0)}px"
        style:height="{Math.abs(marquee.y1 - marquee.y0)}px"
      ></div>
    {/if}
  </div>
  {#if !app.testMode}<span class="sr-only">{roundScale(scale)}</span>{/if}
</div>

<style>
  .viewer-scroll {
    position: absolute;
    inset: 0;
    overflow: auto;
    outline: none;
    background: var(--canvas);
  }
  .viewer-scroll.hand {
    cursor: grab;
  }
  .viewer-scroll.dragging {
    cursor: grabbing;
  }
  .viewer-scroll.marquee {
    cursor: zoom-in;
  }
  .content {
    position: relative;
    margin: 0 auto;
  }
  .marquee-box {
    position: absolute;
    border: 1px dashed var(--accent);
    background: var(--accent-soft);
    pointer-events: none;
  }
</style>
