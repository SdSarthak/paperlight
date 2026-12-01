<script lang="ts">
  import { open as openNative } from "@tauri-apps/plugin-dialog";
  import Modal from "./Modal.svelte";
  import { api } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { run, baseName } from "../lib/actions.svelte";

  let { tab, close }: { tab: DocTab; close: (v?: unknown) => void } = $props();
  let path = $state("");
  let where = $state<"end" | "start" | "after">("after");

  async function pick() {
    const p = await openNative({ multiple: false, filters: [{ name: "Documents", extensions: ["pdf", "docx", "doc", "xlsx", "pptx", "png", "jpg", "jpeg", "tif", "tiff", "epub", "xps", "txt", "md", "html"] }] });
    if (p && !Array.isArray(p)) path = p;
  }
  async function go() {
    const at = where === "end" ? tab.count : where === "start" ? 0 : tab.page + 1;
    close("ok");
    await run(tab, () => api.pagesInsertFile(tab.id, at, path));
  }
</script>

<Modal title="Insert pages from a file" onclose={() => close(undefined)} width={460} testid="dialog-insert">
  <div class="row">
    <input class="input grow" readonly value={path ? baseName(path) : ""} placeholder="No file chosen" />
    <button class="btn outline" onclick={pick} data-testid="insert-pick">Choose…</button>
  </div>
  <div class="field"><span>Insert</span>
    <label class="check"><input type="radio" bind:group={where} value="after" /> After the current page ({tab.label(tab.page)})</label>
    <label class="check"><input type="radio" bind:group={where} value="start" /> At the beginning</label>
    <label class="check"><input type="radio" bind:group={where} value="end" /> At the end</label>
  </div>
  {#snippet footer()}
    <button class="btn outline" onclick={() => close(undefined)}>Cancel</button>
    <button class="btn primary" disabled={!path} onclick={go} data-testid="insert-ok">Insert</button>
  {/snippet}
</Modal>
