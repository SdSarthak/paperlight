<script lang="ts">
  import { onMount } from "svelte";
  import Modal from "./Modal.svelte";
  import { api, type Metadata } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { formatBytes } from "../lib/layout";

  let { tab, close }: { tab: DocTab; close: (v?: unknown) => void } = $props();
  let m = $state<Metadata | null>(null);
  onMount(() => {
    api.metadata(tab.id).then((x) => (m = x)).catch(() => {});
  });
  const mm = (pt: number) => `${Math.round((pt / 72) * 25.4)} mm`;
  const p = tab.info.permissions;
</script>

<Modal title="Document properties" onclose={() => close(undefined)} width={560} testid="dialog-properties">
  {#if m}
    <table>
      <tbody>
        <tr><th>File</th><td class="sel">{m.path ?? tab.name}</td></tr>
        <tr><th>Size</th><td>{formatBytes(m.file_size)}</td></tr>
        <tr><th>Pages</th><td>{m.page_count}{m.page_size ? ` · ${mm(m.page_size[0])} × ${mm(m.page_size[1])} (${Math.round(m.page_size[0])} × ${Math.round(m.page_size[1])} pt)` : ""}</td></tr>
        <tr><th>Title</th><td class="sel">{m.title || "—"}</td></tr>
        <tr><th>Author</th><td class="sel">{m.author || "—"}</td></tr>
        <tr><th>Subject</th><td class="sel">{m.subject || "—"}</td></tr>
        <tr><th>Keywords</th><td class="sel">{m.keywords || "—"}</td></tr>
        <tr><th>Created</th><td>{m.created || "—"}</td></tr>
        <tr><th>Modified</th><td>{m.modified || "—"}</td></tr>
        <tr><th>Application</th><td>{m.creator || "—"}</td></tr>
        <tr><th>PDF producer</th><td>{m.producer || "—"}</td></tr>
        <tr><th>Format</th><td>{m.format}</td></tr>
        <tr><th>Security</th><td>{m.encryption && m.encryption !== "None" ? m.encryption : "None"}</td></tr>
        {#if tab.info.is_encrypted}
          <tr><th>Allowed</th><td>{[p.print && "print", p.copy && "copy", p.modify && "edit", p.annotate && "comment", p.form && "fill forms", p.assemble && "assemble"].filter(Boolean).join(", ") || "view only"}</td></tr>
        {/if}
        <tr><th>Origin</th><td>{tab.info.from_internet ? `Downloaded from the internet${tab.info.origin ? ` (${tab.info.origin})` : ""}` : "This computer"}</td></tr>
        <tr><th>Scripts</th><td>{tab.info.has_scripts ? (tab.info.scripts_enabled ? "Contains scripts (enabled)" : "Contains scripts (off)") : "None"}</td></tr>
        <tr><th>Fonts</th><td class="fonts sel">{m.fonts.length ? m.fonts.join(", ") : "—"}</td></tr>
      </tbody>
    </table>
  {:else}
    <p class="muted">Loading…</p>
  {/if}
  {#snippet footer()}
    <button class="btn primary" onclick={() => close(undefined)}>Close</button>
  {/snippet}
</Modal>

<style>
  table {
    border-collapse: collapse;
    width: 100%;
  }
  th {
    text-align: left;
    color: var(--text-2);
    font-weight: 400;
    width: 120px;
    vertical-align: top;
    padding: 4px 10px 4px 0;
  }
  td {
    padding: 4px 0;
    word-break: break-word;
  }
  .sel {
    user-select: text;
  }
  .fonts {
    max-height: 90px;
    overflow: auto;
    display: block;
    font-size: 12px;
  }
</style>
