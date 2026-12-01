<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import Modal from "./Modal.svelte";
  import { api, type OcrLang } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { app, toast } from "../lib/state.svelte";
  import { parseRanges } from "../lib/layout";
  import { fail } from "../lib/actions.svelte";

  let { tab, close }: { tab: DocTab; close: (v?: unknown) => void } = $props();
  let langs = $state<OcrLang[]>([]);
  let lang = $state(app.settings?.ocr_language ?? "");
  let which = $state<"all" | "current" | "range">("all");
  let range = $state("");
  let force = $state(false);
  let progress = $state<{ done: number; total: number; words: number } | null>(null);

  onMount(() => {
    api.ocrLanguages().then((l) => {
      langs = l;
      if (!lang || !l.some((x) => x.tag === lang)) lang = l.find((x) => x.tag.startsWith("en"))?.tag ?? l[0]?.tag ?? "";
    }).catch(fail);
    let words = 0;
    const un = listen<{ id: number; done: number; total: number; words: number }>("ocr-progress", (e) => {
      if (e.payload.id !== tab.id) return;
      words += e.payload.words;
      progress = { done: e.payload.done, total: e.payload.total, words };
    });
    return () => un.then((u) => u());
  });

  async function go() {
    const pages = which === "all" ? [] : which === "current" ? [tab.page] : parseRanges(range, tab.count);
    if (pages === null) return fail("Check the page range.");
    progress = { done: 0, total: pages.length || tab.count, words: 0 };
    api.saveSettings({ ocr_language: lang }).then((s) => (app.settings = s)).catch(() => {});
    try {
      const r = await api.ocrRun(tab.id, pages, lang || null, force);
      if (r.change) {
        tab.applyChange(r.change, null, await api.journal(tab.id));
      }
      close("ok");
      toast(
        "success",
        r.cancelled
          ? `Stopped. ${r.pages_done} page(s) recognised.`
          : `Recognised ${r.words} words on ${r.pages_done} page(s)${r.pages_skipped ? `; ${r.pages_skipped} already had text` : ""}. The text is now searchable.`,
        {},
        8000,
      );
    } catch (e) {
      progress = null;
      fail(e);
    }
  }
</script>

<Modal title="Recognize text (OCR)" onclose={() => { if (progress) api.ocrCancel(); close(undefined); }} width={480} testid="dialog-ocr">
  <p class="muted m0">Makes scanned pages searchable and selectable, using the text recognition built into Windows (nothing is uploaded).</p>
  <label class="field"><span>Language</span>
    <select class="select" bind:value={lang} data-testid="ocr-lang">
      {#each langs as l}<option value={l.tag}>{l.name} ({l.tag})</option>{/each}
    </select>
  </label>
  <div class="field"><span>Pages</span>
    <label class="check"><input type="radio" bind:group={which} value="all" /> All pages</label>
    <label class="check"><input type="radio" bind:group={which} value="current" /> Current page</label>
    <label class="check"><input type="radio" bind:group={which} value="range" /> <input class="input rng" placeholder="1-3, 5" bind:value={range} onfocus={() => (which = "range")} /></label>
  </div>
  <label class="check"><input type="checkbox" bind:checked={force} /> Also pages that already contain text</label>
  <p class="muted small m0">More languages: Windows Settings › Time &amp; language › Language › add a language with "Optical character recognition".</p>
  {#if progress}
    <div class="small">Page {progress.done} of {progress.total} · {progress.words} words</div>
    <div class="bar"><div style:width="{(progress.done / Math.max(1, progress.total)) * 100}%"></div></div>
  {/if}
  {#snippet footer()}
    <button class="btn outline" onclick={() => { if (progress) api.ocrCancel(); else close(undefined); }}>{progress ? "Stop" : "Cancel"}</button>
    <button class="btn primary" disabled={!!progress || !langs.length} onclick={go} data-testid="ocr-ok">Recognize</button>
  {/snippet}
</Modal>

<style>
  .m0 {
    margin: 0;
  }
  .rng {
    height: 28px;
    width: 140px;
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
    transition: width var(--t);
  }
</style>
