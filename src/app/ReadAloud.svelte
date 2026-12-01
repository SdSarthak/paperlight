<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";
  import { readAloudState as r, play, pause, stop, skip, loadVoices } from "../lib/readaloud.svelte";

  onMount(() => {
    loadVoices();
    speechSynthesis.onvoiceschanged = loadVoices;
    play();
    return () => stop();
  });
</script>

<div class="ra pop" data-testid="read-aloud">
  <div class="row">
    <button class="btn icon" title="Previous sentence" onclick={() => skip(-1)}><Icon name="arrow_previous" /></button>
    {#if r.playing}
      <button class="btn icon" title="Pause" onclick={pause} data-testid="ra-pause"><Icon name="subtract" /></button>
    {:else}
      <button class="btn icon" title="Play" onclick={play} data-testid="ra-play"><Icon name="speaker_2" /></button>
    {/if}
    <button class="btn icon" title="Next sentence" onclick={() => skip(1)}><Icon name="arrow_next" /></button>
    <select class="select" bind:value={r.voice} title="Voice">
      {#each r.voices as v}<option value={v.name}>{v.name.replace("Microsoft ", "")}</option>{/each}
    </select>
    <select class="select rate" bind:value={r.rate} title="Speed">
      {#each [0.75, 1, 1.25, 1.5, 2] as v}<option value={v}>{v}×</option>{/each}
    </select>
    <button class="btn icon" title="Close" onclick={() => { stop(); r.on = false; }}><Icon name="dismiss" size={16} /></button>
  </div>
  <div class="sentence" data-testid="ra-sentence" data-index={r.index}>{r.sentence || "…"}</div>
  <div class="muted small">Page {r.page + 1} · sentence {Math.min(r.index + 1, r.total)} of {r.total}</div>
</div>

<style>
  .ra {
    position: fixed;
    left: 50%;
    bottom: 22px;
    transform: translateX(-50%);
    width: min(560px, 90vw);
    padding: 8px 12px 10px;
    z-index: 1500;
  }
  .select {
    height: 30px;
    max-width: 210px;
  }
  .rate {
    width: 70px;
  }
  .sentence {
    margin: 6px 2px 2px;
    padding: 6px 8px;
    background: var(--accent-soft);
    border-radius: var(--radius);
    max-height: 4.5em;
    overflow: hidden;
  }
</style>
