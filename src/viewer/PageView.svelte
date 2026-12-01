<script lang="ts" module>
  let firstPaintReported = false;
</script>

<script lang="ts">
  import { api, pageUrl, tileUrl, TILE } from "../lib/ipc";
  import { app, ui, type DocTab } from "../lib/state.svelte";
  import { scaleM, type Placed } from "../lib/layout";
  import TextLayer from "./TextLayer.svelte";
  import LinkLayer from "./LinkLayer.svelte";
  import FormLayer from "./FormLayer.svelte";
  import AnnotLayer from "./AnnotLayer.svelte";
  import EditLayer from "./EditLayer.svelte";

  let {
    tab, page, placed, scale, renderScale, dpr, viewTop, viewBottom, viewLeft, viewRight,
  }: {
    tab: DocTab; page: number; placed: Placed; scale: number; renderScale: number; dpr: number;
    viewTop: number; viewBottom: number; viewLeft: number; viewRight: number;
  } = $props();

  const fmt = $derived(app.settings?.tile_format === "png" ? "png" : "bmp");
  const rev = $derived(tab.revs[page] ?? 1);
  const base = $derived(tab.sizes[page] ?? [612, 792]);
  const rot = $derived(tab.rotation);
  // unrotated page size in CSS px
  const wu = $derived(base[0] * scale);
  const hu = $derived(base[1] * scale);

  // tiles are produced at renderScale and stretched to the current scale until they catch up
  const sm = $derived(scaleM(renderScale, dpr));
  const devW = $derived(Math.ceil(base[0] * (sm / 1000)));
  const devH = $derived(Math.ceil(base[1] * (sm / 1000)));
  const cols = $derived(Math.ceil(devW / TILE));
  const rows = $derived(Math.ceil(devH / TILE));
  const stretch = $derived(scale / renderScale);

  const tiles = $derived.by(() => {
    const out: { tx: number; ty: number; x: number; y: number; w: number; h: number }[] = [];
    // only cull when the page is big (zoomed in) and not rotated
    const cull = rot === 0 && (devW > 4096 || devH > 4096);
    for (let ty = 0; ty < rows; ty++) {
      for (let tx = 0; tx < cols; tx++) {
        const x = (tx * TILE) / dpr;
        const y = (ty * TILE) / dpr;
        const w = Math.min(TILE, devW - tx * TILE) / dpr;
        const h = Math.min(TILE, devH - ty * TILE) / dpr;
        if (cull) {
          const top = placed.y + y * stretch;
          const left = placed.x + x * stretch;
          if (top > viewBottom + 300 || top + h * stretch < viewTop - 300) continue;
          if (left > viewRight + 300 || left + w * stretch < viewLeft - 300) continue;
        }
        out.push({ tx, ty, x, y, w, h });
      }
    }
    return out;
  });

  // small whole-page image underneath, so fast scrolling never shows blank paper
  const previewW = $derived(Math.min(300, Math.round(base[0] * 0.6)));

  function onTile() {
    if (!firstPaintReported) {
      firstPaintReported = true;
      api.perfMark("first page painted").catch(() => {});
      (window as unknown as { __plFirstPaint?: number }).__plFirstPaint = performance.now();
    }
  }
  function onTileError(e: Event) {
    (e.currentTarget as HTMLImageElement).style.visibility = "hidden";
  }

  const textNeeded = $derived(
    ["select", "highlight", "underline", "strikeout", "squiggly", "redact-text", "edit-text", "hand"].includes(ui.tool) || tab.search.hits.length > 0,
  );
  const hits = $derived(tab.search.hits.map((h, i) => ({ h, i })).filter((x) => x.h.page === page));
  let inner = $state<HTMLDivElement>(null as unknown as HTMLDivElement);
</script>

<div
  class="page-box"
  style:left="{placed.x}px"
  style:top="{placed.y}px"
  style:width="{placed.w}px"
  style:height="{placed.h}px"
  data-page={page}
  data-testid="page"
>
  <div
    class="page-paper"
    bind:this={inner}
    style:width="{wu}px"
    style:height="{hu}px"
    style:left="{(placed.w - wu) / 2}px"
    style:top="{(placed.h - hu) / 2}px"
    style:transform={rot ? `rotate(${rot}deg)` : ""}
  >
    <img class="preview" src={pageUrl(tab.id, page, rev, previewW)} alt="" draggable="false" decoding="async" />
    <div class="tiles" style:transform={stretch !== 1 ? `scale(${stretch})` : ""}>
      {#each tiles as t (`${sm}:${rev}:${t.tx}:${t.ty}`)}
        <img
          class="tile"
          src={tileUrl(tab.id, page, rev, sm, t.tx, t.ty, fmt)}
          alt=""
          draggable="false"
          decoding="async"
          style:left="{t.x}px"
          style:top="{t.y}px"
          style:width="{t.w}px"
          style:height="{t.h}px"
          onload={onTile}
          onerror={onTileError}
        />
      {/each}
    </div>

    {#each hits as { h, i }}
      {#each h.quads as q}
        {@const x0 = Math.min(q[0], q[4])}
        {@const y0 = Math.min(q[1], q[3])}
        {@const x1 = Math.max(q[2], q[6])}
        {@const y1 = Math.max(q[5], q[7])}
        <div
          class="hit"
          class:current={i === tab.search.current}
          style:left="{x0 * scale}px"
          style:top="{y0 * scale}px"
          style:width="{(x1 - x0) * scale}px"
          style:height="{(y1 - y0) * scale}px"
          data-testid="search-hit"
        ></div>
      {/each}
    {/each}

    {#if textNeeded}
      <TextLayer {tab} {page} {scale} />
    {/if}
    {#if ui.tool === "select" || ui.tool === "hand"}
      <LinkLayer {tab} {page} {scale} />
    {/if}
    {#if tab.info.has_forms && (ui.mode === "view" || ui.mode === "fill")}
      <FormLayer {tab} {page} {scale} />
    {/if}
    {#if inner && ui.mode === "edit"}
      <EditLayer {tab} {page} {scale} {rot} {inner} />
    {/if}
    {#if inner && ui.mode !== "edit" && ui.mode !== "organize"}
      <AnnotLayer {tab} {page} {scale} {rot} {inner} />
    {/if}
  </div>
</div>

<style>
  .page-box {
    position: absolute;
  }
  .page-paper {
    position: absolute;
    background: #fff;
    box-shadow: var(--page-shadow);
    overflow: hidden;
    transform-origin: center center;
  }
  .preview {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    image-rendering: auto;
  }
  .tiles {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
  }
  .tile {
    position: absolute;
    display: block;
    user-select: none;
  }
  .hit {
    position: absolute;
    background: var(--search-hit);
    mix-blend-mode: multiply;
    border-radius: 2px;
    pointer-events: none;
  }
  .hit.current {
    background: var(--search-current);
    outline: 2px solid rgba(255, 120, 0, 0.8);
  }
</style>
