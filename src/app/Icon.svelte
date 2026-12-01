<script lang="ts">
  import { icons } from "../lib/icons";
  let { name, size = 20, class: cls = "" }: { name: string; size?: number; class?: string } = $props();
  // Icons are our own bundled SVG files (never document content), so injecting them is safe.
  const svg = $derived((icons[name] ?? "").replace("<svg ", `<svg width="${size}" height="${size}" fill="currentColor" aria-hidden="true" `));
</script>

<span class="icon {cls}" style:width="{size}px" style:height="{size}px">{@html svg}</span>

<style>
  .icon {
    display: inline-flex;
    flex: none;
    line-height: 0;
  }
  .icon :global(svg) {
    display: block;
  }
</style>
