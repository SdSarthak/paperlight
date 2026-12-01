<script lang="ts" module>
  export interface MenuItem {
    label?: string;
    icon?: string;
    keys?: string;
    run?: () => void;
    disabled?: boolean;
    checked?: boolean;
    sep?: boolean;
    testid?: string;
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";
  let { x, y, items, onclose, width = 240 }: { x: number; y: number; items: MenuItem[]; onclose: () => void; width?: number } = $props();
  let el: HTMLDivElement;
  let pos = $state({ x: 0, y: 0 });

  onMount(() => {
    const r = el.getBoundingClientRect();
    pos = {
      x: Math.max(4, Math.min(x, window.innerWidth - r.width - 8)),
      y: y + r.height > window.innerHeight - 8 ? Math.max(4, y - r.height - 40) : y,
    };
    const down = (e: MouseEvent) => {
      if (!el.contains(e.target as Node)) onclose();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onclose();
      }
    };
    setTimeout(() => window.addEventListener("mousedown", down), 0);
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("mousedown", down);
      window.removeEventListener("keydown", key, true);
    };
  });
</script>

<div class="pop" bind:this={el} style:left="{pos.x}px" style:top="{pos.y}px" style:width="{width}px" role="menu">
  {#each items as it}
    {#if it.sep}
      <div class="menu-sep"></div>
    {:else}
      <button
        class="menu-item"
        role="menuitem"
        disabled={it.disabled}
        data-testid={it.testid}
        onclick={() => {
          onclose();
          it.run?.();
        }}
      >
        <span class="ic">
          {#if it.checked}<Icon name="checkmark" size={16} />{:else if it.icon}<Icon name={it.icon} size={16} />{/if}
        </span>
        <span>{it.label}</span>
        {#if it.keys}<kbd>{it.keys}</kbd>{/if}
      </button>
    {/if}
  {/each}
</div>

<style>
  .ic {
    width: 16px;
    display: inline-flex;
  }
</style>
