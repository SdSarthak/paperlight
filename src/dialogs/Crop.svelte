<script lang="ts">
  import Modal from "./Modal.svelte";
  import type { DocTab } from "../lib/state.svelte";
  let { tab, close }: { tab: DocTab; close: (v?: unknown) => void } = $props();
  let which = $state<"page" | "all">("page");
</script>

<Modal title="Crop pages" onclose={() => close(undefined)} width={400} testid="dialog-crop">
  <p class="m0">Keep only the area you drew. You can undo this.</p>
  <label class="check"><input type="radio" bind:group={which} value="page" /> This page only</label>
  <label class="check"><input type="radio" bind:group={which} value="all" /> All {tab.count} pages</label>
  {#snippet footer()}
    <button class="btn outline" onclick={() => close(undefined)}>Cancel</button>
    <button class="btn primary" onclick={() => close(which)} data-testid="crop-ok">Crop</button>
  {/snippet}
</Modal>

<style>
  .m0 {
    margin: 0;
  }
</style>
