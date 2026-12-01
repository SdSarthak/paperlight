<script lang="ts">
  import Modal from "./Modal.svelte";
  import { api, type Stamp } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { run } from "../lib/actions.svelte";
  import { parseRanges } from "../lib/layout";

  let { tab, kind, close }: { tab: DocTab; kind: Stamp["kind"]; close: (v?: unknown) => void } = $props();
  const titles = { header: "Add header", footer: "Add footer", page_numbers: "Add page numbers", watermark: "Add watermark" };
  let text = $state(kind === "page_numbers" ? "Page {n} of {total}" : kind === "watermark" ? "CONFIDENTIAL" : "");
  let align = $state(kind === "page_numbers" ? "center" : "center");
  let position = $state<"header" | "footer">(kind === "header" ? "header" : "footer");
  let size = $state(kind === "watermark" ? 64 : 10);
  let color = $state(kind === "watermark" ? "#c42b1c" : "#444444");
  let opacity = $state(kind === "watermark" ? 0.25 : 1);
  let angle = $state(45);
  let font = $state("sans");
  let margin = $state(28);
  let start = $state(1);
  let which = $state<"all" | "range">("all");
  let range = $state("");

  async function go() {
    const pages = which === "all" ? [] : parseRanges(range, tab.count);
    if (pages === null) return;
    close("ok");
    const k: Stamp["kind"] = kind === "page_numbers" ? "page_numbers" : kind === "watermark" ? "watermark" : position;
    const spec: Stamp = { kind: k === "page_numbers" ? (position === "header" ? "header" : "footer") : k, text, align, size, color, opacity, angle, font, margin, start, pages };
    if (kind === "page_numbers") spec.kind = position;
    await run(tab, () => api.stamp(tab.id, spec));
  }
</script>

<Modal title={titles[kind]} onclose={() => close(undefined)} width={500} testid="dialog-stamp">
  <label class="field"><span>Text {kind === "page_numbers" || kind === "header" || kind === "footer" ? "({n} = page number, {total} = page count)" : ""}</span>
    <input class="input" bind:value={text} data-testid="stamp-text" />
  </label>
  {#if kind !== "watermark"}
    <div class="row">
      <label class="field grow"><span>Position</span>
        <select class="select" bind:value={position}><option value="header">Top</option><option value="footer">Bottom</option></select>
      </label>
      <label class="field grow"><span>Alignment</span>
        <select class="select" bind:value={align}><option value="left">Left</option><option value="center">Centre</option><option value="right">Right</option></select>
      </label>
      <label class="field"><span>Margin (pt)</span><input class="input num" type="number" min="4" max="200" bind:value={margin} /></label>
    </div>
  {:else}
    <label class="field"><span>Angle: {angle}°</span><input type="range" min="-90" max="90" step="5" bind:value={angle} /></label>
    <label class="field"><span>Opacity: {Math.round(opacity * 100)}%</span><input type="range" min="0.05" max="1" step="0.05" bind:value={opacity} /></label>
  {/if}
  <div class="row">
    <label class="field grow"><span>Font</span>
      <select class="select" bind:value={font}><option value="sans">Sans (Helvetica)</option><option value="serif">Serif (Times)</option><option value="mono">Mono (Courier)</option></select>
    </label>
    <label class="field"><span>Size</span><input class="input num" type="number" min="4" max="300" bind:value={size} /></label>
    <label class="field"><span>Colour</span><input type="color" class="clr" bind:value={color} /></label>
    {#if kind === "page_numbers"}<label class="field"><span>Start at</span><input class="input num" type="number" min="0" bind:value={start} /></label>{/if}
  </div>
  <div class="field"><span>Pages</span>
    <div class="row">
      <label class="check"><input type="radio" bind:group={which} value="all" /> All</label>
      <label class="check"><input type="radio" bind:group={which} value="range" /></label>
      <input class="input" placeholder="1-3, 5" bind:value={range} onfocus={() => (which = "range")} />
    </div>
  </div>
  {#snippet footer()}
    <button class="btn outline" onclick={() => close(undefined)}>Cancel</button>
    <button class="btn primary" disabled={!text.trim()} onclick={go} data-testid="stamp-ok">Add</button>
  {/snippet}
</Modal>

<style>
  .num {
    width: 80px;
  }
  .clr {
    width: 40px;
    height: 32px;
    border: 0;
    padding: 0;
    background: transparent;
  }
  input[type="range"] {
    accent-color: var(--accent);
  }
</style>
