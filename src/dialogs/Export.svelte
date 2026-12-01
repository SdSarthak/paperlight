<script lang="ts">
  import { onMount } from "svelte";
  import { open as openNative, save as saveNative } from "@tauri-apps/plugin-dialog";
  import Modal from "./Modal.svelte";
  import Icon from "../app/Icon.svelte";
  import { api, type OfficeStatus } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { toast, dismissToast } from "../lib/state.svelte";
  import { parseRanges } from "../lib/layout";
  import { fail, showInFolder } from "../lib/actions.svelte";

  let { tab, format: initial = "docx", close }: { tab: DocTab; format?: string; close: (v?: unknown) => void } = $props();
  let format = $state(initial);
  let office = $state<OfficeStatus | null>(null);
  let dpi = $state(150);
  let which = $state<"all" | "range">("all");
  let range = $state("");
  onMount(() => {
    api.officeStatus().then((o) => (office = o)).catch(() => {});
  });

  const cards = [
    { id: "docx", icon: "document_text", title: "Word", sub: "Editable document (.docx)" },
    { id: "xlsx", icon: "table", title: "Excel", sub: "Tables to a workbook (.xlsx)" },
    { id: "pptx", icon: "slide_text", title: "PowerPoint", sub: "One slide per page (.pptx)" },
    { id: "png", icon: "image", title: "PNG images", sub: "One image per page" },
    { id: "jpg", icon: "image", title: "JPEG images", sub: "Smaller, photo quality" },
    { id: "tif", icon: "image", title: "TIFF images", sub: "Lossless, for archiving" },
    { id: "txt", icon: "document_bullet_list", title: "Text", sub: "Plain text (.txt)" },
    { id: "html", icon: "code", title: "HTML", sub: "Web page (.html)" },
    { id: "images", icon: "image_multiple", title: "Embedded images", sub: "Save the images inside the PDF" },
  ];
  const note = $derived.by(() => {
    if (!office) return "";
    if (format === "docx") return office.word ? "Uses Microsoft Word for the best layout." : "Word is not installed: Paperlight's own converter is used.";
    if (format === "xlsx") return office.word && office.excel ? "Uses Word and Excel to rebuild the tables." : "Needs Microsoft Word and Excel.";
    if (format === "pptx") return office.powerpoint ? "Pages become picture slides that look exactly like the PDF." : "Needs Microsoft PowerPoint.";
    return "";
  });
  const isImage = $derived(["png", "jpg", "tif"].includes(format));
  const disabled = $derived(!!office && ((format === "xlsx" && !(office.word && office.excel)) || (format === "pptx" && !office.powerpoint)));

  const stem = $derived(tab.name.replace(/\.[^.]+$/, ""));
  const dir = $derived(tab.path ? tab.path.replace(/[\\/][^\\/]*$/, "") : "");

  async function go() {
    let t = 0;
    try {
      if (isImage || format === "images") {
        const folder = await openNative({ directory: true, defaultPath: dir || undefined, title: "Choose a folder" });
        if (!folder || Array.isArray(folder)) return;
        const pages = which === "all" ? [...Array(tab.count).keys()] : parseRanges(range, tab.count);
        if (!pages) return fail("Check the page range.");
        close("ok");
        t = toast("progress", "Exporting…");
        const files = format === "images" ? await api.extractImages(tab.id, folder, stem) : await api.exportImages(tab.id, pages, folder, stem, format, dpi);
        dismissToast(t);
        toast("success", `Saved ${files.length} file${files.length === 1 ? "" : "s"}`, { action: files[0] ? showInFolder(files[0]) : undefined });
        return;
      }
      const dest = await saveNative({ defaultPath: `${dir ? dir + "\\" : ""}${stem}.${format}`, filters: [{ name: format.toUpperCase(), extensions: [format] }] });
      if (!dest) return;
      close("ok");
      t = toast("progress", format === "docx" || format === "xlsx" || format === "pptx" ? "Converting with Microsoft Office… this can take a minute." : "Exporting…");
      if (format === "txt") await api.exportText(tab.id, dest);
      else if (format === "html") await api.exportHtml(tab.id, dest);
      else await api.exportOffice(tab.id, format, dest);
      dismissToast(t);
      toast("success", "Export finished", { action: showInFolder(dest) });
    } catch (e) {
      if (t) dismissToast(t);
      fail(e);
    }
  }
</script>

<Modal title="Export {tab.name}" onclose={() => close(undefined)} width={620} testid="dialog-export">
  <div class="cards">
    {#each cards as c}
      <button class="card" class:on={format === c.id} onclick={() => (format = c.id)} data-testid="export-{c.id}">
        <Icon name={c.icon} size={22} />
        <span class="t">{c.title}</span>
        <span class="muted small">{c.sub}</span>
      </button>
    {/each}
  </div>
  {#if note}<p class="muted small m0">{note}</p>{/if}
  {#if isImage}
    <div class="row">
      <label class="field"><span>Resolution</span>
        <select class="select" bind:value={dpi}><option value={72}>72 dpi (screen)</option><option value={150}>150 dpi</option><option value={300}>300 dpi (print)</option><option value={600}>600 dpi</option></select>
      </label>
      <div class="field"><span>Pages</span>
        <div class="row">
          <label class="check"><input type="radio" bind:group={which} value="all" /> All</label>
          <label class="check"><input type="radio" bind:group={which} value="range" /> </label>
          <input class="input" placeholder="1-3, 5" bind:value={range} onfocus={() => (which = "range")} />
        </div>
      </div>
    </div>
  {/if}
  {#snippet footer()}
    <button class="btn outline" onclick={() => close(undefined)}>Cancel</button>
    <button class="btn primary" {disabled} onclick={go} data-testid="export-ok">Export</button>
  {/snippet}
</Modal>

<style>
  .cards {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
    background: var(--surface);
    text-align: left;
  }
  .card:hover {
    background: var(--surface-2);
  }
  .card.on {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
    background: var(--accent-soft);
  }
  .card :global(.icon) {
    color: var(--accent);
  }
  .t {
    font-weight: 600;
  }
  .m0 {
    margin: 0;
  }
</style>
