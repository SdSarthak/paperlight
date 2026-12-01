<script lang="ts">
  import { api, type LinkInfo } from "../lib/ipc";
  import type { DocTab } from "../lib/state.svelte";
  import { openLink } from "../lib/actions.svelte";

  let { tab, page, scale }: { tab: DocTab; page: number; scale: number } = $props();
  let links = $state<LinkInfo[]>([]);

  $effect(() => {
    const rev = tab.revs[page];
    void tab.epoch;
    const c = tab.cached(tab.links, page);
    if (c) {
      links = c;
      return;
    }
    let live = true;
    api
      .links(tab.id, page)
      .then((d) => {
        tab.links.set(page, { rev, data: d });
        if (live) links = d;
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  });

  function follow(l: LinkInfo, e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (l.page !== null) {
      tab.pushHistory(tab.page, 0);
      tab.go(l.page, l.y ?? undefined);
    } else if (l.uri) openLink(l.uri);
  }
</script>

{#each links as l}
  <a
    class="link"
    href="#link"
    title={l.page !== null ? `Go to page ${tab.label(l.page)}` : l.uri ?? ""}
    style:left="{l.rect[0] * scale}px"
    style:top="{l.rect[1] * scale}px"
    style:width="{(l.rect[2] - l.rect[0]) * scale}px"
    style:height="{(l.rect[3] - l.rect[1]) * scale}px"
    onclick={(e) => follow(l, e)}
    onmousedown={(e) => e.stopPropagation()}
    draggable="false"
    data-testid="link"
  ></a>
{/each}

<style>
  .link {
    position: absolute;
    z-index: 5;
    cursor: pointer;
    border-radius: 2px;
  }
  .link:hover {
    background: rgba(0, 103, 192, 0.12);
    outline: 1px solid rgba(0, 103, 192, 0.35);
  }
</style>
