<script lang="ts">
  import { api, type AnnotInfo } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { run } from "../lib/actions.svelte";
  import Icon from "../app/Icon.svelte";

  let { tab }: { tab: DocTab } = $props();
  let list = $state<AnnotInfo[] | null>(null);
  let filter = $state("");
  let kind = $state("all");

  $effect(() => {
    void tab.epoch;
    api.annotsAll(tab.id).then((a) => (list = a)).catch(() => (list = []));
  });

  const kinds = $derived([...new Set((list ?? []).map((a) => a.kind))].sort());
  const shown = $derived(
    (list ?? []).filter((a) => (kind === "all" || a.kind === kind) && (!filter || `${a.contents} ${a.author}`.toLowerCase().includes(filter.toLowerCase()))),
  );

  const label: Record<string, string> = {
    Text: "Note", FreeText: "Text box", Highlight: "Highlight", Underline: "Underline", StrikeOut: "Strikethrough", Squiggly: "Squiggly",
    Ink: "Drawing", Square: "Rectangle", Circle: "Ellipse", Line: "Line", Polygon: "Polygon", PolyLine: "Polyline", Stamp: "Stamp", Redact: "Redaction mark", Caret: "Insert", FileAttachment: "Attachment",
  };

  function jump(a: AnnotInfo) {
    tab.selected = { page: a.page, id: a.id };
    tab.go(a.page, Math.max(0, a.rect[1] - 40));
  }
</script>

<div class="comments" data-testid="comments">
  <div class="head">
    <span class="grow">Comments {list ? `(${list.length})` : ""}</span>
  </div>
  <div class="filters">
    <input class="input" placeholder="Filter" bind:value={filter} />
    <select class="select" bind:value={kind}>
      <option value="all">All</option>
      {#each kinds as k}<option value={k}>{label[k] ?? k}</option>{/each}
    </select>
  </div>
  <div class="list">
    {#if list && !shown.length}
      <p class="muted pad">{list.length ? "Nothing matches." : "No comments yet. Use the Comment mode to add some."}</p>
    {/if}
    {#each shown as a (a.page + ":" + a.id)}
      <div class="c" class:on={tab.selected?.id === a.id && tab.selected?.page === a.page} role="button" tabindex="0" onclick={() => jump(a)} onkeydown={(e) => e.key === "Enter" && jump(a)} data-testid="comment-item">
        <div class="top">
          <span class="sw" style:background={a.color ?? "#999"}></span>
          <span class="k">{label[a.kind] ?? a.kind}</span>
          <span class="muted small">p. {tab.label(a.page)}</span>
          <button class="btn icon sm del" title="Delete" onclick={(e) => { e.stopPropagation(); run(tab, () => api.annotDelete(tab.id, a.page, a.id)); }}>
            <Icon name="delete" size={14} />
          </button>
        </div>
        {#if a.contents}<div class="txt">{a.contents}</div>{/if}
        <div class="muted small">{a.author}{a.author && a.modified ? " · " : ""}{a.modified}</div>
      </div>
    {/each}
  </div>
</div>

<style>
  .comments {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .head {
    display: flex;
    padding: 10px 12px 6px;
    font-weight: 600;
  }
  .filters {
    display: flex;
    gap: 6px;
    padding: 0 10px 8px;
  }
  .filters .input {
    flex: 1;
    min-width: 0;
    height: 28px;
  }
  .filters .select {
    height: 28px;
    width: 90px;
  }
  .list {
    flex: 1;
    overflow: auto;
    padding: 0 8px 12px;
  }
  .pad {
    padding: 0 4px;
  }
  .c {
    padding: 8px 10px;
    border-radius: var(--radius);
    margin-bottom: 4px;
    background: var(--surface);
    box-shadow: 0 0 0 1px var(--border);
    cursor: default;
  }
  .c:hover {
    background: var(--surface-3);
  }
  .c.on {
    box-shadow: 0 0 0 2px var(--accent);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .sw {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    flex: none;
  }
  .k {
    font-weight: 600;
    flex: 1;
  }
  .del {
    opacity: 0;
  }
  .c:hover .del {
    opacity: 1;
  }
  .txt {
    margin: 4px 0;
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }
</style>
