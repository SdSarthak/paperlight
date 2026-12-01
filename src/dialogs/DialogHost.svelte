<script lang="ts">
  import type { Component } from "svelte";
  import { dialogs, closeDialog, type DialogSpec } from "../lib/actions.svelte";

  // Every dialog is its own chunk, loaded the first time it is opened.
  const loaders: Record<string, () => Promise<{ default: Component<any> }>> = {
    confirm: () => import("./Confirm.svelte"),
    password: () => import("./Password.svelte"),
    print: () => import("./Print.svelte"),
    export: () => import("./Export.svelte"),
    create: () => import("./Create.svelte"),
    url: () => import("./Url.svelte"),
    protect: () => import("./Protect.svelte"),
    compress: () => import("./Compress.svelte"),
    ocr: () => import("./Ocr.svelte"),
    properties: () => import("./DocProperties.svelte"),
    settings: () => import("./Settings.svelte"),
    stamp: () => import("./StampDialog.svelte"),
    split: () => import("./Split.svelte"),
    insert: () => import("./Insert.svelte"),
    "search-redact": () => import("./SearchRedact.svelte"),
    signature: () => import("./Signature.svelte"),
    link: () => import("./LinkDialog.svelte"),
    crop: () => import("./Crop.svelte"),
  };
  const cache = new Map<string, Component<any>>();
  let loaded = $state(0);

  $effect(() => {
    for (const d of dialogs.stack) {
      if (!cache.has(d.name) && loaders[d.name]) {
        loaders[d.name]().then((m) => {
          cache.set(d.name, m.default);
          loaded++;
        });
      }
    }
  });

  // Escape always closes the topmost dialog, wherever the focus is.
  $effect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || !dialogs.stack.length) return;
      e.preventDefault();
      e.stopPropagation();
      closeDialog(dialogs.stack[dialogs.stack.length - 1], undefined);
    };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  });

  function get(d: DialogSpec) {
    void loaded;
    return cache.get(d.name);
  }
</script>

{#each dialogs.stack as d (d)}
  {@const C = get(d)}
  {#if C}
    <C {...d.props} close={(v?: unknown) => closeDialog(d, v)} />
  {/if}
{/each}
