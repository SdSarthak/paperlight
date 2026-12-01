<script lang="ts">
  import { api, type LinkInfo, type PageText, type Q8, type R4, type TLine, type TextStyle } from "../lib/ipc";
  import { ui, type DocTab } from "../lib/state.svelte";
  import { applyChanged, fail, showDialog, confirmDialog } from "../lib/actions.svelte";
  import { open as openNative } from "@tauri-apps/plugin-dialog";

  let { tab, page, scale, rot, inner }: { tab: DocTab; page: number; scale: number; rot: number; inner: HTMLDivElement } = $props();

  let text = $state<PageText | null>(null);
  let links = $state<LinkInfo[]>([]);
  $effect(() => {
    const rev = tab.revs[page];
    void tab.epoch;
    const c = tab.cached(tab.text, page);
    if (c) text = c;
    else
      api.pageText(tab.id, page).then((d) => {
        tab.text.set(page, { rev, data: d });
        text = d;
      }).catch(() => {});
    if (ui.tool === "link")
      api.links(tab.id, page).then((l) => (links = l)).catch(() => {});
  });

  interface Block {
    idx: number;
    lines: TLine[];
    rect: R4;
  }
  const blocks = $derived.by((): Block[] => {
    if (!text) return [];
    const map = new Map<number, TLine[]>();
    for (const l of text.lines) {
      if (!map.has(l.block)) map.set(l.block, []);
      map.get(l.block)!.push(l);
    }
    return [...map.entries()].map(([idx, lines]) => ({
      idx,
      lines,
      rect: [Math.min(...lines.map((l) => l.b[0])), Math.min(...lines.map((l) => l.b[1])), Math.max(...lines.map((l) => l.b[2])), Math.max(...lines.map((l) => l.b[3]))] as R4,
    }));
  });

  function toPt(cx: number, cy: number): [number, number] {
    const r = inner.getBoundingClientRect();
    const dx = cx - (r.left + r.width / 2);
    const dy = cy - (r.top + r.height / 2);
    const a = (-rot * Math.PI) / 180;
    return [((dx * Math.cos(a) - dy * Math.sin(a)) + inner.offsetWidth / 2) / scale, ((dx * Math.sin(a) + dy * Math.cos(a)) + inner.offsetHeight / 2) / scale];
  }

  // ---------- edit text ----------
  let editing = $state<{ block?: Block; rect: R4; text: string; style: TextStyle; quads: Q8[] } | null>(null);
  let editorEl = $state<HTMLTextAreaElement | null>(null);

  function familyCss(st: TextStyle) {
    if (st.mono) return "Consolas, 'Courier New', monospace";
    if (st.serif) return "'Times New Roman', Times, serif";
    return `'${st.font}', Arial, Helvetica, sans-serif`;
  }

  function startEdit(b: Block) {
    const l0 = b.lines[0];
    // one box per line: covers every glyph of the line (per-character boxes can be degenerate)
    const quads: Q8[] = b.lines
      .map((l) => l.b)
      .filter(([x0, y0, x1, y1]) => x1 - x0 > 0.5 && y1 - y0 > 0.5)
      .map(([x0, y0, x1, y1]) => [x0, y0, x1, y0, x0, y1, x1, y1] as Q8);
    editing = {
      block: b,
      rect: b.rect,
      text: b.lines.map((l) => l.t).join("\n"),
      quads,
      style: { font: l0.font || "Helvetica", size: l0.size || 11, color: l0.color, bold: l0.bold, italic: l0.italic, serif: l0.serif, mono: l0.mono, align: 0 },
    };
    setTimeout(() => editorEl?.focus(), 0);
  }

  async function commitEdit() {
    const e = editing;
    editing = null;
    if (!e) return;
    try {
      if (e.block) {
        const original = e.block.lines.map((l) => l.t).join("\n");
        if (original === e.text) return;
        const r = await api.editText(tab.id, page, { quads: e.quads, rect: e.rect, text: e.text, style: e.style });
        const shrunk = applyChanged(tab, r);
        if (shrunk) {
          const { toast } = await import("../lib/state.svelte");
          toast("info", "The new text was slightly smaller to fit the space.");
        }
      } else if (e.text.trim()) {
        const lines = e.text.split("\n");
        const w = Math.max(...lines.map((l) => l.length)) * e.style.size * 0.55 + 10;
        const rect: R4 = [e.rect[0], e.rect[1], Math.max(e.rect[2], e.rect[0] + w), e.rect[1] + lines.length * e.style.size * 1.3 + 4];
        applyChanged(tab, await api.addText(tab.id, page, rect, e.text, e.style));
      }
    } catch (err) {
      fail(err);
    }
  }

  // ---------- clicks / drags for the other tools ----------
  let start = $state<[number, number] | null>(null);
  let cur = $state<[number, number] | null>(null);

  function onDown(e: PointerEvent) {
    if (e.button !== 0 || editing) return;
    const t = ui.tool;
    if (t === "edit-text" || t === "edit-image" || t === "select") return;
    e.preventDefault();
    try { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); } catch {}
    start = toPt(e.clientX, e.clientY);
    cur = start;
  }
  function onMove(e: PointerEvent) {
    if (start) cur = toPt(e.clientX, e.clientY);
  }
  async function onUp(e: PointerEvent) {
    if (!start) return;
    const a = start;
    const b = toPt(e.clientX, e.clientY);
    start = null;
    cur = null;
    const small = Math.hypot(b[0] - a[0], b[1] - a[1]) < 4;
    const rect: R4 = [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[0], b[0]), Math.max(a[1], b[1])];
    try {
      switch (ui.tool) {
        case "add-text":
          editing = {
            rect: small ? [a[0], a[1], a[0] + 200, a[1] + ui.fontSize * 1.4] : rect,
            text: "",
            quads: [],
            style: { font: ui.font, size: ui.fontSize, color: ui.textColor, align: 0 },
          };
          setTimeout(() => editorEl?.focus(), 0);
          break;
        case "add-image": {
          const img = ui.pendingImage;
          if (!img) {
            ui.tool = "select";
            break;
          }
          const w = small ? Math.min(240, img.w * 0.75) : rect[2] - rect[0];
          const h = small ? (w * img.h) / img.w : rect[3] - rect[1];
          applyChanged(tab, await api.addImage(tab.id, page, [a[0], a[1], a[0] + w, a[1] + h], { path: img.path }));
          ui.pendingImage = null;
          ui.tool = "edit-image";
          break;
        }
        case "link": {
          if (small) break;
          const target = await showDialog<{ uri: string | null; page: number | null }>("link", { tab });
          if (target) applyChanged(tab, await api.addLink(tab.id, page, rect, target.uri, target.page));
          links = await api.links(tab.id, page);
          break;
        }
        case "crop": {
          if (small) break;
          const choice = await showDialog<"page" | "all">("crop", { tab });
          if (!choice) break;
          const pages = choice === "all" ? [...Array(tab.count).keys()] : [page];
          applyChanged(tab, await api.pagesCrop(tab.id, pages, rect));
          break;
        }
      }
    } catch (err) {
      fail(err);
    }
  }

  async function imageAction(r: R4, action: "delete" | "replace") {
    try {
      if (action === "delete") {
        const ok = await confirmDialog({ title: "Delete image?", message: "The image is removed from the page content.", ok: "Delete", danger: true });
        if (ok !== "ok") return;
        applyChanged(tab, await api.deleteImage(tab.id, page, r));
      } else {
        const p = await openNative({ multiple: false, filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff"] }] });
        if (!p || Array.isArray(p)) return;
        applyChanged(tab, await api.deleteImage(tab.id, page, r));
        applyChanged(tab, await api.addImage(tab.id, page, r, { path: p }));
      }
    } catch (err) {
      fail(err);
    }
  }

  async function removeLink(l: LinkInfo) {
    try {
      applyChanged(tab, await api.removeLinks(tab.id, page, l.rect));
      links = await api.links(tab.id, page);
    } catch (e) {
      fail(e);
    }
  }

  const s = (v: number) => v * scale;
</script>

<div
  class="edit-layer"
  class:capture={["add-text", "add-image", "link", "crop"].includes(ui.tool)}
  onpointerdown={onDown}
  onpointermove={onMove}
  onpointerup={onUp}
  role="presentation"
  data-testid="edit-layer"
>
  {#if ui.tool === "edit-text" && !editing}
    {#each blocks as b (b.idx)}
      <button
        class="blk"
        style:left="{s(b.rect[0]) - 2}px"
        style:top="{s(b.rect[1]) - 2}px"
        style:width="{s(b.rect[2] - b.rect[0]) + 4}px"
        style:height="{s(b.rect[3] - b.rect[1]) + 4}px"
        onclick={() => startEdit(b)}
        title="Click to edit this text"
        data-testid="edit-block"
      ></button>
    {/each}
  {/if}

  {#if ui.tool === "edit-image" && text}
    {#each text.images as r}
      <div class="img" style:left="{s(r[0])}px" style:top="{s(r[1])}px" style:width="{s(r[2] - r[0])}px" style:height="{s(r[3] - r[1])}px" data-testid="edit-image">
        <div class="img-actions">
          <button class="btn sm" onclick={() => imageAction(r, "replace")}>Replace</button>
          <button class="btn sm danger" onclick={() => imageAction(r, "delete")} data-testid="image-delete">Delete</button>
        </div>
      </div>
    {/each}
  {/if}

  {#if ui.tool === "link"}
    {#each links as l}
      <div class="lnk" style:left="{s(l.rect[0])}px" style:top="{s(l.rect[1])}px" style:width="{s(l.rect[2] - l.rect[0])}px" style:height="{s(l.rect[3] - l.rect[1])}px" title={l.uri ?? `Page ${(l.page ?? 0) + 1}`}>
        <button class="x" onclick={(e) => { e.stopPropagation(); removeLink(l); }} onpointerdown={(e) => e.stopPropagation()} title="Remove link" data-testid="link-remove">×</button>
      </div>
    {/each}
  {/if}

  {#if start && cur}
    <div
      class="drag-rect"
      class:crop={ui.tool === "crop"}
      style:left="{s(Math.min(start[0], cur[0]))}px"
      style:top="{s(Math.min(start[1], cur[1]))}px"
      style:width="{s(Math.abs(cur[0] - start[0]))}px"
      style:height="{s(Math.abs(cur[1] - start[1]))}px"
    ></div>
  {/if}

  {#if editing}
    <textarea
      bind:this={editorEl}
      class="txt"
      style:left="{s(editing.rect[0]) - 3}px"
      style:top="{s(editing.rect[1]) - 3}px"
      style:min-width="{Math.max(60, s(editing.rect[2] - editing.rect[0]) + 10)}px"
      style:min-height="{s(editing.rect[3] - editing.rect[1]) + 8}px"
      style:font-size="{editing.style.size * scale}px"
      style:font-family={familyCss(editing.style)}
      style:font-weight={editing.style.bold ? 700 : 400}
      style:font-style={editing.style.italic ? "italic" : "normal"}
      style:color={editing.style.color}
      bind:value={editing.text}
      onpointerdown={(e) => e.stopPropagation()}
      onblur={commitEdit}
      onkeydown={(e) => {
        if (e.key === "Escape") editing = null;
        if (e.key === "Enter" && e.ctrlKey) (e.target as HTMLTextAreaElement).blur();
      }}
      data-testid="text-editor"
    ></textarea>
  {/if}
</div>

<style>
  .edit-layer {
    position: absolute;
    inset: 0;
  }
  .edit-layer.capture {
    cursor: crosshair;
  }
  .blk {
    position: absolute;
    border: 1px solid transparent;
    background: transparent;
    border-radius: 2px;
    cursor: text;
    padding: 0;
  }
  .blk:hover {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .img {
    position: absolute;
    outline: 1px dashed var(--accent);
  }
  .img-actions {
    position: absolute;
    top: 4px;
    right: 4px;
    display: none;
    gap: 4px;
    background: var(--overlay);
    border-radius: var(--radius);
    padding: 2px;
    box-shadow: var(--pop-shadow);
  }
  .img:hover .img-actions {
    display: flex;
  }
  .lnk {
    position: absolute;
    outline: 1px solid var(--accent);
    background: var(--accent-soft);
  }
  .x {
    position: absolute;
    top: -9px;
    right: -9px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 0;
    background: var(--danger);
    color: #fff;
    font-size: 12px;
    line-height: 18px;
    padding: 0;
  }
  .drag-rect {
    position: absolute;
    border: 1px dashed var(--accent);
    background: var(--accent-soft);
    pointer-events: none;
  }
  .drag-rect.crop {
    box-shadow: 0 0 0 9999px rgba(0, 0, 0, 0.35);
  }
  .txt {
    position: absolute;
    z-index: 30;
    padding: 2px;
    border: 1.5px solid var(--accent);
    border-radius: 2px;
    background: #fff;
    line-height: 1.18;
    outline: none;
    resize: both;
    user-select: text;
    white-space: pre;
  }
</style>
