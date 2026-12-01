<script lang="ts">
  import { save as saveNative } from "@tauri-apps/plugin-dialog";
  import { api, type Attachment } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { confirmDialog, fail, showInFolder } from "../lib/actions.svelte";
  import { toast } from "../lib/state.svelte";
  import { formatBytes } from "../lib/layout";
  import Icon from "../app/Icon.svelte";

  let { tab }: { tab: DocTab } = $props();
  let list = $state<Attachment[] | null>(null);
  $effect(() => {
    void tab.epoch;
    api.attachments(tab.id).then((a) => (list = a)).catch(() => (list = []));
  });

  // Attachments are only ever saved (never opened or run). Saving goes through Windows'
  // attachment services: Defender scans the file and it is marked as downloaded.
  async function saveIt(a: Attachment) {
    if (await api.isDangerousName(a.filename)) {
      const ok = await confirmDialog({
        title: "This attachment can run code",
        message: `"${a.filename}" is a program or script. Only save it if you trust whoever sent you this PDF. Windows Security will scan it.`,
        ok: "Save anyway",
        danger: true,
      });
      if (ok !== "ok") return;
    }
    const dest = await saveNative({ defaultPath: a.filename, title: "Save attachment" });
    if (!dest) return;
    try {
      await api.saveAttachment(tab.id, a.name, dest);
      toast("success", `Saved ${a.filename}`, { action: showInFolder(dest) });
    } catch (e) {
      fail(e);
    }
  }
</script>

<div class="att" data-testid="attachments">
  <div class="head">Attachments</div>
  {#if list === null}
    <p class="muted pad">Loading…</p>
  {:else if list.length === 0}
    <p class="muted pad">This document has no attached files.</p>
  {:else}
    {#each list as a}
      <div class="item">
        <Icon name="attach" size={18} />
        <div class="grow">
          <div class="nm" title={a.filename}>{a.filename}</div>
          <div class="muted small">{formatBytes(a.size)}{a.mime ? ` · ${a.mime}` : ""}</div>
        </div>
        <button class="btn sm outline" onclick={() => saveIt(a)} data-testid="attachment-save">Save…</button>
      </div>
    {/each}
    <p class="muted small pad note">Attachments are saved, never opened, and are checked by Windows Security.</p>
  {/if}
</div>

<style>
  .att {
    flex: 1;
    overflow: auto;
  }
  .head {
    padding: 10px 12px 6px;
    font-weight: 600;
  }
  .pad {
    padding: 0 12px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
  }
  .nm {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .note {
    margin-top: 10px;
  }
</style>
