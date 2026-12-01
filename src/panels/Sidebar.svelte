<script lang="ts">
  import Icon from "../app/Icon.svelte";
  import { ui, app, type DocTab } from "../lib/state.svelte";
  import { api } from "../lib/ipc";
  import Thumbnails from "./Thumbnails.svelte";
  import Outline from "./Outline.svelte";
  import Comments from "./Comments.svelte";
  import SearchPanel from "./SearchPanel.svelte";
  import Attachments from "./Attachments.svelte";

  let { tab }: { tab: DocTab } = $props();
  let width = $state(app.settings?.sidebar_width ?? 240);

  const tabsDef = [
    { id: "thumbs", icon: "grid", label: "Pages" },
    { id: "outline", icon: "document_bullet_list", label: "Bookmarks" },
    { id: "comments", icon: "comment", label: "Comments" },
    { id: "search", icon: "search", label: "Search" },
    { id: "attachments", icon: "attach", label: "Attachments" },
  ] as const;

  function startResize(e: PointerEvent) {
    const x0 = e.clientX;
    const w0 = width;
    const el = e.currentTarget as HTMLElement;
    try { el.setPointerCapture(e.pointerId); } catch {}
    const move = (ev: PointerEvent) => (width = Math.max(180, Math.min(520, w0 + ev.clientX - x0)));
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      api.saveSettings({ sidebar_width: Math.round(width) }).then((s) => (app.settings = s)).catch(() => {});
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
  }
</script>

<aside class="sidebar" style:width="{width}px" data-testid="sidebar">
  <nav class="rail">
    {#each tabsDef as t}
      <button class="btn icon" class:on={ui.sidebarTab === t.id} title={t.label} onclick={() => (ui.sidebarTab = t.id)} data-testid="sidebar-{t.id}">
        <Icon name={t.icon} />
      </button>
    {/each}
  </nav>
  <div class="panel">
    {#if ui.sidebarTab === "thumbs"}
      <Thumbnails {tab} />
    {:else if ui.sidebarTab === "outline"}
      <Outline {tab} />
    {:else if ui.sidebarTab === "comments"}
      <Comments {tab} />
    {:else if ui.sidebarTab === "search"}
      <SearchPanel {tab} />
    {:else}
      <Attachments {tab} />
    {/if}
  </div>
  <div class="resizer" onpointerdown={startResize} role="separator" aria-orientation="vertical"></div>
</aside>

<style>
  .sidebar {
    position: relative;
    flex: none;
    display: flex;
    background: var(--surface-2);
    border-right: 1px solid var(--border);
    min-height: 0;
  }
  .rail {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px 4px;
    border-right: 1px solid var(--border);
  }
  .panel {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .resizer {
    position: absolute;
    right: -3px;
    top: 0;
    bottom: 0;
    width: 6px;
    cursor: col-resize;
    z-index: 5;
  }
</style>
