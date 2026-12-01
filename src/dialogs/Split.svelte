<script lang="ts">
  import { onMount } from "svelte";
  import { open as openNative } from "@tauri-apps/plugin-dialog";
  import Modal from "./Modal.svelte";
  import { api, type OutlineItem } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { toast, dismissToast } from "../lib/state.svelte";
  import { parseRanges } from "../lib/layout";
  import { fail, showInFolder } from "../lib/actions.svelte";

  let { tab, close }: { tab: DocTab; close: (v?: unknown) => void } = $props();
  let how = $state<"every" | "ranges" | "bookmarks">("every");
  let every = $state(1);
  let ranges = $state("");
  let outline = $state<OutlineItem[]>([]);
  onMount(() => {
    api.outline(tab.id).then((o) => (outline = o)).catch(() => {});
  });

  const groups = $derived.by((): number[][] | null => {
    const n = tab.count;
    if (how === "every") {
      const k = Math.max(1, Math.floor(every));
      const out: number[][] = [];
      for (let i = 0; i < n; i += k) out.push(Array.from({ length: Math.min(k, n - i) }, (_, j) => i + j));
      return out;
    }
    if (how === "ranges") {
      const parts = ranges.split(/[;\n]+|,(?![^,]*-)/).map((s) => s.trim()).filter(Boolean);
      const out: number[][] = [];
      for (const part of ranges.split(";").map((s) => s.trim()).filter(Boolean)) {
        const r = parseRanges(part, n);
        if (!r) return null;
        out.push(r);
      }
      void parts;
      return out.length ? out : null;
    }
    const starts = [...new Set(outline.map((o) => o.page).filter((p): p is number => p !== null))].sort((a, b) => a - b);
    if (!starts.length) return null;
    if (starts[0] !== 0) starts.unshift(0);
    return starts.map((s, i) => Array.from({ length: (starts[i + 1] ?? n) - s }, (_, j) => s + j));
  });

  async function go() {
    if (!groups) return;
    const dir = await openNative({ directory: true, title: "Choose a folder for the new files" });
    if (!dir || Array.isArray(dir)) return;
    close("ok");
    const t = toast("progress", "Splitting…");
    try {
      const files = await api.pagesSplit(tab.id, groups, dir, tab.name.replace(/\.[^.]+$/, ""));
      dismissToast(t);
      toast("success", `Created ${files.length} files`, { action: files[0] ? showInFolder(files[0]) : undefined });
    } catch (e) {
      dismissToast(t);
      fail(e);
    }
  }
</script>

<Modal title="Split document" onclose={() => close(undefined)} width={480} testid="dialog-split">
  <label class="check"><input type="radio" bind:group={how} value="every" /> Every
    <input class="input num" type="number" min="1" max={tab.count} bind:value={every} onfocus={() => (how = "every")} data-testid="split-every" /> page(s)</label>
  <label class="check"><input type="radio" bind:group={how} value="ranges" /> Page ranges, one file each, separated by ;</label>
  <input class="input" placeholder="1-3; 4-10; 11-" bind:value={ranges} onfocus={() => (how = "ranges")} data-testid="split-ranges" />
  <label class="check"><input type="radio" bind:group={how} value="bookmarks" disabled={!outline.length} /> At each top-level bookmark {outline.length ? "" : "(this file has none)"}</label>
  <p class="muted small m0">{groups ? `${groups.length} file${groups.length === 1 ? "" : "s"} will be created.` : "Check the page ranges."}</p>
  {#snippet footer()}
    <button class="btn outline" onclick={() => close(undefined)}>Cancel</button>
    <button class="btn primary" disabled={!groups} onclick={go} data-testid="split-ok">Split</button>
  {/snippet}
</Modal>

<style>
  .num {
    width: 70px;
    height: 28px;
  }
  .m0 {
    margin: 0;
  }
</style>
