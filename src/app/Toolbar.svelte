<script lang="ts">
  import Icon from "./Icon.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";
  import { ui, type DocTab, type Mode } from "../lib/state.svelte";
  import * as A from "../lib/actions.svelte";
  import { runCommand, shortcutOf } from "../lib/commands";
  import { PT_TO_CSS } from "../lib/layout";
  import { readAloudState } from "../lib/readaloud.svelte";

  let { tab }: { tab: DocTab } = $props();

  const modes: { id: Mode; label: string; icon: string }[] = [
    { id: "view", label: "View", icon: "eye" },
    { id: "comment", label: "Comment", icon: "comment" },
    { id: "fill", label: "Fill & Sign", icon: "signature" },
    { id: "edit", label: "Edit", icon: "edit" },
    { id: "organize", label: "Organize", icon: "grid" },
    { id: "convert", label: "Convert", icon: "arrow_export_ltr" },
    { id: "protect", label: "Protect", icon: "shield_lock" },
  ];

  let pageText = $state("");
  $effect(() => {
    pageText = tab.label(tab.page);
  });
  const zoomPct = $derived(Math.round((A.effectiveScale(tab) / PT_TO_CSS) * 100));
  let zoomText = $state("");
  $effect(() => {
    zoomText = `${zoomPct}%`;
  });

  function commitPage() {
    const v = pageText.trim();
    let idx = tab.info.labels ? tab.info.labels.indexOf(v) : -1;
    if (idx < 0) idx = parseInt(v, 10) - 1;
    if (Number.isFinite(idx) && idx >= 0 && idx < tab.count) {
      tab.pushHistory(tab.page, 0);
      tab.go(idx);
    } else pageText = tab.label(tab.page);
  }
  function commitZoom() {
    const n = parseFloat(zoomText.replace("%", ""));
    if (Number.isFinite(n)) A.setZoom(tab, n);
    zoomText = `${zoomPct}%`;
  }

  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  function open(e: MouseEvent, items: MenuItem[]) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = { x: r.left, y: r.bottom + 4, items };
  }

  function zoomMenu(e: MouseEvent) {
    open(e, [
      { label: "Fit width", icon: "arrow_maximize", keys: "Ctrl+2", checked: tab.zoomMode === "fit-width", run: () => A.setZoomMode("fit-width") },
      { label: "Fit page", icon: "page_fit", keys: "Ctrl+0", checked: tab.zoomMode === "fit-page", run: () => A.setZoomMode("fit-page") },
      { label: "Actual size", icon: "zoom_fit", keys: "Ctrl+1", run: () => A.setZoomMode("actual") },
      { sep: true },
      ...[50, 75, 100, 125, 150, 200, 300, 400].map((p) => ({ label: `${p}%`, run: () => A.setZoom(tab, p), checked: tab.zoomMode === "custom" && zoomPct === p })),
      { sep: true },
      { label: "Marquee zoom", icon: "zoom_in", keys: "Z", run: () => (ui.tool = "marquee") },
      { sep: true },
      { label: "Continuous", icon: "dual_screen_vertical_scroll", checked: tab.layout === "continuous", run: () => A.setLayout("continuous") },
      { label: "Single page", icon: "document_one_page", checked: tab.layout === "single", run: () => A.setLayout("single") },
      { label: "Two pages", icon: "book_open", checked: tab.layout === "two", run: () => A.setLayout("two") },
      { label: "Two pages, cover first", icon: "book_open", checked: tab.layout === "cover", run: () => A.setLayout("cover") },
      { sep: true },
      { label: "Rotate view clockwise", icon: "arrow_rotate_clockwise", run: () => A.rotateView(90) },
      { label: "Rotate view counterclockwise", icon: "arrow_rotate_counterclockwise", run: () => A.rotateView(-90) },
    ]);
  }

  function moreMenu(e: MouseEvent) {
    open(e, [
      { label: "Find…", icon: "search", keys: shortcutOf("edit.search"), run: A.openSearch },
      { label: "Save as…", icon: "save", keys: "Ctrl+Shift+S", run: () => A.saveActive(true) },
      { label: "Print…", icon: "print", keys: "Ctrl+P", run: () => runCommand("file.print") },
      { sep: true },
      { label: "Reading mode", icon: "full_screen_maximize", keys: "F11", run: A.toggleFullscreen },
      { label: "Night mode", icon: "weather_moon", checked: ui.night, keys: "Ctrl+Shift+N", run: A.toggleNight },
      { label: "Read aloud", icon: "speaker_2", checked: readAloudState.on, run: () => (readAloudState.on = !readAloudState.on) },
      { sep: true },
      { label: "Compress…", icon: "arrow_minimize", run: () => runCommand("convert.compress") },
      { label: "Recognize text (OCR)…", icon: "scan_text", run: () => runCommand("convert.ocr") },
      { label: "Protect with password…", icon: "lock_closed", run: () => runCommand("protect.password") },
      { sep: true },
      { label: "Document properties", icon: "info", keys: "Ctrl+D", run: () => runCommand("file.properties") },
      { label: "Show in folder", icon: "folder_open", disabled: !tab.path, run: () => tab.path && A.showInFolder(tab.path).run() },
      { label: "All commands…", icon: "keyboard", keys: "Ctrl+K", run: () => (ui.palette = true) },
      { label: "Settings", icon: "settings", run: () => runCommand("app.settings") },
    ]);
  }
</script>

<div class="toolbar">
  <div class="left">
    <button class="btn icon" class:on={ui.sidebarOpen} title="Sidebar (F4)" onclick={() => A.toggleSidebar()} data-testid="sidebar-toggle">
      <Icon name="panel_left" />
    </button>
    <div class="modes" role="tablist">
      {#each modes as m}
        <button class="mode" class:on={ui.mode === m.id} role="tab" aria-selected={ui.mode === m.id} title={m.label} onclick={() => A.setMode(m.id)} data-testid="mode-{m.id}">
          <span class="micon"><Icon name={m.icon} size={18} /></span><span class="mlabel">{m.label}</span>
        </button>
      {/each}
    </div>
  </div>

  <div class="mid">
    <button class="btn icon nav-extra" title="Previous page" onclick={() => A.nextPage(-1)} disabled={tab.page <= 0} data-testid="page-prev"><Icon name="chevron_up" /></button>
    <input
      id="page-input"
      class="input page"
      bind:value={pageText}
      onkeydown={(e) => e.key === "Enter" && (commitPage(), (e.target as HTMLInputElement).blur())}
      onblur={commitPage}
      aria-label="Page number"
      data-testid="page-input"
    />
    <span class="muted count" data-testid="page-count">/ {tab.count}</span>
    <button class="btn icon nav-extra" title="Next page" onclick={() => A.nextPage(1)} disabled={tab.page >= tab.count - 1} data-testid="page-next"><Icon name="chevron_down" /></button>
    <span class="sep nav-extra"></span>
    <button class="btn icon nav-extra" title="Zoom out (Ctrl+-)" onclick={() => A.zoomStep(-1)} data-testid="zoom-out"><Icon name="subtract" /></button>
    <div class="zoom">
      <input
        class="input zinput"
        bind:value={zoomText}
        onkeydown={(e) => e.key === "Enter" && (commitZoom(), (e.target as HTMLInputElement).blur())}
        onblur={commitZoom}
        aria-label="Zoom"
        data-testid="zoom-input"
      />
      <button class="btn icon sm" title="Zoom options" onclick={zoomMenu} data-testid="zoom-menu"><Icon name="chevron_down" size={14} /></button>
    </div>
    <button class="btn icon nav-extra" title="Zoom in (Ctrl+=)" onclick={() => A.zoomStep(1)} data-testid="zoom-in"><Icon name="add" /></button>
  </div>

  <div class="right">
    <button class="btn icon" title={tab.journal.undo_label ? `Undo ${tab.journal.undo_label} (Ctrl+Z)` : "Undo (Ctrl+Z)"} disabled={!tab.journal.can_undo} onclick={A.undo} data-testid="undo"><Icon name="arrow_undo" /></button>
    <button class="btn icon" title={tab.journal.redo_label ? `Redo ${tab.journal.redo_label} (Ctrl+Y)` : "Redo (Ctrl+Y)"} disabled={!tab.journal.can_redo} onclick={A.redo} data-testid="redo"><Icon name="arrow_redo" /></button>
    <span class="sep act-extra"></span>
    <button class="btn icon act-extra" title="Find ({shortcutOf('edit.search')})" onclick={A.openSearch} data-testid="find"><Icon name="search" /></button>
    <button class="btn icon act-extra" title="Print (Ctrl+P)" onclick={() => runCommand("file.print")} data-testid="print"><Icon name="print" /></button>
    <button class="btn icon" title="Save (Ctrl+S)" onclick={() => A.saveActive()} data-testid="save"><Icon name="save" /></button>
    <button class="btn icon" title="More" onclick={moreMenu} data-testid="more"><Icon name="more_horizontal" /></button>
  </div>
</div>

{#if menu}
  <Menu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

<style>
  .toolbar {
    height: var(--toolbar-h);
    display: flex;
    align-items: center;
    padding: 0 8px;
    gap: 8px;
  }
  .left,
  .right {
    flex: none;
  }
  .mid {
    flex: 1;
    justify-content: center;
  }
  .left,
  .right,
  .mid {
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
  }
  .right {
    justify-content: flex-end;
  }
  .modes {
    display: flex;
    gap: 2px;
    margin-left: 6px;
    overflow: hidden;
  }
  .mode {
    height: 30px;
    padding: 0 11px;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--text-2);
    white-space: nowrap;
    position: relative;
  }
  .mode:hover {
    background: var(--hover);
    color: var(--text);
  }
  .mode.on {
    color: var(--text);
    background: var(--selected);
    font-weight: 600;
  }
  .micon {
    display: none;
  }
  /* Narrower windows step down so nothing overlaps (checked by the ui.layout_widths sweep):
     mode icons instead of names, then fewer navigation buttons, then Find/Print via More. */
  @media (max-width: 1180px) {
    .mlabel {
      display: none;
    }
    .micon {
      display: grid;
      place-items: center;
    }
    .mode {
      width: 36px;
      padding: 0;
    }
  }
  @media (max-width: 860px) {
    .nav-extra {
      display: none;
    }
  }
  @media (max-width: 700px) {
    .act-extra {
      display: none;
    }
  }
  .mode.on::after {
    content: "";
    position: absolute;
    left: 50%;
    bottom: 2px;
    width: 16px;
    height: 3px;
    margin-left: -8px;
    border-radius: 2px;
    background: var(--accent);
  }
  .page {
    width: 54px;
    height: 28px;
    text-align: center;
    padding: 0 4px;
  }
  .count {
    margin: 0 4px 0 2px;
    min-width: 36px;
  }
  .zoom {
    display: flex;
    align-items: center;
  }
  .zinput {
    width: 58px;
    height: 28px;
    text-align: center;
    padding: 0 2px;
  }
  @media (max-width: 1250px) {
    .mode {
      padding: 0 7px;
    }
  }
  @media (max-width: 1080px) {
    .count {
      display: none;
    }
  }
</style>
