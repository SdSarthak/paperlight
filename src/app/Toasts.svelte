<script lang="ts">
  import Icon from "./Icon.svelte";
  import { ui, dismissToast } from "../lib/state.svelte";
  const icon = { info: "info", success: "checkmark", error: "error_circle", progress: "history" } as const;
</script>

<div class="toasts" aria-live="polite">
  {#each ui.toasts as t (t.id)}
    <div class="toast {t.kind}" data-testid="toast-{t.kind}">
      {#if t.kind === "progress"}
        <span class="spin"></span>
      {:else}
        <Icon name={icon[t.kind]} size={18} />
      {/if}
      <div class="body">
        <div class="text">{t.text}</div>
        {#if t.progress !== undefined}
          <div class="bar"><div style:width="{Math.round(t.progress * 100)}%"></div></div>
        {/if}
      </div>
      {#if t.action}
        <button class="btn sm" onclick={() => { t.action?.run(); dismissToast(t.id); }}>{t.action.label}</button>
      {/if}
      {#if t.cancel}
        <button class="btn sm" onclick={() => t.cancel?.()}>Cancel</button>
      {:else if t.kind !== "progress"}
        <button class="btn sm icon" title="Dismiss" onclick={() => dismissToast(t.id)}><Icon name="dismiss" size={12} /></button>
      {/if}
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 3000;
    pointer-events: none;
  }
  .toast {
    pointer-events: auto;
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 260px;
    max-width: 420px;
    padding: 10px 10px 10px 14px;
    background: var(--overlay);
    backdrop-filter: blur(20px);
    border-radius: var(--radius-l);
    box-shadow: var(--pop-shadow);
    animation: slide var(--t) var(--ease);
  }
  @keyframes slide {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  .toast.success :global(.icon) {
    color: var(--success);
  }
  .toast.error :global(.icon) {
    color: var(--danger);
  }
  .toast.info :global(.icon) {
    color: var(--accent);
  }
  .body {
    flex: 1;
    min-width: 0;
  }
  .text {
    white-space: pre-wrap;
    word-break: break-word;
  }
  .bar {
    height: 3px;
    margin-top: 6px;
    background: var(--surface-3);
    border-radius: 2px;
    overflow: hidden;
  }
  .bar div {
    height: 100%;
    background: var(--accent);
    transition: width var(--t);
  }
  .spin {
    width: 16px;
    height: 16px;
    border: 2px solid var(--accent-soft);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: rot 0.8s linear infinite;
    flex: none;
  }
  @keyframes rot {
    to {
      transform: rotate(360deg);
    }
  }
</style>
