<script lang="ts">
  import { onMount } from "svelte";
  import { pageUrl } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";

  let { tab }: { tab: DocTab } = $props();
  let box: HTMLDivElement;
  let top = $state(0);
  let h = $state(600);
  let w = $state(200);
  const TW = $derived(Math.max(80, w - 56));
  const rowH = (i: number) => {
    const s = tab.sizes[i] ?? [612, 792];
    return (TW * s[1]) / s[0] + 34;
  };
  const tops = $derived.by(() => {
    const t: number[] = [];
    let y = 8;
    for (let i = 0; i < tab.count; i++) {
      t.push(y);
      y += rowH(i);
    }
    t.push(y);
    return t;
  });
  const visible = $derived.by(() => {
    const out: number[] = [];
    for (let i = 0; i < tab.count; i++) {
      if (tops[i + 1] < top - 200) continue;
      if (tops[i] > top + h + 200) break;
      out.push(i);
    }
    return out;
  });

  // keep the current page in view
  $effect(() => {
    const p = tab.page;
    if (!box) return;
    const y = tops[p];
    if (y < box.scrollTop || y + rowH(p) > box.scrollTop + box.clientHeight) box.scrollTop = y - 40;
  });

  onMount(() => {
    let raf = 0;
    const ro = new ResizeObserver(() => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => {
        if (!box) return; // closed meanwhile
        h = box.clientHeight;
        w = box.clientWidth;
      });
    });
    ro.observe(box);
    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
    };
  });
</script>

<div class="thumbs" bind:this={box} onscroll={() => (top = box.scrollTop)} data-testid="thumbnails">
  <div style:height="{tops[tab.count]}px" style:position="relative">
    {#each visible as i (i)}
      {@const s = tab.sizes[i] ?? [612, 792]}
      <button class="th" class:on={i === tab.page} style:top="{tops[i]}px" onclick={() => tab.go(i)} title="Page {tab.label(i)}" data-testid="thumb">
        <img
          src={pageUrl(tab.id, i, tab.revs[i] ?? 1, TW * window.devicePixelRatio)}
          alt="Page {i + 1}"
          width={TW}
          height={(TW * s[1]) / s[0]}
          loading="lazy"
          decoding="async"
          draggable="false"
          style:transform={tab.rotation ? `rotate(${tab.rotation}deg)` : ""}
        />
        <span class="n">{tab.label(i)}</span>
      </button>
    {/each}
  </div>
</div>

<style>
  .thumbs {
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
  }
  .th {
    position: absolute;
    left: 0;
    right: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    border: 0;
    background: transparent;
    padding: 0;
  }
  .th img {
    background: #fff;
    box-shadow: 0 0 0 1px var(--border), 0 1px 3px rgba(0, 0, 0, 0.12);
    border-radius: 2px;
  }
  .th.on img {
    box-shadow: 0 0 0 2.5px var(--accent);
  }
  .n {
    font-size: 11.5px;
    color: var(--text-2);
  }
  .th.on .n {
    color: var(--accent);
    font-weight: 600;
  }
  :global(.night) .th img {
    filter: invert(0.92) hue-rotate(180deg);
  }
</style>
