<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import Modal from "./Modal.svelte";
  import { api, pageUrl, type Printer } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { toast } from "../lib/state.svelte";
  import { parseRanges } from "../lib/layout";
  import { fail } from "../lib/actions.svelte";

  let { tab, close }: { tab: DocTab; close: (v?: unknown) => void } = $props();
  let printers = $state<Printer[]>([]);
  let printer = $state("");
  let copies = $state(1);
  let collate = $state(true);
  let which = $state<"all" | "current" | "range">("all");
  let range = $state("");
  let subset = $state<"all" | "odd" | "even">("all");
  let reverse = $state(false);
  let scaling = $state("fit");
  let orientation = $state("auto");
  let grayscale = $state(false);
  let annotations = $state(true);
  let busy = $state<{ done: number; total: number } | null>(null);

  onMount(() => {
    api.printers().then((p) => {
      printers = p;
      printer = p.find((x) => x.is_default)?.name ?? p[0]?.name ?? "";
    }).catch(fail);
    const un = listen<{ done: number; total: number }>("print-progress", (e) => (busy = e.payload));
    return () => un.then((u) => u());
  });

  const pages = $derived.by((): number[] | null => {
    let list: number[] | null;
    if (which === "all") list = [...Array(tab.count).keys()];
    else if (which === "current") list = [tab.page];
    else list = parseRanges(range, tab.count);
    if (!list) return null;
    if (subset === "odd") list = list.filter((p) => p % 2 === 0);
    if (subset === "even") list = list.filter((p) => p % 2 === 1);
    if (reverse) list = [...list].reverse();
    return list;
  });

  async function doPrint() {
    if (!pages || !pages.length || !printer) return;
    busy = { done: 0, total: pages.length * copies };
    try {
      const n = await api.printDoc(tab.id, { printer, pages, copies, collate, scaling, orientation, grayscale, annotations, title: tab.name });
      toast("success", `Sent ${n} page${n === 1 ? "" : "s"} to ${printer}`);
      close("ok");
    } catch (e) {
      busy = null;
      fail(e);
    }
  }
</script>

<Modal title="Print" onclose={() => { if (busy) api.printCancel(); close(undefined); }} width={760} testid="dialog-print">
  <div class="layout">
    <div class="preview">
      {#if pages && pages.length}
        {#each pages.slice(0, 12) as p}
          {@const s = tab.sizes[p]}
          <div class="pv">
            <img src={pageUrl(tab.id, p, tab.revs[p] ?? 1, 220)} alt="" style:aspect-ratio="{s[0]} / {s[1]}" class:gray={grayscale} />
            <span class="muted small">{tab.label(p)}</span>
          </div>
        {/each}
        {#if pages.length > 12}<p class="muted small">+ {pages.length - 12} more</p>{/if}
      {:else}
        <p class="muted">No pages selected.</p>
      {/if}
    </div>
    <div class="opts">
      <label class="field"><span>Printer</span>
        <div class="row">
          <select class="select grow" bind:value={printer} data-testid="print-printer">
            {#each printers as p}<option value={p.name}>{p.name}{p.is_default ? " (default)" : ""}</option>{/each}
          </select>
          <button class="btn outline" onclick={() => api.printerProperties(printer).catch((e) => e !== "cancelled" && fail(e))} title="Printer properties">Properties…</button>
        </div>
      </label>
      <div class="row">
        <label class="field"><span>Copies</span><input class="input num" type="number" min="1" max="999" bind:value={copies} data-testid="print-copies" /></label>
        <label class="check" style:margin-top="18px"><input type="checkbox" bind:checked={collate} disabled={copies < 2} /> Collate</label>
      </div>
      <div class="field"><span>Pages</span>
        <label class="check"><input type="radio" bind:group={which} value="all" /> All ({tab.count})</label>
        <label class="check"><input type="radio" bind:group={which} value="current" /> Current page ({tab.label(tab.page)})</label>
        <label class="check"><input type="radio" bind:group={which} value="range" data-testid="print-range-radio" /> Pages
          <input class="input rng" placeholder="e.g. 1-3, 5" bind:value={range} onfocus={() => (which = "range")} data-testid="print-range" />
        </label>
        <div class="row">
          <select class="select" bind:value={subset}><option value="all">All pages in range</option><option value="odd">Odd pages only</option><option value="even">Even pages only</option></select>
          <label class="check"><input type="checkbox" bind:checked={reverse} /> Reverse</label>
        </div>
      </div>
      <div class="row">
        <label class="field grow"><span>Size</span>
          <select class="select" bind:value={scaling}><option value="fit">Fit to paper</option><option value="shrink">Shrink oversized pages</option><option value="actual">Actual size</option></select>
        </label>
        <label class="field grow"><span>Orientation</span>
          <select class="select" bind:value={orientation}><option value="auto">Auto</option><option value="portrait">Portrait</option><option value="landscape">Landscape</option></select>
        </label>
      </div>
      <label class="check"><input type="checkbox" bind:checked={grayscale} /> Print in black &amp; white</label>
      <label class="check"><input type="checkbox" bind:checked={annotations} /> Print comments and form fields</label>
      {#if busy}
        <div class="small muted">Printing {busy.done} of {busy.total}…</div>
        <div class="bar"><div style:width="{(busy.done / Math.max(1, busy.total)) * 100}%"></div></div>
      {/if}
    </div>
  </div>
  {#snippet footer()}
    <button class="btn outline" onclick={() => { if (busy) api.printCancel(); close(undefined); }}>Cancel</button>
    <button class="btn primary" disabled={!pages || !pages.length || !printer || !!busy} onclick={doPrint} data-testid="print-ok">Print</button>
  {/snippet}
</Modal>

<style>
  .layout {
    display: grid;
    grid-template-columns: 220px 1fr;
    gap: 20px;
    min-height: 380px;
  }
  .preview {
    background: var(--canvas);
    border-radius: var(--radius-l);
    padding: 12px;
    overflow: auto;
    max-height: 440px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
  }
  .pv {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
  }
  .pv img {
    width: 150px;
    background: #fff;
    box-shadow: var(--page-shadow);
  }
  .gray {
    filter: grayscale(1);
  }
  .opts {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .num {
    width: 80px;
  }
  .rng {
    height: 28px;
    width: 140px;
    margin-left: 6px;
  }
  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .bar div {
    height: 100%;
    background: var(--accent);
  }
</style>
