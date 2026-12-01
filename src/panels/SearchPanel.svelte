<script lang="ts">
  import { api, type SearchChunk } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import Icon from "../app/Icon.svelte";

  let { tab }: { tab: DocTab } = $props();
  let q = $state(tab.search.query);
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function runSearch() {
    const s = tab.search;
    const token = ++s.token;
    s.query = q;
    s.hits = [];
    s.current = -1;
    s.scanned = 0;
    if (!q.trim()) {
      s.running = false;
      return;
    }
    s.running = true;
    let from: number | null = 0;
    while (from !== null && token === s.token) {
      const chunk: SearchChunk | null = await api.search(tab.id, q, s.caseSensitive, s.wholeWord, from, 40).catch(() => null);
      if (!chunk || token !== s.token) break;
      s.hits.push(...chunk.hits);
      s.scanned = chunk.next ?? chunk.page_count;
      if (s.current < 0 && s.hits.length) {
        // first hit at or after the current page
        const i = s.hits.findIndex((h) => h.page >= tab.page);
        go(i >= 0 ? i : 0);
      }
      from = chunk.next;
    }
    if (token === s.token) s.running = false;
  }

  function schedule() {
    clearTimeout(timer);
    timer = setTimeout(runSearch, 250);
  }

  function go(i: number) {
    const s = tab.search;
    if (!s.hits.length) return;
    s.current = (i + s.hits.length) % s.hits.length;
    const h = s.hits[s.current];
    const y = Math.min(...h.quads.map((q) => Math.min(q[1], q[3])));
    tab.go(h.page, Math.max(0, y - 60));
  }

  // F3 / Shift+F3 / Enter navigation
  function key(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      if (tab.search.query !== q) runSearch();
      else go(tab.search.current + (e.shiftKey ? -1 : 1));
    } else if (e.key === "Escape") {
      clear();
    }
  }
  $effect(() => {
    const f = (e: KeyboardEvent) => {
      if (e.key === "F3") {
        e.preventDefault();
        go(tab.search.current + (e.shiftKey ? -1 : 1));
      }
    };
    window.addEventListener("keydown", f);
    return () => window.removeEventListener("keydown", f);
  });

  function clear() {
    q = "";
    tab.search.token++;
    tab.search.hits = [];
    tab.search.query = "";
    tab.search.current = -1;
    tab.search.running = false;
  }
</script>

<div class="search" data-testid="search-panel">
  <div class="bar">
    <div class="field-wrap">
      <Icon name="search" size={16} />
      <!-- svelte-ignore a11y_autofocus -->
      <input id="search-input" class="input" placeholder="Find in document" bind:value={q} oninput={schedule} onkeydown={key} autofocus data-testid="search-input" />
      {#if q}<button class="btn icon sm" onclick={clear} title="Clear"><Icon name="dismiss" size={12} /></button>{/if}
    </div>
    <div class="opts">
      <label class="check small"><input type="checkbox" bind:checked={tab.search.caseSensitive} onchange={runSearch} /> Match case</label>
      <label class="check small"><input type="checkbox" bind:checked={tab.search.wholeWord} onchange={runSearch} /> Whole words</label>
    </div>
    <div class="nav">
      <span class="muted small" data-testid="search-count">
        {#if tab.search.running}Searching… {tab.search.hits.length} found ({Math.round((tab.search.scanned / Math.max(1, tab.count)) * 100)}%)
        {:else if tab.search.query}{tab.search.hits.length ? `${tab.search.current + 1} of ${tab.search.hits.length}` : "No results"}{/if}
      </span>
      <span class="grow"></span>
      <button class="btn icon sm" title="Previous (Shift+F3)" onclick={() => go(tab.search.current - 1)} disabled={!tab.search.hits.length}><Icon name="chevron_up" size={16} /></button>
      <button class="btn icon sm" title="Next (F3)" onclick={() => go(tab.search.current + 1)} disabled={!tab.search.hits.length} data-testid="search-next"><Icon name="chevron_down" size={16} /></button>
    </div>
  </div>
  <div class="results">
    {#each tab.search.hits.slice(0, 2000) as h, i}
      <button class="res" class:on={i === tab.search.current} onclick={() => go(i)} data-testid="search-result">
        <span class="pg muted small">Page {tab.label(h.page)}</span>
        <span class="ctx">{h.before}<mark>{h.text}</mark>{h.after}</span>
      </button>
    {/each}
  </div>
</div>

<style>
  .search {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .bar {
    padding: 10px 10px 6px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    border-bottom: 1px solid var(--border);
  }
  .field-wrap {
    display: flex;
    align-items: center;
    gap: 6px;
    padding-left: 8px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .field-wrap .input {
    flex: 1;
    min-width: 0;
    border: 0;
    height: 30px;
    padding: 0 4px;
    background: transparent;
  }
  .opts {
    display: flex;
    flex-wrap: wrap;
    column-gap: 12px;
  }
  .opts label {
    white-space: nowrap;
  }
  .nav {
    display: flex;
    align-items: center;
  }
  .results {
    flex: 1;
    overflow: auto;
    padding: 4px 6px 12px;
  }
  .res {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    text-align: left;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
  }
  .res:hover {
    background: var(--hover);
  }
  .res.on {
    background: var(--selected);
  }
  .ctx {
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }
  mark {
    background: var(--search-hit);
    color: inherit;
    border-radius: 2px;
  }
</style>
