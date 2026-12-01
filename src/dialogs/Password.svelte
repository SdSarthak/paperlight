<script lang="ts">
  import Modal from "./Modal.svelte";
  let { name, message = "", close }: { name: string; message?: string; close: (v?: unknown) => void } = $props();
  let pw = $state("");
</script>

<Modal title="Password required" onclose={() => close(undefined)} width={400} testid="dialog-password">
  <p class="m0">{name} is protected. Enter its password to open it.</p>
  <!-- svelte-ignore a11y_autofocus -->
  <input class="input" type="password" bind:value={pw} autofocus onkeydown={(e) => e.key === "Enter" && pw && close(pw)} data-testid="password-input" />
  {#if message}<p class="err">{message}</p>{/if}
  {#snippet footer()}
    <button class="btn outline" onclick={() => close(undefined)}>Cancel</button>
    <button class="btn primary" disabled={!pw} onclick={() => close(pw)} data-testid="password-ok">Open</button>
  {/snippet}
</Modal>

<style>
  .m0 {
    margin: 0;
  }
  .err {
    margin: 0;
    color: var(--danger);
  }
</style>
