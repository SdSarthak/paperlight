<script lang="ts">
  import Icon from "./Icon.svelte";
  import type { DocTab } from "../lib/state.svelte";
  import { api } from "../lib/ipc";
  import { confirmDialog, run } from "../lib/actions.svelte";

  let { tab }: { tab: DocTab } = $props();

  async function enableScripts() {
    if (tab.info.from_internet) {
      const ok = await confirmDialog({
        title: "Run this document's scripts?",
        message: `${tab.name} was downloaded from the internet${tab.info.origin ? ` (${tab.info.origin})` : ""}. Its scripts can only change form fields in Paperlight, but only allow them if you trust where the file came from.`,
        ok: "Run scripts",
        danger: true,
      });
      if (ok !== "ok") return;
    }
    await run(tab, () => api.enableScripts(tab.id));
    tab.scriptsBar = false;
  }
</script>

{#if tab.info.has_xfa}
  <div class="banner warn" data-testid="banner-xfa">
    <Icon name="warning" size={16} />
    <span>This is a dynamic (XFA) form. Paperlight shows its static view; to fill the dynamic version, open it in Adobe Reader.</span>
  </div>
{/if}
{#if tab.internetBar}
  <div class="banner info" data-testid="banner-internet">
    <Icon name="shield_checkmark" size={16} />
    <span class="grow">Downloaded from the internet{tab.info.origin ? ` (${tab.info.origin})` : ""}. Scripts are off and links ask before opening.</span>
    <button class="btn sm" onclick={() => (tab.internetBar = false)}>Dismiss</button>
  </div>
{/if}
{#if tab.scriptsBar}
  <div class="banner warn" data-testid="banner-scripts">
    <Icon name="code" size={16} />
    <span class="grow">This document contains scripts (for example form calculations). They are turned off.</span>
    <button class="btn sm outline" onclick={enableScripts} data-testid="enable-scripts">Enable form calculations</button>
    <button class="btn sm" onclick={() => (tab.scriptsBar = false)}>Dismiss</button>
  </div>
{/if}
