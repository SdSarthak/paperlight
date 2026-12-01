<script lang="ts">
  import { onMount } from "svelte";
  import { open as openNative, save as saveNative } from "@tauri-apps/plugin-dialog";
  import Icon from "../app/Icon.svelte";
  import { api, pageUrl } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { run, confirmDialog, showDialog, suggestName, fail, showInFolder } from "../lib/actions.svelte";
  import { toast } from "../lib/state.svelte";

  let { tab }: { tab: DocTab } = $props();
  let size = $state(160);
  let box: HTMLDivElement;
  let anchor = -1;

  const sel = $derived(new Set(tab.pageSel));
  function click(i: number, e: MouseEvent) {
    if (e.shiftKey && anchor >= 0) {
      const [a, b] = [Math.min(anchor, i), Math.max(anchor, i)];
      tab.pageSel = [...new Set([...tab.pageSel, ...Array.from({ length: b - a + 1 }, (_, k) => a + k)])];
    } else if (e.ctrlKey) {
      tab.pageSel = sel.has(i) ? tab.pageSel.filter((p) => p !== i) : [...tab.pageSel, i];
      anchor = i;
    } else {
      tab.pageSel = [i];
      anchor = i;
    }
  }
  const target = $derived(tab.pageSel.length ? [...tab.pageSel].sort((a, b) => a - b) : []);

  // drag & drop reorder
  let dragging = $state<number[]>([]);
  let dropAt = $state(-1);
  function dragStart(i: number, e: DragEvent) {
    if (!sel.has(i)) tab.pageSel = [i];
    dragging = [...tab.pageSel].sort((a, b) => a - b);
    e.dataTransfer?.setData("text/plain", "pages");
  }
  function dragOver(i: number, e: DragEvent) {
    e.preventDefault();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    dropAt = e.clientX < r.left + r.width / 2 ? i : i + 1;
  }
  async function drop(e: DragEvent) {
    e.preventDefault();
    const at = dropAt;
    const moving = dragging;
    dragging = [];
    dropAt = -1;
    if (!moving.length || at < 0) return;
    const rest = [...Array(tab.count).keys()].filter((p) => !moving.includes(p));
    const insertAt = rest.filter((p) => p < at).length;
    const order = [...rest.slice(0, insertAt), ...moving, ...rest.slice(insertAt)];
    if (order.every((p, k) => p === k)) return;
    await run(tab, () => api.pagesReorder(tab.id, order));
    tab.pageSel = moving.map((_, k) => insertAt + k);
  }

  async function rotate(d: number) {
    if (!target.length) return;
    await run(tab, () => api.pagesRotate(tab.id, target, d));
  }
  async function del() {
    if (!target.length) return;
    if (target.length >= tab.count) return fail("A PDF needs at least one page.");
    const ok = await confirmDialog({ title: `Delete ${target.length} page${target.length > 1 ? "s" : ""}?`, message: "You can undo this until you close the document.", ok: "Delete", danger: true });
    if (ok !== "ok") return;
    await run(tab, () => api.pagesDelete(tab.id, target));
    tab.pageSel = [];
  }
  async function duplicate() {
    if (target.length) await run(tab, () => api.pagesDuplicate(tab.id, target));
  }
  async function insertBlank() {
    const at = target.length ? target[target.length - 1] + 1 : tab.count;
    await run(tab, () => api.pagesInsertBlank(tab.id, at));
    tab.pageSel = [at];
  }
  async function insertFile() {
    const p = await openNative({ multiple: false, filters: [{ name: "Documents", extensions: ["pdf", "docx", "doc", "xlsx", "xls", "pptx", "ppt", "png", "jpg", "jpeg", "tif", "tiff", "epub", "xps", "txt", "md", "html"] }] });
    if (!p || Array.isArray(p)) return;
    const at = target.length ? target[target.length - 1] + 1 : tab.count;
    const t = toast("progress", "Inserting pages…");
    const n = await run(tab, () => api.pagesInsertFile(tab.id, at, p));
    const { dismissToast } = await import("../lib/state.svelte");
    dismissToast(t);
    if (n) tab.pageSel = Array.from({ length: n }, (_, k) => at + k);
  }
  async function replacePage() {
    if (target.length !== 1) return fail("Select one page to replace.");
    const p = await openNative({ multiple: false, filters: [{ name: "PDF", extensions: ["pdf", "png", "jpg", "jpeg", "docx"] }] });
    if (!p || Array.isArray(p)) return;
    await run(tab, () => api.pagesReplace(tab.id, target[0], p, 0));
  }
  async function extract() {
    if (!target.length) return;
    const dest = await saveNative({ defaultPath: suggestName(tab, ` (pages ${target.map((p) => p + 1).join(",").slice(0, 30)})`), filters: [{ name: "PDF", extensions: ["pdf"] }] });
    if (!dest) return;
    try {
      await api.pagesExtract(tab.id, target, dest);
      toast("success", `Extracted ${target.length} page${target.length > 1 ? "s" : ""}`, { action: showInFolder(dest) });
    } catch (e) {
      fail(e);
    }
  }

  function key(e: KeyboardEvent) {
    if ((e.target as HTMLElement).closest("input")) return;
    if (e.key === "Delete") del();
    else if (e.ctrlKey && e.key.toLowerCase() === "a") {
      e.preventDefault();
      tab.pageSel = [...Array(tab.count).keys()];
    }
  }
  onMount(() => {
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
</script>

<div class="org" data-testid="organize">
  <div class="bar">
    <span class="muted">{target.length ? `${target.length} selected` : `${tab.count} pages`}</span>
    <span class="sep"></span>
    <button class="btn" onclick={() => rotate(-90)} disabled={!target.length} data-testid="org-rotate-left"><Icon name="arrow_rotate_counterclockwise" size={18} /> Rotate left</button>
    <button class="btn" onclick={() => rotate(90)} disabled={!target.length} data-testid="org-rotate-right"><Icon name="arrow_rotate_clockwise" size={18} /> Rotate right</button>
    <button class="btn" onclick={duplicate} disabled={!target.length} data-testid="org-duplicate"><Icon name="copy" size={18} /> Duplicate</button>
    <button class="btn danger" onclick={del} disabled={!target.length} data-testid="org-delete"><Icon name="delete" size={18} /> Delete</button>
    <span class="sep"></span>
    <button class="btn" onclick={insertBlank} data-testid="org-insert-blank"><Icon name="document_add" size={18} /> Blank page</button>
    <button class="btn" onclick={insertFile} data-testid="org-insert-file"><Icon name="document_arrow_right" size={18} /> Insert file</button>
    <button class="btn" onclick={replacePage} disabled={target.length !== 1} data-testid="org-replace"><Icon name="document_landscape" size={18} /> Replace</button>
    <button class="btn" onclick={extract} disabled={!target.length} data-testid="org-extract"><Icon name="arrow_export_ltr" size={18} /> Extract</button>
    <button class="btn" onclick={() => showDialog("split", { tab })} data-testid="org-split"><Icon name="document_split_hint" size={18} /> Split</button>
    <span class="grow"></span>
    <Icon name="zoom_out" size={16} />
    <input type="range" min="90" max="320" bind:value={size} aria-label="Thumbnail size" />
  </div>
  <div class="grid" bind:this={box} ondragover={(e) => e.preventDefault()} ondrop={drop} role="listbox" aria-multiselectable="true">
    {#each tab.sizes as s, i (i + ":" + (tab.revs[i] ?? 0))}
      {@const h = (size * s[1]) / s[0]}
      <div
        class="cell"
        class:sel={sel.has(i)}
        class:drop-before={dropAt === i}
        class:drop-after={dropAt === i + 1 && i === tab.count - 1}
        style:width="{size + 16}px"
        draggable="true"
        ondragstart={(e) => dragStart(i, e)}
        ondragover={(e) => dragOver(i, e)}
        onclick={(e) => click(i, e)}
        ondblclick={() => { tab.page = i; tab.go(i); import("../lib/actions.svelte").then((m) => m.setMode("view")); }}
        role="option"
        aria-selected={sel.has(i)}
        tabindex="0"
        onkeydown={(e) => e.key === "Enter" && click(i, e as unknown as MouseEvent)}
        data-testid="org-page"
      >
        <img src={pageUrl(tab.id, i, tab.revs[i] ?? 1, size * window.devicePixelRatio)} alt="Page {i + 1}" width={size} height={h} loading="lazy" draggable="false" />
        <span class="n">{tab.label(i)}</span>
      </div>
    {/each}
  </div>
</div>

<style>
  .org {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-2);
    flex-wrap: wrap;
  }
  .bar input[type="range"] {
    width: 110px;
    accent-color: var(--accent);
  }
  .grid {
    flex: 1;
    overflow: auto;
    display: flex;
    flex-wrap: wrap;
    align-content: flex-start;
    gap: 18px;
    padding: 22px;
  }
  .cell {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 8px;
    border-radius: var(--radius-l);
  }
  .cell:hover {
    background: var(--hover);
  }
  .cell.sel {
    background: var(--accent-soft);
  }
  .cell img {
    background: #fff;
    box-shadow: var(--page-shadow);
  }
  .cell.sel img {
    outline: 2.5px solid var(--accent);
  }
  .cell.drop-before::before,
  .cell.drop-after::after {
    content: "";
    position: absolute;
    top: 8px;
    bottom: 8px;
    width: 3px;
    border-radius: 2px;
    background: var(--accent);
  }
  .cell.drop-before::before {
    left: -11px;
  }
  .cell.drop-after::after {
    right: -11px;
  }
  .n {
    font-size: 12px;
    color: var(--text-2);
  }
</style>
