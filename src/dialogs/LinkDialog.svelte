<script lang="ts">
  import Modal from "./Modal.svelte";
  import type { DocTab } from "../lib/state.svelte";
  let { tab, close }: { tab: DocTab; close: (v?: unknown) => void } = $props();
  let kind = $state<"web" | "page">("web");
  let url = $state("https://");
  let page = $state(1);
  const ok = $derived(kind === "web" ? /^(https?:\/\/|mailto:)\S+/i.test(url.trim()) : page >= 1 && page <= tab.count);
</script>

<Modal title="Add link" onclose={() => close(undefined)} width={420} testid="dialog-link">
  <label class="check"><input type="radio" bind:group={kind} value="web" /> Web address or e-mail</label>
  <input class="input" bind:value={url} onfocus={() => (kind = "web")} data-testid="link-url" />
  <label class="check"><input type="radio" bind:group={kind} value="page" /> Page in this document</label>
  <input class="input num" type="number" min="1" max={tab.count} bind:value={page} onfocus={() => (kind = "page")} data-testid="link-page" />
  {#snippet footer()}
    <button class="btn outline" onclick={() => close(undefined)}>Cancel</button>
    <button class="btn primary" disabled={!ok} onclick={() => close(kind === "web" ? { uri: url.trim(), page: null } : { uri: null, page: page - 1 })} data-testid="link-ok">Add link</button>
  {/snippet}
</Modal>

<style>
  .num {
    width: 100px;
  }
</style>
