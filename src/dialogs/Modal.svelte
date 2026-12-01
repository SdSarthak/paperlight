<script lang="ts">
  import type { Snippet } from "svelte";
  import { onMount } from "svelte";
  let { title, onclose, width = 460, children, footer, testid = "dialog" }: { title: string; onclose: () => void; width?: number; children: Snippet; footer?: Snippet; testid?: string } = $props();
  let el: HTMLDivElement;
  onMount(() => {
    const prev = document.activeElement as HTMLElement | null;
    setTimeout(() => {
      const f = el.querySelector<HTMLElement>("[autofocus], input:not([type=hidden]), select, textarea, button.primary");
      f?.focus();
    }, 20);
    return () => prev?.focus?.();
  });
  function key(_e: KeyboardEvent) {
    // Escape is handled once, globally, by DialogHost (topmost dialog only)
  }
</script>

<div class="scrim" role="presentation" onmousedown={(e) => e.target === e.currentTarget && onclose()}>
  <div class="modal" style:width="{width}px" bind:this={el} role="dialog" aria-modal="true" aria-label={title} tabindex="-1" onkeydown={key} data-testid={testid}>
    <h2>{title}</h2>
    <div class="content">{@render children()}</div>
    {#if footer}<div class="footer">{@render footer()}</div>{/if}
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: var(--scrim);
    display: grid;
    place-items: center;
    z-index: 2200;
    animation: fade var(--t) var(--ease);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  .modal {
    max-width: calc(100vw - 32px);
    max-height: calc(100vh - 48px);
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border-radius: var(--radius-xl);
    box-shadow: var(--pop-shadow);
    animation: rise var(--t) var(--ease);
    overflow: hidden;
  }
  @keyframes rise {
    from {
      transform: translateY(8px) scale(0.99);
      opacity: 0;
    }
  }
  h2 {
    margin: 0;
    padding: 20px 24px 6px;
    font: 600 19px var(--font-display);
  }
  .content {
    padding: 10px 24px 20px;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    user-select: none;
  }
  .footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 16px 24px;
    background: var(--surface-2);
    border-top: 1px solid var(--border);
  }
</style>
