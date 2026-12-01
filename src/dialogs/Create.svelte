<script lang="ts">
  import { open as openNative } from "@tauri-apps/plugin-dialog";
  import Modal from "./Modal.svelte";
  import Icon from "../app/Icon.svelte";
  import { api } from "../lib/ipc";
  import { addTab, baseName, fail } from "../lib/actions.svelte";
  import { toast, dismissToast } from "../lib/state.svelte";

  let { mode = "create", close }: { mode?: "create" | "combine"; close: (v?: unknown) => void } = $props();
  let files = $state<string[]>([]);

  const EXT = ["pdf", "doc", "docx", "rtf", "odt", "xls", "xlsx", "csv", "ods", "ppt", "pptx", "odp", "png", "jpg", "jpeg", "tif", "tiff", "bmp", "gif", "webp", "txt", "md", "html", "htm", "epub", "xps", "oxps", "cbz", "svg"];

  async function add() {
    const sel = await openNative({ multiple: true, filters: [{ name: "Supported files", extensions: EXT }, { name: "All files", extensions: ["*"] }] });
    if (!sel) return;
    files = [...files, ...(Array.isArray(sel) ? sel : [sel])];
  }
  function move(i: number, d: number) {
    const j = i + d;
    if (j < 0 || j >= files.length) return;
    const f = [...files];
    [f[i], f[j]] = [f[j], f[i]];
    files = f;
  }

  async function go() {
    close("ok");
    const t = toast("progress", files.some((f) => /\.(docx?|rtf|odt|xlsx?|csv|ods|pptx?|odp)$/i.test(f)) ? "Creating PDF (Office files are converted with Microsoft Office)…" : "Creating PDF…");
    try {
      const info = await api.createPdf(files);
      dismissToast(t);
      addTab(info, null);
      toast("success", "Done. Save it with Ctrl+S.");
    } catch (e) {
      dismissToast(t);
      fail(e);
    }
  }
</script>

<Modal title={mode === "combine" ? "Combine files" : "Create PDF"} onclose={() => close(undefined)} width={560} testid="dialog-create">
  <p class="m0 muted">
    {mode === "combine" ? "Pick the files to merge, in order. PDFs, Word, Excel, PowerPoint, images and more." : "Turn Word, Excel, PowerPoint, images, text, Markdown, HTML, EPUB or XPS files into one PDF."}
  </p>
  <div class="list">
    {#each files as f, i}
      <div class="item">
        <Icon name="document_text" size={18} />
        <span class="grow nm" title={f}>{baseName(f)}</span>
        <button class="btn icon sm" onclick={() => move(i, -1)} disabled={i === 0} title="Move up"><Icon name="chevron_up" size={14} /></button>
        <button class="btn icon sm" onclick={() => move(i, 1)} disabled={i === files.length - 1} title="Move down"><Icon name="chevron_down" size={14} /></button>
        <button class="btn icon sm" onclick={() => (files = files.filter((_, k) => k !== i))} title="Remove"><Icon name="dismiss" size={14} /></button>
      </div>
    {:else}
      <p class="muted pad">No files yet.</p>
    {/each}
  </div>
  <button class="btn outline" onclick={add} data-testid="create-add"><Icon name="add" size={16} /> Add files…</button>
  {#snippet footer()}
    <button class="btn outline" onclick={() => close(undefined)}>Cancel</button>
    <button class="btn primary" disabled={!files.length} onclick={go} data-testid="create-ok">{mode === "combine" ? "Combine" : "Create"}</button>
  {/snippet}
</Modal>

<style>
  .m0 {
    margin: 0;
  }
  .list {
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
    max-height: 300px;
    overflow: auto;
    min-height: 60px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px 6px 12px;
  }
  .item + .item {
    border-top: 1px solid var(--border);
  }
  .nm {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pad {
    padding: 12px;
    margin: 0;
  }
</style>
