<script lang="ts">
  import Icon from "./Icon.svelte";
  import { commands } from "../lib/commands";
  import { ui } from "../lib/state.svelte";

  let q = $state("");
  let idx = $state(0);
  const all = commands();

  function score(title: string, query: string) {
    const t = title.toLowerCase();
    const s = query.toLowerCase().trim();
    if (!s) return 1;
    if (t.includes(s)) return 3 - t.indexOf(s) / 100;
    let i = 0;
    for (const ch of t) if (ch === s[i]) i++;
    return i === s.length ? 1 : 0;
  }
  const list = $derived(
    all
      .map((c) => ({ c, s: score(`${c.title} ${c.group}`, q) }))
      .filter((x) => x.s > 0)
      .sort((a, b) => b.s - a.s)
      .map((x) => x.c)
      .slice(0, 60),
  );
  $effect(() => {
    void q;
    idx = 0;
  });

  function runAt(i: number) {
    const c = list[i];
    if (!c) return;
    if (c.enabled && !c.enabled()) return;
    ui.palette = false;
    setTimeout(() => c.run(), 0);
  }
  function key(e: KeyboardEvent) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      idx = Math.min(list.length - 1, idx + 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      idx = Math.max(0, idx - 1);
    } else if (e.key === "Enter") {
      e.preventDefault();
      runAt(idx);
    } else if (e.key === "Escape") {
      ui.palette = false;
    }
  }
</script>

<div class="scrim" onclick={() => (ui.palette = false)} role="presentation">
  <div class="palette pop" onclick={(e) => e.stopPropagation()} role="dialog" aria-label="Command palette" tabindex="-1" onkeydown={key} data-testid="palette">
    <div class="in">
      <Icon name="search" size={18} />
      <!-- svelte-ignore a11y_autofocus -->
      <input class="q" placeholder="Type a command…" bind:value={q} autofocus data-testid="palette-input" />
    </div>
    <div class="list">
      {#each list as c, i (c.id)}
        {@const enabled = c.enabled ? c.enabled() : true}
        <button class="menu-item" class:active={i === idx} disabled={!enabled} onmouseenter={() => (idx = i)} onclick={() => runAt(i)} data-testid="palette-item" data-id={c.id}>
          <Icon name={c.icon ?? "apps"} size={16} />
          <span>{c.title}</span>
          <span class="muted small grp">{c.group}</span>
          {#if c.keys?.length}<kbd>{c.keys[0]}</kbd>{/if}
        </button>
      {/each}
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 2500;
    display: flex;
    justify-content: center;
    padding-top: 90px;
  }
  .palette {
    position: relative;
    width: min(620px, 92vw);
    max-height: 70vh;
    display: flex;
    flex-direction: column;
    padding: 6px;
  }
  .in {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 10px 8px;
    border-bottom: 1px solid var(--border);
  }
  .q {
    flex: 1;
    border: 0;
    outline: none;
    background: transparent;
    font-size: 15px;
    height: 34px;
  }
  .list {
    overflow: auto;
    padding-top: 4px;
  }
  .grp {
    margin-left: auto;
  }
  .grp + kbd {
    margin-left: 12px;
  }
</style>
