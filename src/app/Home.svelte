<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";
  import { api, type RecentEntry } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import { openPicker, openPaths, showDialog, fail } from "../lib/actions.svelte";
  import { formatBytes } from "../lib/layout";

  let recent = $state<RecentEntry[]>([]);
  onMount(() => {
    api.recentFiles().then((r) => (recent = r)).catch(() => {});
    api.defaultAppStatus().then((d) => (app.defaultApp = d)).catch(() => {});
  });

  function ago(secs: number) {
    if (!secs) return "";
    const d = Date.now() / 1000 - secs;
    if (d < 3600) return `${Math.max(1, Math.round(d / 60))} min ago`;
    if (d < 86400) return `${Math.round(d / 3600)} h ago`;
    if (d < 86400 * 7) return `${Math.round(d / 86400)} days ago`;
    return new Date(secs * 1000).toLocaleDateString();
  }

  async function remove(p: string) {
    app.settings = await api.removeRecent(p);
    recent = recent.filter((r) => r.path !== p);
  }

  const actions = [
    { icon: "folder_open", title: "Open a file", sub: "PDF, XPS, EPUB, images", run: openPicker, id: "open" },
    { icon: "document_multiple", title: "Combine files", sub: "Merge PDFs, Office files, images", run: () => showDialog("create", { mode: "combine" }), id: "combine" },
    { icon: "document_add", title: "Create PDF", sub: "From Word, Excel, PowerPoint, images, text", run: () => showDialog("create", { mode: "create" }), id: "create" },
    { icon: "globe", title: "Web page to PDF", sub: "Save any page as a PDF", run: () => showDialog("url"), id: "web" },
  ];
</script>

<div class="home" data-testid="home">
  <div class="inner">
    <div class="hero">
      <img src="/icon.png" alt="" width="44" height="44" />
      <div>
        <h1>Paperlight</h1>
        <p class="muted">Open a PDF, or drop files anywhere in this window.</p>
      </div>
    </div>

    {#if app.defaultApp && !app.defaultApp.is_default}
      <div class="card default" data-testid="default-app-card">
        <Icon name="pin" size={22} />
        <div class="grow">
          <strong>Make Paperlight your PDF app</strong>
          <div class="muted small">Windows asks you to confirm this once in Settings. After that, every PDF opens here.</div>
        </div>
        <button class="btn primary" onclick={() => api.openDefaultAppsSettings().catch(fail)} data-testid="default-app-button">Set as default</button>
      </div>
    {/if}

    <div class="actions">
      {#each actions as a}
        <button class="action" onclick={a.run} data-testid="home-{a.id}">
          <span class="ai"><Icon name={a.icon} size={24} /></span>
          <span class="at">{a.title}</span>
          <span class="as muted small">{a.sub}</span>
        </button>
      {/each}
    </div>

    <h2>Recent</h2>
    {#if recent.length === 0}
      <p class="muted">Files you open will show up here.</p>
    {:else}
      <div class="recent" role="list">
        {#each recent as r (r.path)}
          <div class="ritem" class:missing={!r.exists} role="listitem">
            <button class="rmain" disabled={!r.exists} onclick={() => openPaths([r.path])} title={r.path} data-testid="recent-item">
              <Icon name="document_pdf" size={22} />
              <span class="rname">{r.name}</span>
              <span class="rfolder muted small">{r.folder}</span>
              <span class="rmeta muted small">{r.exists ? `${ago(r.modified)} · ${formatBytes(r.size)}` : "Not found"}</span>
            </button>
            <button class="btn icon sm" title="Remove from list" onclick={() => remove(r.path)}><Icon name="dismiss" size={14} /></button>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .home {
    flex: 1;
    overflow: auto;
    display: flex;
    justify-content: center;
  }
  .inner {
    width: min(920px, 100% - 48px);
    padding: 40px 0 60px;
  }
  .hero {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-bottom: 26px;
  }
  h1 {
    margin: 0;
    font: 600 26px var(--font-display);
  }
  h1 + p {
    margin: 2px 0 0;
  }
  h2 {
    font: 600 15px var(--font-display);
    margin: 30px 0 10px;
  }
  .card {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 16px;
    border-radius: var(--radius-l);
    background: var(--surface);
    box-shadow: 0 0 0 1px var(--border);
    margin-bottom: 18px;
  }
  .card.default :global(.icon) {
    color: var(--accent);
  }
  .actions {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 12px;
  }
  @media (max-width: 860px) {
    .actions {
      grid-template-columns: repeat(2, 1fr);
    }
  }
  .action {
    display: grid;
    grid-template-columns: auto 1fr;
    grid-template-rows: auto auto;
    column-gap: 12px;
    align-items: center;
    text-align: left;
    padding: 16px;
    border: 0;
    border-radius: var(--radius-l);
    background: var(--surface);
    box-shadow: 0 0 0 1px var(--border);
    transition: background var(--t-fast), transform var(--t-fast);
  }
  .action:hover {
    background: var(--surface-2);
  }
  .action:active {
    transform: scale(0.99);
  }
  .ai {
    grid-row: span 2;
    width: 40px;
    height: 40px;
    border-radius: 10px;
    display: grid;
    place-items: center;
    background: var(--accent-soft);
    color: var(--accent);
  }
  .at {
    font-weight: 600;
  }
  .recent {
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border-radius: var(--radius-l);
    box-shadow: 0 0 0 1px var(--border);
    overflow: hidden;
  }
  .ritem {
    display: flex;
    align-items: center;
    padding-right: 8px;
  }
  .ritem + .ritem {
    border-top: 1px solid var(--border);
  }
  .rmain {
    flex: 1;
    min-width: 0;
    display: grid;
    grid-template-columns: auto minmax(0, 1.2fr) minmax(0, 1fr) auto;
    gap: 12px;
    align-items: center;
    padding: 10px 14px;
    border: 0;
    background: transparent;
    text-align: left;
  }
  .rmain:hover:not(:disabled) {
    background: var(--hover);
  }
  .rname,
  .rfolder {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .missing {
    opacity: 0.55;
  }
</style>
