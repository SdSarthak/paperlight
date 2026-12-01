<script lang="ts">
  import Modal from "./Modal.svelte";
  import { api } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { toast, dismissToast } from "../lib/state.svelte";
  import { fail, pickSavePath, suggestName, showInFolder } from "../lib/actions.svelte";
  import { formatBytes } from "../lib/layout";

  let { tab, close }: { tab: DocTab; close: (v?: unknown) => void } = $props();
  const presets = [
    { id: "high", label: "High quality", sub: "Images above 225 dpi go to 150 dpi, JPEG quality 85", dpi: 150, th: 225, q: 85 },
    { id: "balanced", label: "Balanced", sub: "Images above 180 dpi go to 120 dpi, quality 75", dpi: 120, th: 180, q: 75 },
    { id: "small", label: "Smallest file", sub: "Images above 120 dpi go to 96 dpi, quality 60", dpi: 96, th: 120, q: 60 },
    { id: "lossless", label: "Lossless", sub: "Only clean up and recompress; images untouched", dpi: 0, th: 0, q: 0 },
  ];
  let preset = $state("balanced");

  async function go() {
    const p = presets.find((x) => x.id === preset)!;
    const dest = await pickSavePath(suggestName(tab, " (compressed)"));
    if (!dest) return;
    close("ok");
    const t = toast("progress", "Compressing…");
    try {
      const s = await api.save(tab.id, { dest, compress: p.dpi ? { dpi: p.dpi, threshold_dpi: p.th, jpeg_quality: p.q } : { dpi: 0, threshold_dpi: 0, jpeg_quality: 0 } });
      tab.setInfo(s.info);
      tab.applyChange(s.change, s.info.sizes);
      tab.dirty = false;
      dismissToast(t);
      const before = s.result.bytes_before;
      const after = s.result.bytes_after;
      const pct = before ? Math.round((1 - after / before) * 100) : 0;
      toast("success", before ? `${formatBytes(before)} → ${formatBytes(after)} (${pct >= 0 ? pct + "% smaller" : "no gain"})` : `Saved (${formatBytes(after)})`, { action: showInFolder(s.result.path) }, 9000);
    } catch (e) {
      dismissToast(t);
      fail(e);
    }
  }
</script>

<Modal title="Compress PDF" onclose={() => close(undefined)} width={480} testid="dialog-compress">
  {#each presets as p}
    <label class="opt" class:on={preset === p.id}>
      <input type="radio" bind:group={preset} value={p.id} data-testid="compress-{p.id}" />
      <div><div class="t">{p.label}</div><div class="muted small">{p.sub}</div></div>
    </label>
  {/each}
  <p class="muted small m0">Fonts are trimmed to the characters used and duplicate objects are merged. The compressed copy is saved as a new file.</p>
  {#snippet footer()}
    <button class="btn outline" onclick={() => close(undefined)}>Cancel</button>
    <button class="btn primary" onclick={go} data-testid="compress-ok">Compress</button>
  {/snippet}
</Modal>

<style>
  .opt {
    display: flex;
    gap: 10px;
    padding: 10px 12px;
    border-radius: var(--radius-l);
    border: 1px solid var(--border);
  }
  .opt.on {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .opt input {
    accent-color: var(--accent);
  }
  .t {
    font-weight: 600;
  }
  .m0 {
    margin: 0;
  }
</style>
