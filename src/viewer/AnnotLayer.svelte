<script lang="ts">
  import { onMount } from "svelte";
  import { api, type AnnotInfo, type NewAnnot, type R4 } from "../lib/ipc";
  import { ui, type DocTab } from "../lib/state.svelte";
  import { applyChanged, fail, showDialog } from "../lib/actions.svelte";

  let { tab, page, scale, rot, inner }: { tab: DocTab; page: number; scale: number; rot: number; inner: HTMLDivElement } = $props();

  let annots = $state<AnnotInfo[]>([]);
  $effect(() => {
    const rev = tab.revs[page];
    void tab.epoch;
    const c = tab.cached(tab.annots, page);
    if (c) {
      annots = c;
      return;
    }
    let live = true;
    api
      .annotsPage(tab.id, page)
      .then((d) => {
        tab.annots.set(page, { rev, data: d });
        if (live) annots = d;
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  });

  const MARKUP = new Set(["Highlight", "Underline", "StrikeOut", "Squiggly"]);
  const RESIZABLE = new Set(["Square", "Circle", "FreeText", "Stamp"]);
  const DRAW_TOOLS = new Set(["note", "freetext", "pen", "eraser", "rect", "ellipse", "line", "arrow", "polygon", "stamp", "image-stamp", "fill-text", "check", "cross", "dot", "date", "signature", "initials", "redact-area"]);
  const drawing = $derived(DRAW_TOOLS.has(ui.tool));
  const selecting = $derived(ui.tool === "select");

  function toPt(cx: number, cy: number): [number, number] {
    const r = inner.getBoundingClientRect();
    const mx = r.left + r.width / 2;
    const my = r.top + r.height / 2;
    const dx = cx - mx;
    const dy = cy - my;
    const a = (-rot * Math.PI) / 180;
    const ux = dx * Math.cos(a) - dy * Math.sin(a);
    const uy = dx * Math.sin(a) + dy * Math.cos(a);
    return [(ux + inner.offsetWidth / 2) / scale, (uy + inner.offsetHeight / 2) / scale];
  }

  async function create(spec: NewAnnot): Promise<AnnotInfo | undefined> {
    try {
      const r = await api.annotCreate(tab.id, page, spec);
      return applyChanged(tab, r);
    } catch (e) {
      fail(e);
    }
  }

  // ---------- drawing ----------
  let points = $state<[number, number][]>([]);
  let start = $state<[number, number] | null>(null);
  let cur = $state<[number, number] | null>(null);
  let poly = $state<[number, number][]>([]);
  let editor = $state<{ rect: R4; text: string; kind: "freetext" | "fill-text" | "note"; id?: number } | null>(null);

  function rectOf(a: [number, number], b: [number, number]): R4 {
    return [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[0], b[0]), Math.max(a[1], b[1])];
  }

  function simplify(pts: [number, number][], eps = 0.6): [number, number][] {
    if (pts.length < 3) return pts;
    const [a, b] = [pts[0], pts[pts.length - 1]];
    let idx = -1;
    let dmax = 0;
    for (let i = 1; i < pts.length - 1; i++) {
      const p = pts[i];
      const num = Math.abs((b[1] - a[1]) * p[0] - (b[0] - a[0]) * p[1] + b[0] * a[1] - b[1] * a[0]);
      const den = Math.hypot(b[1] - a[1], b[0] - a[0]) || 1;
      const d = num / den;
      if (d > dmax) {
        dmax = d;
        idx = i;
      }
    }
    if (dmax > eps) return [...simplify(pts.slice(0, idx + 1), eps).slice(0, -1), ...simplify(pts.slice(idx), eps)];
    return [a, b];
  }

  function onDown(e: PointerEvent) {
    if (!drawing || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const p = toPt(e.clientX, e.clientY);
    const t = ui.tool;
    if (t === "polygon") {
      poly = [...poly, p];
      return;
    }
    if (t === "eraser") {
      // click, or hold and drag across strokes to remove each one you pass over
      erasing = true;
      lastErase = p;
      try { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); } catch {}
      erase(p);
      return;
    }
    try { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); } catch {}
    start = p;
    cur = p;
    points = [p];
  }

  function onMove(e: PointerEvent) {
    const p = toPt(e.clientX, e.clientY);
    if (erasing) {
      const from = lastErase ?? p;
      lastErase = p;
      erase(from, p);
      return;
    }
    if (ui.tool === "polygon" && poly.length) cur = p;
    if (!start) return;
    cur = p;
    if (ui.tool === "pen") points = [...points, p];
  }

  async function onUp(e: PointerEvent) {
    if (erasing) {
      erasing = false;
      lastErase = null;
      return;
    }
    if (!start) return;
    const a = start;
    const b = toPt(e.clientX, e.clientY);
    start = null;
    cur = null;
    const t = ui.tool;
    const small = Math.hypot(b[0] - a[0], b[1] - a[1]) < 3;
    const rect = rectOf(a, b);
    const op = ui.opacity;
    switch (t) {
      case "pen": {
        const pts = simplify(points);
        points = [];
        if (pts.length >= 2) await create({ type: "ink", strokes: [pts], color: ui.strokeColor, width: ui.width, opacity: op });
        break;
      }
      case "rect":
      case "ellipse":
        if (!small) await create({ type: "shape", shape: t === "rect" ? "rect" : "ellipse", rect, color: ui.strokeColor, width: ui.width, opacity: op });
        break;
      case "line":
      case "arrow":
        if (!small) await create({ type: "line", a, b, color: ui.strokeColor, width: ui.width, opacity: op, arrow_end: t === "arrow" });
        break;
      case "redact-area":
        if (!small) await create({ type: "redact", rect });
        break;
      case "note": {
        const made = await create({ type: "note", at: a, text: "", color: ui.color });
        if (made) {
          tab.selected = { page, id: made.id };
          editor = { rect: [a[0] + 22, a[1], a[0] + 222, a[1] + 90], text: "", kind: "note", id: made.id };
        }
        break;
      }
      case "freetext":
      case "fill-text": {
        const r: R4 = small ? [a[0], a[1], a[0] + 180, a[1] + ui.fontSize * 1.6] : rect;
        editor = { rect: r, text: "", kind: t };
        break;
      }
      case "date": {
        const text = new Date().toLocaleDateString();
        await create({ type: "free_text", rect: [a[0], a[1], a[0] + text.length * ui.fontSize * 0.6 + 6, a[1] + ui.fontSize * 1.5], text, color: ui.textColor, size: ui.fontSize, font: ui.font });
        break;
      }
      case "check":
      case "cross": {
        const s = ui.fontSize * 1.2;
        const [x, y] = a;
        const strokes: [number, number][][] =
          t === "check"
            ? [[[x, y + s * 0.55], [x + s * 0.38, y + s * 0.9], [x + s, y + s * 0.1]]]
            : [[[x, y], [x + s, y + s]], [[x + s, y], [x, y + s]]];
        await create({ type: "ink", strokes, color: ui.textColor, width: Math.max(1.2, s / 9), opacity: 1 });
        break;
      }
      case "dot": {
        const s = ui.fontSize * 0.45;
        await create({ type: "shape", shape: "ellipse", rect: [a[0], a[1], a[0] + s, a[1] + s], color: ui.textColor, fill: ui.textColor, width: 0.5, opacity: 1 });
        break;
      }
      case "stamp": {
        const w = Math.max(100, ui.stamp.length * 11);
        await create({ type: "stamp", rect: small ? [a[0], a[1], a[0] + w, a[1] + 38] : rect, label: ui.stamp, color: "#c42b1c" });
        break;
      }
      case "image-stamp": {
        const img = ui.pendingImage;
        if (!img) break;
        const w = small ? 160 : rect[2] - rect[0];
        const h = small ? (w * img.h) / img.w : rect[3] - rect[1];
        await create({ type: "image", rect: [a[0], a[1], a[0] + w, a[1] + h], path: img.path, png_base64: img.png, contents: "Image" });
        ui.tool = "select";
        break;
      }
      case "signature":
      case "initials": {
        const sig = await showDialog<{ mode: string; strokes: [number, number][][]; aspect: number; png: string; color: string }>("signature", { pick: true, kind: t });
        if (!sig) break;
        const w = t === "initials" ? 70 : 170;
        const h = sig.aspect ? w / sig.aspect : 50;
        const box: R4 = small ? [a[0], a[1], a[0] + w, a[1] + h] : rect;
        if (sig.mode === "ink" && sig.strokes.length) {
          const bw = box[2] - box[0];
          const bh = box[3] - box[1];
          const strokes = sig.strokes.map((s) => s.map(([u, v]) => [box[0] + u * bw, box[1] + v * bh] as [number, number]));
          await create({ type: "ink", strokes, color: sig.color || "#1a1a6e", width: 1.4, opacity: 1 });
        } else if (sig.png) {
          const src = sig.png.startsWith("path:") ? { path: sig.png.slice(5) } : { png_base64: sig.png };
          await create({ type: "image", rect: box, ...src, contents: t === "initials" ? "Initials" : "Signature" });
        }
        break;
      }
    }
  }

  async function finishPolygon() {
    if (poly.length >= 2) {
      const pts = poly;
      poly = [];
      cur = null;
      await create({ type: "polygon", points: pts, color: ui.strokeColor, width: ui.width, opacity: ui.opacity, closed: pts.length >= 3 });
    }
  }

  // ---------- eraser: removes pen strokes (and ✓ / ✗ marks, which are pen strokes) ----------
  /** distance from p to the segment a-b (page points) */
  function segDist(p: [number, number], a: [number, number], b: [number, number]): number {
    const dx = b[0] - a[0];
    const dy = b[1] - a[1];
    const len2 = dx * dx + dy * dy;
    const t = len2 ? Math.max(0, Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2)) : 0;
    return Math.hypot(p[0] - (a[0] + t * dx), p[1] - (a[1] + t * dy));
  }
  /** do segments a-b and c-d cross? */
  function crosses(a: [number, number], b: [number, number], c: [number, number], d: [number, number]): boolean {
    const side = (p: [number, number], q: [number, number], r: [number, number]) => Math.sign((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]));
    return side(a, b, c) !== side(a, b, d) && side(c, d, a) !== side(c, d, b);
  }
  /** distance between segments a-b and c-d */
  function segSegDist(a: [number, number], b: [number, number], c: [number, number], d: [number, number]): number {
    if (crosses(a, b, c, d)) return 0;
    return Math.min(segDist(a, c, d), segDist(b, c, d), segDist(c, a, b), segDist(d, a, b));
  }
  /** Does the eraser's path from→to touch the drawn line itself (not just its bounding box)?
   *  The whole path counts, not only the sampled points: a fast swipe samples sparsely and would
   *  otherwise jump over thin strokes. */
  function onStroke(a: AnnotInfo, from: [number, number], to: [number, number], tol: number): boolean {
    const t = tol + (a.width || 1) / 2;
    return a.ink.some((s) => (s.length === 1 ? segDist(s[0], from, to) <= t : s.some((q, i) => i > 0 && segSegDist(s[i - 1], q, from, to) <= t)));
  }
  let erasing = false;
  let lastErase: [number, number] | null = null;
  // strokes already sent for deletion (the list refreshes a moment later); pruned once gone
  const erased = new Set<number>();
  $effect(() => {
    const ids = new Set(annots.map((a) => a.id));
    for (const id of erased) if (!ids.has(id)) erased.delete(id);
  });
  /** A click (from = to) removes the topmost stroke under the pointer; a drag removes every
   *  stroke its path crosses. ~6 screen pixels of slack whatever the zoom. */
  async function erase(from: [number, number], to: [number, number] = from) {
    const touched = [...annots].reverse().filter((a) => a.kind === "Ink" && !erased.has(a.id) && onStroke(a, from, to, 6 / scale));
    const hits = from === to ? touched.slice(0, 1) : touched;
    for (const hit of hits) {
      erased.add(hit.id);
      try {
        applyChanged(tab, await api.annotDelete(tab.id, page, hit.id));
      } catch (e) {
        erased.delete(hit.id);
        fail(e);
      }
    }
  }

  async function commitEditor() {
    const ed = editor;
    editor = null;
    if (!ed) return;
    const text = ed.text.trim();
    if (ed.kind === "note") {
      if (ed.id !== undefined) {
        try {
          applyChanged(tab, await api.annotUpdate(tab.id, page, ed.id, { contents: ed.text }));
        } catch (e) {
          fail(e);
        }
      }
      return;
    }
    if (ed.id !== undefined) {
      try {
        applyChanged(tab, await api.annotUpdate(tab.id, page, ed.id, { contents: ed.text }));
      } catch (e) {
        fail(e);
      }
      return;
    }
    if (!text) return;
    const lines = ed.text.split("\n");
    const longest = Math.max(...lines.map((l) => l.length));
    const r: R4 = [ed.rect[0], ed.rect[1], Math.max(ed.rect[2], ed.rect[0] + longest * ui.fontSize * 0.55 + 8), Math.max(ed.rect[3], ed.rect[1] + lines.length * ui.fontSize * 1.25 + 6)];
    await create({ type: "free_text", rect: r, text: ed.text, color: ui.textColor, size: ui.fontSize, font: ui.font, border: ed.kind === "freetext" ? ui.textColor : null });
  }

  // ---------- selection, move, resize ----------
  const sel = $derived(tab.selected && tab.selected.page === page ? annots.find((a) => a.id === tab.selected!.id) ?? null : null);
  let drag = $state<{ mode: "move" | "resize"; h?: string; from: [number, number]; d: [number, number]; r: R4 } | null>(null);

  function select(a: AnnotInfo, e: MouseEvent) {
    e.stopPropagation();
    tab.selected = { page, id: a.id };
  }

  function startMove(e: PointerEvent, mode: "move" | "resize", h?: string) {
    if (!sel || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    try { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); } catch {}
    drag = { mode, h, from: toPt(e.clientX, e.clientY), d: [0, 0], r: [...sel.rect] as R4 };
  }
  function moveDrag(e: PointerEvent) {
    if (!drag || !sel) return;
    const p = toPt(e.clientX, e.clientY);
    const dx = p[0] - drag.from[0];
    const dy = p[1] - drag.from[1];
    if (drag.mode === "move") drag.d = [dx, dy];
    else {
      const r = [...sel.rect] as R4;
      const h = drag.h ?? "";
      if (h.includes("w")) r[0] += dx;
      if (h.includes("e")) r[2] += dx;
      if (h.includes("n")) r[1] += dy;
      if (h.includes("s")) r[3] += dy;
      drag.r = [Math.min(r[0], r[2] - 4), Math.min(r[1], r[3] - 4), Math.max(r[2], r[0] + 4), Math.max(r[3], r[1] + 4)];
    }
  }
  async function endDrag() {
    if (!drag || !sel) return;
    const d = drag;
    drag = null;
    try {
      if (d.mode === "move" && (Math.abs(d.d[0]) > 0.5 || Math.abs(d.d[1]) > 0.5)) {
        if (sel.image) {
          // image stamps keep their pixels: move by re-creating is not needed, offset keeps AP
          applyChanged(tab, await api.annotUpdate(tab.id, page, sel.id, { offset: d.d }));
        } else applyChanged(tab, await api.annotUpdate(tab.id, page, sel.id, { offset: d.d }));
      } else if (d.mode === "resize") {
        applyChanged(tab, await api.annotUpdate(tab.id, page, sel.id, { rect: d.r }));
      }
    } catch (e) {
      fail(e);
    }
  }

  function frame(a: AnnotInfo): R4 {
    if (drag && sel && a.id === sel.id) {
      if (drag.mode === "move") return [a.rect[0] + drag.d[0], a.rect[1] + drag.d[1], a.rect[2] + drag.d[0], a.rect[3] + drag.d[1]];
      return drag.r;
    }
    return a.rect;
  }

  function openEditor(a: AnnotInfo) {
    if (a.kind === "FreeText") editor = { rect: a.rect, text: a.contents, kind: "freetext", id: a.id };
    else if (a.kind === "Text") editor = { rect: [a.rect[2] + 4, a.rect[1], a.rect[2] + 204, a.rect[1] + 90], text: a.contents, kind: "note", id: a.id };
  }

  // click on a markup (highlight etc.) selects it without blocking text selection
  onMount(() => {
    const click = (e: MouseEvent) => {
      if (ui.tool !== "select" || window.getSelection()?.toString()) return;
      const p = toPt(e.clientX, e.clientY);
      const hit = [...annots].reverse().find((a) => MARKUP.has(a.kind) && a.quads.some((q) => p[0] >= Math.min(q[0], q[4]) && p[0] <= Math.max(q[2], q[6]) && p[1] >= Math.min(q[1], q[3]) && p[1] <= Math.max(q[5], q[7])));
      if (hit) tab.selected = { page, id: hit.id };
    };
    inner.addEventListener("click", click);
    return () => inner.removeEventListener("click", click);
  });

  const s = (v: number) => v * scale;
  const cursor = $derived(
    ui.tool === "eraser" ? "cell" : ["note", "stamp", "check", "cross", "dot", "date", "signature", "initials", "image-stamp"].includes(ui.tool) ? "copy" : "crosshair",
  );
</script>

<div
  class="annot-layer"
  class:drawing
  style:cursor={drawing ? cursor : undefined}
  onpointerdown={onDown}
  onpointermove={onMove}
  onpointerup={onUp}
  ondblclick={() => ui.tool === "polygon" && finishPolygon()}
  role="presentation"
  data-testid="annot-layer"
>
  {#if selecting}
    <!-- Pen strokes (and ✓ / ✗ marks) are picked on the line itself, not their bounding box: a big
         stroke's box would otherwise cover, and steal clicks from, everything under it. -->
    <svg class="ink-hits" width={inner?.offsetWidth ?? 0} height={inner?.offsetHeight ?? 0}>
      {#each annots as a (a.id)}
        {#if a.kind === "Ink" && sel?.id !== a.id}
          {#each a.ink as stroke}
            <polyline
              class="ink-hit"
              points={stroke.map((p) => `${s(p[0])},${s(p[1])}`).join(" ")}
              stroke-width={Math.max(12, (a.width || 1) * scale + 10)}
              onpointerdown={(e) => { select(a, e); startMove(e, "move"); }}
              onpointermove={moveDrag}
              onpointerup={endDrag}
              role="presentation"
            ><title>{a.contents || "Pen stroke"}</title></polyline>
          {/each}
        {/if}
      {/each}
    </svg>
    {#each annots as a (a.id)}
      {#if !MARKUP.has(a.kind) && (a.kind !== "Ink" || sel?.id === a.id)}
        {@const r = frame(a)}
        <div
          class="hitbox"
          style:left="{s(r[0])}px"
          style:top="{s(r[1])}px"
          style:width="{s(r[2] - r[0])}px"
          style:height="{s(r[3] - r[1])}px"
          title={a.contents ? `${a.author ? a.author + ": " : ""}${a.contents}` : a.kind}
          onpointerdown={(e) => { select(a, e); startMove(e, "move"); }}
          onpointermove={moveDrag}
          onpointerup={endDrag}
          ondblclick={() => openEditor(a)}
          role="button"
          tabindex="-1"
          data-testid="annot"
          data-kind={a.kind}
        ></div>
      {/if}
    {/each}
  {/if}

  {#if sel}
    {@const r = frame(sel)}
    <div class="sel" style:left="{s(r[0]) - 3}px" style:top="{s(r[1]) - 3}px" style:width="{s(r[2] - r[0]) + 6}px" style:height="{s(r[3] - r[1]) + 6}px" data-testid="annot-selected">
      {#if RESIZABLE.has(sel.kind)}
        {#each ["nw", "ne", "sw", "se"] as h}
          <div class="handle {h}" onpointerdown={(e) => startMove(e, "resize", h)} onpointermove={moveDrag} onpointerup={endDrag} role="presentation"></div>
        {/each}
      {/if}
    </div>
  {/if}

  <svg class="preview" width={inner?.offsetWidth ?? 0} height={inner?.offsetHeight ?? 0}>
    {#if ui.tool === "pen" && points.length > 1}
      <polyline points={points.map((p) => `${s(p[0])},${s(p[1])}`).join(" ")} fill="none" stroke={ui.strokeColor} stroke-width={ui.width * scale} stroke-linecap="round" stroke-linejoin="round" opacity={ui.opacity} />
    {/if}
    {#if start && cur}
      {@const r = rectOf(start, cur)}
      {#if ui.tool === "rect" || ui.tool === "redact-area" || ui.tool === "freetext" || ui.tool === "fill-text" || ui.tool === "stamp" || ui.tool === "image-stamp" || ui.tool === "signature" || ui.tool === "initials"}
        <rect x={s(r[0])} y={s(r[1])} width={s(r[2] - r[0])} height={s(r[3] - r[1])} fill={ui.tool === "redact-area" ? "rgba(0,0,0,.35)" : "none"} stroke={ui.tool === "redact-area" ? "#c42b1c" : ui.strokeColor} stroke-width={Math.max(1, ui.width * scale)} stroke-dasharray={ui.tool === "rect" ? "" : "4 3"} />
      {:else if ui.tool === "ellipse"}
        <ellipse cx={s((r[0] + r[2]) / 2)} cy={s((r[1] + r[3]) / 2)} rx={s((r[2] - r[0]) / 2)} ry={s((r[3] - r[1]) / 2)} fill="none" stroke={ui.strokeColor} stroke-width={ui.width * scale} />
      {:else if ui.tool === "line" || ui.tool === "arrow"}
        <line x1={s(start[0])} y1={s(start[1])} x2={s(cur[0])} y2={s(cur[1])} stroke={ui.strokeColor} stroke-width={ui.width * scale} stroke-linecap="round" />
      {/if}
    {/if}
    {#if poly.length}
      <polyline points={[...poly, ...(cur ? [cur] : [])].map((p) => `${s(p[0])},${s(p[1])}`).join(" ")} fill="none" stroke={ui.strokeColor} stroke-width={ui.width * scale} />
    {/if}
  </svg>

  {#if editor}
    <!-- svelte-ignore a11y_autofocus -->
    <textarea
      class="editor"
      style:left="{s(editor.rect[0])}px"
      style:top="{s(editor.rect[1])}px"
      style:width="{Math.max(120, s(editor.rect[2] - editor.rect[0]))}px"
      style:min-height="{Math.max(28, s(editor.rect[3] - editor.rect[1]))}px"
      style:font-size="{(editor.kind === 'note' ? 12 : ui.fontSize) * scale}px"
      style:color={editor.kind === "note" ? "var(--text)" : ui.textColor}
      class:note={editor.kind === "note"}
      bind:value={editor.text}
      placeholder={editor.kind === "note" ? "Write a comment…" : "Type here"}
      autofocus
      onpointerdown={(e) => e.stopPropagation()}
      onblur={commitEditor}
      onkeydown={(e) => {
        if (e.key === "Escape") { editor = null; }
        if (e.key === "Enter" && e.ctrlKey) (e.target as HTMLTextAreaElement).blur();
      }}
      data-testid="annot-editor"
    ></textarea>
  {/if}
</div>

<style>
  .annot-layer {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .annot-layer.drawing {
    pointer-events: auto;
  }
  .hitbox {
    position: absolute;
    pointer-events: auto;
    cursor: move;
    border-radius: 2px;
  }
  .hitbox:hover {
    outline: 1px dashed var(--accent);
  }
  .ink-hits {
    position: absolute;
    left: 0;
    top: 0;
    overflow: visible;
    pointer-events: none;
  }
  .ink-hit {
    fill: none;
    stroke: transparent;
    stroke-linecap: round;
    stroke-linejoin: round;
    pointer-events: stroke;
    cursor: move;
  }
  .ink-hit:hover {
    stroke: color-mix(in srgb, var(--accent) 22%, transparent);
  }
  .sel {
    position: absolute;
    border: 1.5px solid var(--accent);
    border-radius: 3px;
    pointer-events: none;
  }
  .handle {
    position: absolute;
    width: 9px;
    height: 9px;
    background: #fff;
    border: 1.5px solid var(--accent);
    border-radius: 2px;
    pointer-events: auto;
  }
  .nw {
    left: -5px;
    top: -5px;
    cursor: nwse-resize;
  }
  .ne {
    right: -5px;
    top: -5px;
    cursor: nesw-resize;
  }
  .sw {
    left: -5px;
    bottom: -5px;
    cursor: nesw-resize;
  }
  .se {
    right: -5px;
    bottom: -5px;
    cursor: nwse-resize;
  }
  .preview {
    position: absolute;
    left: 0;
    top: 0;
    pointer-events: none;
    overflow: visible;
  }
  .editor {
    position: absolute;
    z-index: 30;
    pointer-events: auto;
    padding: 2px 4px;
    border: 1.5px solid var(--accent);
    border-radius: 3px;
    background: rgba(255, 255, 255, 0.96);
    font-family: Helvetica, Arial, sans-serif;
    line-height: 1.2;
    outline: none;
    resize: both;
    user-select: text;
  }
  .editor.note {
    background: #fff9c4;
    color: #1a1a1c;
    border-color: #e0c200;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.2);
  }
</style>
