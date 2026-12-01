<script lang="ts" module>
  // shared canvas for measuring text widths
  let ctx: CanvasRenderingContext2D | null = null;
  export function measure(text: string, px: number) {
    if (!ctx) ctx = document.createElement("canvas").getContext("2d");
    if (!ctx) return text.length * px * 0.5;
    ctx.font = `${px}px sans-serif`;
    return ctx.measureText(text).width;
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { api, type PageText, type Q8, type TLine } from "../lib/ipc";
  import { ui, type DocTab } from "../lib/state.svelte";
  import { run, fail } from "../lib/actions.svelte";

  let { tab, page, scale }: { tab: DocTab; page: number; scale: number } = $props();
  let data = $state<PageText | null>(null);
  let layer: HTMLDivElement;

  $effect(() => {
    const rev = tab.revs[page];
    void tab.epoch;
    const c = tab.cached(tab.text, page);
    if (c) {
      data = c;
      return;
    }
    let live = true;
    api
      .pageText(tab.id, page)
      .then((d) => {
        tab.text.set(page, { rev, data: d });
        if (live) data = d;
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  });

  function lineStyle(l: TLine) {
    const [x0, y0, x1, y1] = l.b;
    const vertical = Math.abs(l.dir[1]) > 0.5 && Math.abs(l.dir[0]) < 0.5;
    const h = (vertical ? x1 - x0 : y1 - y0) * scale;
    const w = (vertical ? y1 - y0 : x1 - x0) * scale;
    const fs = Math.max(1, h * 0.86);
    const natural = measure(l.t, fs);
    const sx = natural > 0 ? w / natural : 1;
    const angle = Math.atan2(l.dir[1], l.dir[0]);
    const t = `${angle ? `rotate(${angle}rad) ` : ""}scaleX(${sx})`;
    return `left:${x0 * scale}px;top:${y0 * scale}px;font-size:${fs}px;line-height:${h}px;height:${h}px;transform:${t}`;
  }

  /** Quads (one per line) covering the current selection inside this page. */
  export function selectionQuads(): Q8[] {
    const sel = window.getSelection();
    if (!sel || sel.isCollapsed || !data) return [];
    const r = sel.getRangeAt(0);
    const out: Q8[] = [];
    const spans = layer.querySelectorAll<HTMLSpanElement>("span.tl");
    spans.forEach((span) => {
      if (!r.intersectsNode(span)) return;
      const li = Number(span.dataset.line);
      const l = data!.lines[li];
      const node = span.firstChild;
      const len = l.t.length;
      let a = 0;
      let b = len;
      if (node && r.startContainer === node) a = r.startOffset;
      if (node && r.endContainer === node) b = r.endOffset;
      if (r.startContainer === span) a = 0;
      if (r.endContainer === span) b = r.endOffset > 0 ? len : 0;
      // chars are UTF-16 indices in the DOM; lines are built from chars, map by Array.from
      const chars = Array.from(l.t);
      const toCp = (u16: number) => Array.from(l.t.slice(0, u16)).length;
      a = toCp(a);
      b = toCp(b);
      while (a < b && chars[a] === " ") a++;
      while (b > a && chars[b - 1] === " ") b--;
      if (b <= a) return;
      let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
      for (let k = a; k < b; k++) {
        const c = l.c.slice(k * 4, k * 4 + 4);
        if (c.length < 4) continue;
        x0 = Math.min(x0, c[0]);
        y0 = Math.min(y0, c[1]);
        x1 = Math.max(x1, c[2]);
        y1 = Math.max(y1, c[3]);
      }
      if (x1 > x0) out.push([x0, y0, x1, y0, x0, y1, x1, y1]);
    });
    return out;
  }

  const markupTools: Record<string, "highlight" | "underline" | "strikeout" | "squiggly"> = {
    highlight: "highlight",
    underline: "underline",
    strikeout: "strikeout",
    squiggly: "squiggly",
  };

  let popup = $state<{ x: number; y: number; quads: Q8[] } | null>(null);

  async function onMouseUp(e: MouseEvent) {
    // let the browser finish the selection
    await new Promise((r) => setTimeout(r, 0));
    const quads = selectionQuads();
    if (!quads.length) {
      popup = null;
      return;
    }
    const tool = ui.tool;
    if (markupTools[tool]) {
      window.getSelection()?.removeAllRanges();
      const subtype = markupTools[tool];
      const color = subtype === "highlight" ? ui.color : ui.strokeColor;
      await run(tab, () => api.annotCreate(tab.id, page, { type: "markup", subtype, quads, color, opacity: subtype === "highlight" ? Math.min(ui.opacity, 1) : 1 }));
    } else if (tool === "redact-text") {
      window.getSelection()?.removeAllRanges();
      await run(tab, () => api.annotCreate(tab.id, page, { type: "redact", quads }));
    } else if (tool === "select" && ui.mode !== "edit") {
      const r = layer.getBoundingClientRect();
      popup = { x: e.clientX - r.left, y: e.clientY - r.top + 12, quads };
    }
  }

  async function quick(subtype: "highlight" | "underline" | "strikeout") {
    if (!popup) return;
    const quads = popup.quads;
    popup = null;
    window.getSelection()?.removeAllRanges();
    await run(tab, () => api.annotCreate(tab.id, page, { type: "markup", subtype, quads, color: subtype === "highlight" ? ui.color : ui.strokeColor, opacity: 1 }));
  }
  async function copy() {
    const t = window.getSelection()?.toString() ?? "";
    popup = null;
    try {
      await navigator.clipboard.writeText(t);
    } catch (e) {
      fail(e);
    }
  }

  onMount(() => {
    const clear = (e: MouseEvent) => {
      if (popup && !(e.target as HTMLElement).closest(".sel-pop")) popup = null;
    };
    window.addEventListener("mousedown", clear);
    return () => window.removeEventListener("mousedown", clear);
  });

  const active = $derived(!(ui.tool === "hand"));
</script>

<div class="text-layer" class:active bind:this={layer} onmouseup={onMouseUp} role="presentation" data-testid="text-layer">
  {#if data}
    {#each data.lines as l, i}
      <span class="tl" data-line={i} style={lineStyle(l)}>{l.t}</span><br />
    {/each}
  {/if}
  {#if popup}
    <div class="sel-pop pop" style:left="{popup.x}px" style:top="{popup.y}px" style:position="absolute">
      <button class="btn sm" onclick={copy} data-testid="sel-copy">Copy</button>
      <button class="btn sm" onclick={() => quick("highlight")} data-testid="sel-highlight">Highlight</button>
      <button class="btn sm" onclick={() => quick("underline")}>Underline</button>
      <button class="btn sm" onclick={() => quick("strikeout")}>Strike</button>
    </div>
  {/if}
</div>

<style>
  .text-layer {
    position: absolute;
    inset: 0;
    line-height: 1;
    user-select: text;
    cursor: text;
    pointer-events: none;
    font-family: sans-serif;
  }
  .text-layer.active {
    pointer-events: auto;
  }
  .tl {
    position: absolute;
    white-space: pre;
    color: transparent;
    transform-origin: 0 0;
  }
  .tl::selection {
    background: var(--text-select);
    color: transparent;
  }
  br::selection {
    background: transparent;
  }
  .sel-pop {
    display: flex;
    gap: 2px;
    z-index: 20;
    animation: none;
    user-select: none;
  }
</style>
