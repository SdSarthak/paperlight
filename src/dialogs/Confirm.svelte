<script lang="ts">
  import Modal from "./Modal.svelte";
  let { title, message, ok = "OK", cancel = "Cancel", extra, danger = false, close }: {
    title: string; message: string; ok?: string; cancel?: string; extra?: string; danger?: boolean; close: (v?: unknown) => void;
  } = $props();
</script>

<Modal {title} onclose={() => close(undefined)} width={440} testid="dialog-confirm">
  <p class="msg">{message}</p>
  {#snippet footer()}
    {#if extra}<button class="btn outline" onclick={() => close("extra")} data-testid="confirm-extra">{extra}</button>{/if}
    <span class="grow"></span>
    <button class="btn outline" onclick={() => close(undefined)} data-testid="confirm-cancel">{cancel}</button>
    <button class="btn primary" class:danger-bg={danger} onclick={() => close("ok")} data-testid="confirm-ok">{ok}</button>
  {/snippet}
</Modal>

<style>
  .msg {
    margin: 0;
    white-space: pre-wrap;
    word-break: break-word;
    line-height: 1.5;
    user-select: text;
  }
  .danger-bg {
    background: var(--danger) !important;
  }
</style>
