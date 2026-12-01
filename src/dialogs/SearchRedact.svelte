<script lang="ts">
  import Modal from "./Modal.svelte";
  import { api, type Hit } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { applyChanged, fail } from "../lib/actions.svelte";
  import { toast } from "../lib/state.svelte";

  let { tab, close }: { tab: DocTab; close: (v?: unknown) => void } = $props();
  let q = $state("");
  let caseSensitive = $state(false);
  let whole = $state(true);
  let hits = $state<Hit[] | null>(null);
  let busy = $state(false);

  async function find() {
    busy = true;
    const all: Hit[] = [];
    let from: number | null = 0;
    try {
      while (from !== null) {
        const c = await api.search(tab.id, q, caseSensitive, whole, from, 60);
        all.push(...c.hits);
        from = c.next;
      }
      hits = all;
    } catch (e) {
      fail(e);
    }
    busy = false;
  }

  async function mark() {
    if (!hits?.length) return;
    busy = true;
    try {
      for (const h of hits) {
        const r = await api.annotCreate(tab.id, h.page, { type: "redact", quads: h.quads });
        applyChanged(tab, r);
      }
      toast("info", `Marked ${hits.length} place${hits.length === 1 ? "" : "s"}. Review them, then choose Apply redactions.`, {}, 8000);
      close("ok");
    } catch (e) {
      fail(e);
    }
    busy = false;
  }
</script>

<Modal title="Find & redact" onclose={() => close(undefined)} width={480} testid="dialog-search-redact">
  <p class="muted m0">Marks every match for redaction. Nothing is removed until you apply the redactions.</p>
  <div class="row">
    <!-- svelte-ignore a11y_autofocus -->
    <input class="input grow" placeholder="Word, name, number…" bind:value={q} autofocus onkeydown={(e) => e.key === "Enter" && q && find()} data-testid="redact-query" />
    <button class="btn outline" disabled={!q || busy} onclick={find} data-testid="redact-find">Find</button>
  </div>
  <div class="row">
    <label class="check"><input type="checkbox" bind:checked={caseSensitive} /> Match case</label>
    <label class="check"><input type="checkbox" bind:checked={whole} /> Whole words</label>
  </div>
  {#if hits}<p class="m0">{hits.length} match{hits.length === 1 ? "" : "es"} on {new Set(hits.map((h) => h.page)).size} page(s).</p>{/if}
  {#snippet footer()}
    <button class="btn outline" onclick={() => close(undefined)}>Cancel</button>
    <button class="btn primary" disabled={!hits?.length || busy} onclick={mark} data-testid="redact-mark">Mark for redaction</button>
  {/snippet}
</Modal>

<style>
  .m0 {
    margin: 0;
  }
</style>
