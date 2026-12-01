<script lang="ts">
  import Modal from "./Modal.svelte";
  import { api, type Settings } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import { applyTheme } from "../lib/theme";
  import { fail } from "../lib/actions.svelte";

  let { close }: { close: (v?: unknown) => void } = $props();
  const s = app.settings!;
  let theme = $state(s.theme);
  let author = $state(s.author);
  let defaultZoom = $state(s.default_zoom);
  let defaultLayout = $state(s.default_layout);
  let restore = $state(s.restore_position);
  let nativeBar = $state(s.native_titlebar);

  async function save(patch: Partial<Settings>) {
    // apply at once, then persist
    app.settings = { ...app.settings!, ...patch };
    applyTheme();
    try {
      app.settings = await api.saveSettings(patch);
      applyTheme();
    } catch (e) {
      fail(e);
    }
  }
</script>

<Modal title="Settings" onclose={() => close(undefined)} width={520} testid="dialog-settings">
  <div class="field"><span>Theme</span>
    <div class="seg" role="radiogroup">
      {#each [["system", "Use Windows setting"], ["light", "Light"], ["dark", "Dark"]] as [v, l]}
        <button class:on={theme === v} onclick={() => { theme = v as Settings["theme"]; save({ theme: theme }); }} data-testid="theme-{v}">{l}</button>
      {/each}
    </div>
  </div>
  <label class="field"><span>Your name (shown on comments)</span><input class="input" bind:value={author} onchange={() => save({ author })} /></label>
  <div class="row">
    <label class="field grow"><span>Open documents at</span>
      <select class="select" bind:value={defaultZoom} onchange={() => save({ default_zoom: defaultZoom })}>
        <option value="fit-width">Fit width</option><option value="fit-page">Fit page</option><option value="actual">Actual size</option>
      </select>
    </label>
    <label class="field grow"><span>Page layout</span>
      <select class="select" bind:value={defaultLayout} onchange={() => save({ default_layout: defaultLayout })}>
        <option value="continuous">Continuous</option><option value="single">Single page</option><option value="two">Two pages</option><option value="cover">Two pages, cover first</option>
      </select>
    </label>
  </div>
  <label class="check"><input type="checkbox" bind:checked={restore} onchange={() => save({ restore_position: restore })} /> Reopen documents where I left off</label>
  <label class="check"><input type="checkbox" bind:checked={nativeBar} onchange={() => save({ native_titlebar: nativeBar })} /> Use the standard Windows title bar (takes effect after restart)</label>
  <div class="card">
    <div class="grow">
      <strong>Default PDF app</strong>
      <div class="muted small">{app.defaultApp?.is_default ? "Paperlight opens your PDFs." : "Windows asks you to confirm this once in Settings."}</div>
    </div>
    <button class="btn outline" onclick={() => api.openDefaultAppsSettings().catch(fail)}>{app.defaultApp?.is_default ? "Change…" : "Set as default"}</button>
  </div>
  <p class="muted small m0">
    Paperlight {app.version} · built on MuPDF (AGPL) · no telemetry, no background services, no network access unless you convert a web page.
  </p>
  {#snippet footer()}
    <button class="btn primary" onclick={() => close(undefined)}>Done</button>
  {/snippet}
</Modal>

<style>
  .seg {
    display: flex;
    gap: 4px;
    padding: 3px;
    border-radius: var(--radius);
    background: var(--surface-3);
    width: fit-content;
  }
  .seg button {
    border: 0;
    background: transparent;
    padding: 5px 12px;
    border-radius: var(--radius-s);
  }
  .seg button.on {
    background: var(--surface);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.15);
    font-weight: 600;
  }
  .card {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px;
    border-radius: var(--radius-l);
    background: var(--surface-2);
  }
  .m0 {
    margin: 0;
  }
</style>
