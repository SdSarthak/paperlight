<script lang="ts">
  import "./styles/theme.css";
  import "./styles/app.css";
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { api } from "./lib/ipc";
  import { app, tabs, ui, activeTab } from "./lib/state.svelte";
  import { initTheme } from "./lib/theme";
  import { handleOpenResults, openPaths, closeAllAndExit, persistView, fail } from "./lib/actions.svelte";
  import { installShortcuts } from "./lib/shortcuts";
  import TitleBar from "./app/TitleBar.svelte";
  import Toolbar from "./app/Toolbar.svelte";
  import ToolStrip from "./app/ToolStrip.svelte";
  import Home from "./app/Home.svelte";
  import Toasts from "./app/Toasts.svelte";
  import DialogHost from "./dialogs/DialogHost.svelte";
  import Viewer from "./viewer/Viewer.svelte";
  import Sidebar from "./panels/Sidebar.svelte";
  import Banners from "./app/Banners.svelte";
  import { readAloudState } from "./lib/readaloud.svelte";

  const tab = $derived(activeTab());
  let Organize: typeof import("./modes/Organize.svelte").default | null = $state(null);
  let Properties: typeof import("./panels/Properties.svelte").default | null = $state(null);
  let Palette: typeof import("./app/CommandPalette.svelte").default | null = $state(null);
  let ReadAloud: typeof import("./app/ReadAloud.svelte").default | null = $state(null);

  // Lazy parts load on first use, keeping the startup bundle small.
  $effect(() => {
    if (ui.mode === "organize" && !Organize) import("./modes/Organize.svelte").then((m) => (Organize = m.default));
  });
  $effect(() => {
    if (tab?.selected && !Properties) import("./panels/Properties.svelte").then((m) => (Properties = m.default));
  });
  $effect(() => {
    if (ui.palette && !Palette) import("./app/CommandPalette.svelte").then((m) => (Palette = m.default));
  });
  $effect(() => {
    if (readAloudState.on && !ReadAloud) import("./app/ReadAloud.svelte").then((m) => (ReadAloud = m.default));
  });
  onMount(() => {
    let disposers: (() => void)[] = [];
    (async () => {
      try {
        const s = await api.startup();
        app.settings = s.settings;
        app.accent = s.accent ?? "#0067c0";
        app.version = s.version;
        app.defaultApp = s.default_app;
        app.testMode = s.test_mode;
        app.perf = s.perf;
        ui.sidebarOpen = s.settings.sidebar_open;
        ui.sidebarTab = (s.settings.sidebar_tab as typeof ui.sidebarTab) || "thumbs";
        ui.night = s.settings.night_mode;
        initTheme(s.dark);
        if (s.test_mode) {
          // Test-only window hook (PAPERLIGHT_TEST=1): lets the acceptance tests read state and
          // trigger actions. Nothing here grants more than the page's own scripts already have.
          const A = await import("./lib/actions.svelte");
          const C = await import("./lib/commands");
          const R = await import("./lib/readaloud.svelte");
          const T = await import("./lib/theme");
          (window as unknown as { __pl: unknown }).__pl = { app, ui, tabs, activeTab, api, A, C, R, T };
        }
        await handleOpenResults(s.opened);
        app.ready = true;
        api.perfMark("ui ready").catch(() => {});
      } catch (e) {
        app.ready = true;
        fail(e);
      }
    })();

    const win = getCurrentWindow();
    disposers.push(installShortcuts());

    // Files handed over by a second launch (double-click while open).
    listen<string[]>("open-files", (e) => {
      if (e.payload?.length) openPaths(e.payload);
    }).then((u) => disposers.push(u));

    // Drag & drop files onto the window.
    getCurrentWebview()
      .onDragDropEvent((e) => {
        const p = e.payload;
        if (p.type === "enter" || p.type === "over") ui.dragOver = true;
        else if (p.type === "leave") ui.dragOver = false;
        else if (p.type === "drop") {
          ui.dragOver = false;
          if (p.paths.length) openPaths(p.paths);
        }
      })
      .then((u) => disposers.push(u));

    // Closing the window: ask about unsaved changes, then end the process.
    win
      .onCloseRequested(async (ev) => {
        ev.preventDefault();
        await closeAllAndExit();
      })
      .then((u) => disposers.push(u));

    win.isMaximized().then((m) => (app.maximized = m));
    let geomTimer: ReturnType<typeof setTimeout> | undefined;
    const saveGeometry = () => {
      clearTimeout(geomTimer);
      geomTimer = setTimeout(async () => {
        try {
          const max = await win.isMaximized();
          app.maximized = max;
          if (await win.isMinimized()) return;
          const sf = await win.scaleFactor();
          const pos = (await win.outerPosition()).toLogical(sf);
          const size = (await win.innerSize()).toLogical(sf);
          const v = document.querySelector<HTMLElement>(".viewer-scroll");
          app.settings = await api.saveSettings({
            window: max && app.settings?.window ? { ...app.settings.window, maximized: true } : { x: Math.round(pos.x), y: Math.round(pos.y), w: Math.round(size.width), h: Math.round(size.height), maximized: max },
            viewer_w: v?.clientWidth ?? 0,
            viewer_h: v?.clientHeight ?? 0,
            dpr: window.devicePixelRatio,
          });
        } catch {}
      }, 600);
    };
    win.onResized(saveGeometry).then((u) => disposers.push(u));
    setTimeout(saveGeometry, 1500);
    win.onMoved(saveGeometry).then((u) => disposers.push(u));
    win.onFocusChanged(({ payload }) => {
      app.focused = payload;
      // back from Windows Settings after "Set as default": stop asking as soon as it is true
      if (payload && app.defaultApp && !app.defaultApp.is_default) {
        api.defaultAppStatus().then((d) => (app.defaultApp = d)).catch(() => {});
      }
    }).then((u) => disposers.push(u));

    // Minimised / hidden for 10 s: give memory back. Visible again: normal.
    let hideTimer: ReturnType<typeof setTimeout> | undefined;
    let trimmed = false;
    const onVis = () => {
      if (document.hidden) {
        hideTimer = setTimeout(() => {
          trimmed = true;
          api.trimMemory(true).catch(() => {});
        }, 10_000);
      } else {
        clearTimeout(hideTimer);
        if (trimmed) {
          trimmed = false;
          api.trimMemory(false).catch(() => {});
        }
      }
    };
    document.addEventListener("visibilitychange", onVis);
    disposers.push(() => document.removeEventListener("visibilitychange", onVis));

    // Reload a document when its file changes on disk (and it has no unsaved edits).
    const poll = setInterval(async () => {
      const t = activeTab();
      if (!t || !t.path || t.dirty || document.hidden || !app.focused) return;
      const m = await api.fileMtime(t.path).catch(() => 0);
      if (!t.lastMtime) t.lastMtime = m;
      else if (m && m !== t.lastMtime) {
        t.lastMtime = m;
        const page = t.page;
        const idx = tabs.list.indexOf(t);
        const [r] = await api.openFiles([t.path]);
        if (r.status === "ok" && idx >= 0) {
          api.closeDoc(t.id).catch(() => {});
          const { DocTab } = await import("./lib/state.svelte");
          const nt = new DocTab(r.info);
          nt.zoomMode = t.zoomMode;
          nt.scale = t.scale;
          nt.layout = t.layout;
          nt.rotation = t.rotation;
          nt.page = Math.min(page, r.info.sizes.length - 1);
          nt.lastMtime = m;
          tabs.list[idx] = nt;
        }
      }
    }, 2000);
    disposers.push(() => clearInterval(poll));

    // Remember where each document was left.
    const persist = setInterval(() => tabs.list.forEach(persistView), 15000);
    disposers.push(() => clearInterval(persist));

    // No browser context menu anywhere (the app shows its own where useful).
    const noMenu = (e: MouseEvent) => {
      const t = e.target as HTMLElement;
      if (!t.closest("input, textarea, [contenteditable=true]")) e.preventDefault();
    };
    window.addEventListener("contextmenu", noMenu);
    disposers.push(() => window.removeEventListener("contextmenu", noMenu));

    return () => disposers.forEach((d) => d());
  });
</script>

<div class="app" class:reading={ui.reading} class:night={ui.night} class:native={app.settings?.native_titlebar}>
  {#if !ui.reading}
    <header class="chrome">
      <TitleBar />
      {#if tab}
        <Toolbar {tab} />
        {#if ui.mode !== "view" && ui.mode !== "organize"}
          <ToolStrip {tab} />
        {/if}
      {/if}
    </header>
  {/if}

  <main class="workspace">
    {#if tab}
      <Banners {tab} />
      <div class="panes">
        {#if ui.sidebarOpen && !ui.reading && ui.mode !== "organize"}
          <Sidebar {tab} />
        {/if}
        <div class="center">
          {#if ui.mode === "organize" && Organize}
            <Organize {tab} />
          {:else}
            {#key tab.id}
              <Viewer {tab} />
            {/key}
          {/if}
        </div>
        {#if tab.selected && Properties && !ui.reading}
          <Properties {tab} />
        {/if}
      </div>
    {:else if app.ready}
      <Home />
    {/if}
  </main>

  {#if ui.dragOver}
    <div class="drop-overlay"><div>Drop files to open</div></div>
  {/if}
  {#if ui.palette && Palette}
    <Palette />
  {/if}
  {#if readAloudState.on && ReadAloud}
    <ReadAloud />
  {/if}
  <DialogHost />
  <Toasts />
</div>

<style>
  .app {
    height: 100%;
    display: flex;
    flex-direction: column;
    background: transparent;
  }
  .app.native .chrome {
    background: var(--chrome-solid);
  }
  .chrome {
    flex: none;
    background: var(--chrome);
    border-bottom: 1px solid var(--border);
  }
  .workspace {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--canvas);
  }
  .panes {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .center {
    flex: 1;
    min-width: 0;
    position: relative;
    display: flex;
  }
  .drop-overlay {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    border: 3px dashed var(--accent);
    z-index: 2000;
    pointer-events: none;
  }
  .drop-overlay div {
    background: var(--surface);
    padding: 14px 22px;
    border-radius: var(--radius-l);
    box-shadow: var(--pop-shadow);
    font-size: 15px;
  }
</style>
