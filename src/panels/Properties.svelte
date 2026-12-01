<script lang="ts">
  import { api, type AnnotChanges, type AnnotInfo } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { applyChanged, fail } from "../lib/actions.svelte";
  import Icon from "../app/Icon.svelte";

  let { tab }: { tab: DocTab } = $props();
  let info = $state<AnnotInfo | null>(null);

  $effect(() => {
    const s = tab.selected;
    void tab.epoch;
    if (!s) {
      info = null;
      return;
    }
    const cached = tab.cached(tab.annots, s.page);
    const hit = cached?.find((a) => a.id === s.id);
    if (hit) info = hit;
    else api.annotsPage(tab.id, s.page).then((l) => (info = l.find((a) => a.id === s.id) ?? null)).catch(() => {});
  });

  const SW = ["#ffd400", "#7cd06b", "#5ac8fa", "#ff7eb6", "#ff9f40", "#e5484d", "#2f6fed", "#8e5cf7", "#1a1a1c", "#ffffff"];
  const hasFill = $derived(!!info && ["Square", "Circle", "Polygon", "FreeText"].includes(info.kind));
  const hasWidth = $derived(!!info && ["Square", "Circle", "Line", "Ink", "Polygon", "PolyLine", "FreeText"].includes(info.kind));

  async function change(c: AnnotChanges) {
    const s = tab.selected;
    if (!s || !info) return;
    try {
      const r = await api.annotUpdate(tab.id, s.page, s.id, c);
      info = applyChanged(tab, r);
    } catch (e) {
      fail(e);
    }
  }
  async function del() {
    const s = tab.selected;
    if (!s) return;
    tab.selected = null;
    try {
      applyChanged(tab, await api.annotDelete(tab.id, s.page, s.id));
    } catch (e) {
      fail(e);
    }
  }
  let contents = $state("");
  $effect(() => {
    contents = info?.contents ?? "";
  });
</script>

{#if info}
  <aside class="props" data-testid="properties">
    <div class="head">
      <strong class="grow">{info.kind === "Text" ? "Note" : info.kind === "FreeText" ? "Text box" : info.kind}</strong>
      <button class="btn icon sm" title="Close" onclick={() => (tab.selected = null)}><Icon name="dismiss" size={14} /></button>
    </div>
    <div class="body">
      {#if !info.image}
        <div class="field">
          <span>{info.kind === "FreeText" ? "Border" : "Colour"}</span>
          <div class="sws">
            {#each SW as c}
              <button class="sw" class:on={info.color === c} style:background={c} onclick={() => change({ color: c })} aria-label={c}></button>
            {/each}
            <input type="color" value={info.color ?? "#000000"} onchange={(e) => change({ color: (e.target as HTMLInputElement).value })} />
          </div>
        </div>
      {/if}
      {#if info.kind === "FreeText"}
        <div class="field">
          <span>Text colour</span>
          <div class="sws">
            {#each SW as c}
              <button class="sw" class:on={info.text_color === c} style:background={c} onclick={() => change({ text_color: c })} aria-label={c}></button>
            {/each}
          </div>
        </div>
        <label class="field">
          <span>Font size</span>
          <input class="input" type="number" min="4" max="144" value={info.font_size ?? 12} onchange={(e) => change({ font_size: Number((e.target as HTMLInputElement).value) })} />
        </label>
      {/if}
      {#if hasFill}
        <div class="field">
          <span>Fill</span>
          <div class="sws">
            <button class="sw none" class:on={!info.fill} onclick={() => change({ clear_fill: true })} title="No fill" aria-label="No fill"></button>
            {#each SW as c}
              <button class="sw" class:on={info.fill === c} style:background={c} onclick={() => change({ fill: c })} aria-label={c}></button>
            {/each}
          </div>
        </div>
      {/if}
      {#if hasWidth}
        <label class="field">
          <span>Line width: {info.width}</span>
          <input type="range" min="0" max="12" step="0.5" value={info.width} onchange={(e) => change({ width: Number((e.target as HTMLInputElement).value) })} />
        </label>
      {/if}
      <label class="field">
        <span>Opacity: {Math.round(info.opacity * 100)}%</span>
        <input type="range" min="0.1" max="1" step="0.05" value={info.opacity} onchange={(e) => change({ opacity: Number((e.target as HTMLInputElement).value) })} />
      </label>
      <label class="field">
        <span>{info.kind === "FreeText" ? "Text" : "Comment"}</span>
        <textarea class="input" rows="4" bind:value={contents} onblur={() => contents !== info?.contents && change({ contents })} data-testid="annot-contents"></textarea>
      </label>
      <div class="muted small">{info.author}{info.modified ? ` · ${info.modified}` : ""}</div>
      <button class="btn outline danger" onclick={del} data-testid="annot-delete"><Icon name="delete" size={16} /> Delete</button>
    </div>
  </aside>
{/if}

<style>
  .props {
    width: 250px;
    flex: none;
    background: var(--surface-2);
    border-left: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    overflow: auto;
  }
  .head {
    display: flex;
    align-items: center;
    padding: 10px 10px 6px 14px;
  }
  .body {
    padding: 4px 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .sws {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .sw {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 1px solid var(--border-strong);
    padding: 0;
  }
  .sw.on {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .sw.none {
    background: linear-gradient(135deg, transparent 45%, var(--danger) 45%, var(--danger) 55%, transparent 55%), var(--surface);
  }
  input[type="color"] {
    width: 24px;
    height: 24px;
    border: 0;
    padding: 0;
    background: transparent;
  }
  input[type="range"] {
    accent-color: var(--accent);
  }
</style>
