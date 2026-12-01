<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { listen } from "@tauri-apps/api/event";
  import Icon from "./Icon.svelte";
  import { app, tabs } from "../lib/state.svelte";
  import { closeTab, closeAllAndExit, openPicker } from "../lib/actions.svelte";

  const win = getCurrentWindow();
  const native = $derived(!!app.settings?.native_titlebar);

  // Over the maximize button the native Snap Layouts overlay (snap.rs) takes the mouse, so the
  // page gets no :hover there; Rust reports the hover instead.
  let maxHot = $state(false);
  $effect(() => {
    const un = listen<boolean>("snap-hover", (e) => (maxHot = e.payload));
    return () => {
      un.then((f) => f());
    };
  });

  async function toggleMax() {
    await win.toggleMaximize();
    app.maximized = await win.isMaximized();
  }

  function middleClose(e: MouseEvent, i: number) {
    if (e.button === 1) {
      e.preventDefault();
      closeTab(i);
    }
  }

  // drag to reorder tabs
  let dragFrom = -1;
  function onDrop(i: number) {
    if (dragFrom < 0 || dragFrom === i) return;
    const active = tabs.list[tabs.active];
    const [t] = tabs.list.splice(dragFrom, 1);
    tabs.list.splice(i, 0, t);
    tabs.active = tabs.list.indexOf(active);
    dragFrom = -1;
  }
</script>

<div class="titlebar" data-tauri-drag-region>
  <button class="home" class:on={tabs.active === -1} title="Home" onclick={() => (tabs.active = -1)} data-testid="tab-home">
    <img src="/icon.png" alt="" width="18" height="18" />
  </button>
  <div class="tabs" role="tablist" data-tauri-drag-region>
    {#each tabs.list as t, i (t.id)}
      <div
        class="tab"
        class:on={i === tabs.active}
        role="tab"
        tabindex="0"
        aria-selected={i === tabs.active}
        title={t.path ?? t.name}
        draggable="true"
        ondragstart={() => (dragFrom = i)}
        ondragover={(e) => e.preventDefault()}
        ondrop={() => onDrop(i)}
        onclick={() => (tabs.active = i)}
        onkeydown={(e) => e.key === "Enter" && (tabs.active = i)}
        onauxclick={(e) => middleClose(e, i)}
        data-testid="tab"
      >
        <Icon name="document_pdf" size={16} />
        <span class="name">{t.name}</span>
        {#if t.dirty}<span class="dot" title="Unsaved changes"></span>{/if}
        <button class="x" title="Close (Ctrl+W)" onclick={(e) => { e.stopPropagation(); closeTab(i); }} data-testid="tab-close">
          <Icon name="dismiss" size={12} />
        </button>
      </div>
    {/each}
    <button class="new" title="Open (Ctrl+O)" onclick={openPicker} data-testid="tab-open"><Icon name="add" size={16} /></button>
  </div>
  <div class="drag" data-tauri-drag-region></div>
  {#if !native}
    <div class="controls">
      <button class="ctl" title="Minimize" onclick={() => win.minimize()} data-testid="win-min"><Icon name="subtract" size={14} /></button>
      <button class="ctl" class:hot={maxHot} title={app.maximized ? "Restore" : "Maximize"} onclick={toggleMax} data-testid="win-max">
        <Icon name={app.maximized ? "square_multiple" : "square"} size={13} />
      </button>
      <button class="ctl close" title="Close" onclick={closeAllAndExit} data-testid="win-close"><Icon name="dismiss" size={14} /></button>
    </div>
  {/if}
</div>

<style>
  .titlebar {
    height: var(--titlebar-h);
    display: flex;
    align-items: flex-end;
    padding-left: 6px;
  }
  .home {
    width: 36px;
    height: 32px;
    margin: 0 4px 4px 0;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    display: grid;
    place-items: center;
  }
  .home:hover,
  .home.on {
    background: var(--hover);
  }
  .tabs {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    min-width: 0;
    overflow: hidden;
  }
  .tab {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    min-width: 90px;
    max-width: 220px;
    padding: 0 6px 0 12px;
    border-radius: var(--radius-l) var(--radius-l) 0 0;
    color: var(--text-2);
    transition: background var(--t-fast);
  }
  .tab:hover {
    background: var(--hover);
  }
  .tab.on {
    background: var(--canvas);
    color: var(--text);
    box-shadow: 0 0 0 1px var(--border);
    clip-path: inset(-1px -1px 0 -1px);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    flex: none;
  }
  .x {
    width: 22px;
    height: 22px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    display: grid;
    place-items: center;
    opacity: 0.7;
  }
  .x:hover {
    background: var(--press);
    opacity: 1;
  }
  .new {
    width: 30px;
    height: 30px;
    margin: 0 0 3px 4px;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    display: grid;
    place-items: center;
  }
  .new:hover {
    background: var(--hover);
  }
  .drag {
    flex: 1;
    align-self: stretch;
  }
  .controls {
    display: flex;
    align-self: flex-start;
  }
  .ctl {
    width: 46px;
    height: 32px;
    border: 0;
    background: transparent;
    display: grid;
    place-items: center;
    color: var(--text);
  }
  .ctl:hover,
  .ctl.hot {
    background: var(--hover);
  }
  .ctl.close:hover {
    background: #c42b1c;
    color: #fff;
  }
</style>
