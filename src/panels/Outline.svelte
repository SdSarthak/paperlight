<script lang="ts">
  import { api, type OutlineItem } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { openLink } from "../lib/actions.svelte";
  import Icon from "../app/Icon.svelte";

  let { tab }: { tab: DocTab } = $props();
  let items = $state<OutlineItem[] | null>(null);
  let open = $state<Record<string, boolean>>({});

  $effect(() => {
    void tab.epoch;
    api.outline(tab.id).then((o) => (items = o)).catch(() => (items = []));
  });

  function go(it: OutlineItem) {
    if (it.page !== null) {
      tab.pushHistory(tab.page, 0);
      tab.go(it.page, it.y ?? undefined);
    } else if (it.uri) openLink(it.uri);
  }
</script>

{#snippet tree(list: OutlineItem[], path: string, depth: number)}
  {#each list as it, i}
    {@const key = `${path}.${i}`}
    <div class="row" style:padding-left="{6 + depth * 14}px">
      {#if it.children.length}
        <button class="tw" onclick={() => (open[key] = !open[key])} aria-label="Expand">
          <Icon name={open[key] ? "chevron_down" : "chevron_right"} size={12} />
        </button>
      {:else}
        <span class="tw"></span>
      {/if}
      <button class="item" onclick={() => go(it)} title={it.title} data-testid="outline-item">{it.title}</button>
    </div>
    {#if it.children.length && open[key]}
      {@render tree(it.children, key, depth + 1)}
    {/if}
  {/each}
{/snippet}

<div class="outline" data-testid="outline">
  <div class="head">Bookmarks</div>
  {#if items === null}
    <p class="muted pad">Loading…</p>
  {:else if items.length === 0}
    <p class="muted pad">This document has no bookmarks.</p>
  {:else}
    {@render tree(items, "r", 0)}
  {/if}
</div>

<style>
  .outline {
    flex: 1;
    overflow: auto;
    padding-bottom: 12px;
  }
  .head {
    padding: 10px 12px 6px;
    font-weight: 600;
  }
  .pad {
    padding: 0 12px;
  }
  .row {
    display: flex;
    align-items: center;
  }
  .tw {
    width: 20px;
    height: 24px;
    border: 0;
    background: transparent;
    display: grid;
    place-items: center;
    flex: none;
    color: var(--text-2);
  }
  .item {
    flex: 1;
    min-width: 0;
    text-align: left;
    border: 0;
    background: transparent;
    padding: 4px 8px 4px 2px;
    border-radius: var(--radius-s);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .item:hover {
    background: var(--hover);
  }
</style>
