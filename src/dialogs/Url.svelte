<script lang="ts">
  import Modal from "./Modal.svelte";
  import { api } from "../lib/ipc";
  import { addTab, fail } from "../lib/actions.svelte";
  import { toast, dismissToast } from "../lib/state.svelte";

  let { close }: { close: (v?: unknown) => void } = $props();
  let url = $state("https://");
  const valid = $derived(/^https?:\/\/[^\s/]+\.[^\s]+/i.test(url.trim()));

  async function go() {
    close("ok");
    const t = toast("progress", "Loading the page…");
    try {
      const info = await api.urlToPdf(url.trim());
      dismissToast(t);
      addTab(info, null);
    } catch (e) {
      dismissToast(t);
      fail(e);
    }
  }
</script>

<Modal title="Web page to PDF" onclose={() => close(undefined)} width={500} testid="dialog-url">
  <label class="field"><span>Address</span>
    <!-- svelte-ignore a11y_autofocus -->
    <input class="input" bind:value={url} autofocus onkeydown={(e) => e.key === "Enter" && valid && go()} data-testid="url-input" />
  </label>
  <p class="muted small m0">The page is loaded in a private, hidden window with no access to Paperlight, then saved as a PDF. The result is treated as a downloaded file.</p>
  {#snippet footer()}
    <button class="btn outline" onclick={() => close(undefined)}>Cancel</button>
    <button class="btn primary" disabled={!valid} onclick={go} data-testid="url-ok">Convert</button>
  {/snippet}
</Modal>

<style>
  .m0 {
    margin: 0;
  }
</style>
