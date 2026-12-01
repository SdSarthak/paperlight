<script lang="ts">
  import { onMount } from "svelte";
  import { open as openNative } from "@tauri-apps/plugin-dialog";
  import Modal from "./Modal.svelte";
  import Icon from "../app/Icon.svelte";
  import { api, type SavedSignature } from "../lib/ipc";
  import { fail } from "../lib/actions.svelte";

  let { pick = false, kind = "signature", close }: { pick?: boolean; kind?: string; close: (v?: unknown) => void } = $props();
  let saved = $state<SavedSignature[]>([]);
  let tabSel = $state<"saved" | "draw" | "type" | "image">("saved");
  let color = $state("#1a1a6e");
  let typed = $state("");
  let fontName = $state("Segoe Script");
  let imgPng = $state("");

  onMount(() => {
    api.signaturesGet().then((s) => {
      saved = s.filter((x) => x.kind === (kind === "initials" ? "initials" : "signature"));
      if (!saved.length) tabSel = "draw";
    }).catch(() => {});
  });

  // ---------- drawing ----------
  let canvas = $state<HTMLCanvasElement>();
  let strokes: [number, number][][] = [];
  let curStroke: [number, number][] | null = null;
  const W = 480, H = 160;
  function redraw() {
    const c = canvas?.getContext("2d");
    if (!c || !canvas) return;
    c.clearRect(0, 0, W, H);
    c.strokeStyle = color;
    c.lineWidth = 2.4;
    c.lineCap = "round";
    c.lineJoin = "round";
    for (const s of strokes) {
      c.beginPath();
      s.forEach(([x, y], i) => (i ? c.lineTo(x, y) : c.moveTo(x, y)));
      c.stroke();
    }
  }
  function pdown(e: PointerEvent) {
    try { canvas!.setPointerCapture(e.pointerId); } catch {}
    curStroke = [[e.offsetX, e.offsetY]];
    strokes.push(curStroke);
  }
  function pmove(e: PointerEvent) {
    if (!curStroke) return;
    curStroke.push([e.offsetX, e.offsetY]);
    redraw();
  }
  function pup() {
    curStroke = null;
  }
  function clearDraw() {
    strokes = [];
    redraw();
  }

  function normalised(): { strokes: [number, number][][]; aspect: number } | null {
    const pts = strokes.flat();
    if (pts.length < 2) return null;
    const xs = pts.map((p) => p[0]);
    const ys = pts.map((p) => p[1]);
    const [x0, y0, x1, y1] = [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
    const w = Math.max(1, x1 - x0);
    const h = Math.max(1, y1 - y0);
    return { strokes: strokes.map((s) => s.map(([x, y]) => [(x - x0) / w, (y - y0) / h] as [number, number])), aspect: w / h };
  }

  function typedPng(): { png: string; aspect: number } | null {
    if (!typed.trim()) return null;
    const c = document.createElement("canvas");
    const ctx = c.getContext("2d")!;
    const fs = 96;
    ctx.font = `${fs}px "${fontName}", cursive`;
    const w = Math.ceil(ctx.measureText(typed).width) + 24;
    const h = Math.ceil(fs * 1.5);
    c.width = w;
    c.height = h;
    ctx.font = `${fs}px "${fontName}", cursive`;
    ctx.fillStyle = color;
    ctx.textBaseline = "middle";
    ctx.fillText(typed, 12, h / 2);
    return { png: c.toDataURL("image/png"), aspect: w / h };
  }

  async function pickImage() {
    const p = await openNative({ multiple: false, filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg"] }] });
    if (!p || Array.isArray(p)) return;
    // show it through an <img> loaded from a blob is not possible without fs access:
    // the backend embeds the file by path; keep the path in the PNG field with a marker.
    imgPng = `path:${p}`;
  }

  async function useCurrent(save: boolean) {
    let sig: SavedSignature | null = null;
    const id = `${Date.now()}`;
    const k = kind === "initials" ? "initials" : "signature";
    if (tabSel === "draw") {
      const n = normalised();
      if (!n) return;
      sig = { id, kind: k, mode: "ink", strokes: n.strokes, aspect: n.aspect, png: "", color };
    } else if (tabSel === "type") {
      const t = typedPng();
      if (!t) return;
      sig = { id, kind: k, mode: "image", strokes: [], aspect: t.aspect, png: t.png, color };
    } else if (tabSel === "image" && imgPng) {
      sig = { id, kind: k, mode: "image", strokes: [], aspect: 3, png: imgPng, color };
    }
    if (!sig) return;
    if (save) {
      try {
        const all = await api.signaturesGet();
        await api.signaturesSet([...all, sig]);
      } catch (e) {
        fail(e);
      }
    }
    close(pick ? sig : "ok");
  }

  async function remove(s: SavedSignature) {
    const all = (await api.signaturesGet()).filter((x) => x.id !== s.id);
    await api.signaturesSet(all);
    saved = saved.filter((x) => x.id !== s.id);
  }

  function preview(s: SavedSignature) {
    if (s.mode === "image" && s.png.startsWith("data:")) return null;
    return s.strokes.map((st) => st.map(([u, v]) => `${u * 200 + 10},${v * (200 / Math.max(0.5, s.aspect)) + 10}`).join(" "));
  }
</script>

<Modal title={kind === "initials" ? "Initials" : "Signature"} onclose={() => close(undefined)} width={560} testid="dialog-signature">
  <div class="tabs">
    {#each [["saved", "Saved"], ["draw", "Draw"], ["type", "Type"], ["image", "Image"]] as [id, l]}
      <button class:on={tabSel === id} onclick={() => { tabSel = id as typeof tabSel; if (id === "draw") setTimeout(redraw, 0); }} data-testid="sig-tab-{id}">{l}</button>
    {/each}
  </div>
  {#if tabSel === "saved"}
    {#if saved.length}
      <div class="saved">
        {#each saved as s}
          <div class="sv">
            <button class="svb" onclick={() => close(pick ? s : "ok")} data-testid="sig-saved">
              {#if s.mode === "image" && s.png.startsWith("data:")}
                <img src={s.png} alt="Signature" />
              {:else if s.mode === "image"}
                <span class="muted small">Image signature</span>
              {:else}
                <svg viewBox="0 0 220 {200 / Math.max(0.5, s.aspect) + 20}" width="200" height="70">
                  {#each preview(s) ?? [] as pts}<polyline points={pts} fill="none" stroke={s.color} stroke-width="2.4" stroke-linecap="round" />{/each}
                </svg>
              {/if}
            </button>
            <button class="btn icon sm" title="Delete" onclick={() => remove(s)}><Icon name="delete" size={14} /></button>
          </div>
        {/each}
      </div>
    {:else}
      <p class="muted">No saved {kind === "initials" ? "initials" : "signatures"} yet.</p>
    {/if}
  {:else if tabSel === "draw"}
    <canvas bind:this={canvas} width={W} height={H} class="pad" onpointerdown={pdown} onpointermove={pmove} onpointerup={pup} data-testid="sig-canvas"></canvas>
    <div class="row"><button class="btn sm" onclick={clearDraw}>Clear</button><span class="grow"></span><input type="color" bind:value={color} onchange={redraw} /></div>
  {:else if tabSel === "type"}
    <!-- svelte-ignore a11y_autofocus -->
    <input class="input big" bind:value={typed} placeholder="Your name" autofocus style:font-family={`"${fontName}", cursive`} style:color={color} data-testid="sig-typed" />
    <div class="row">
      <select class="select" bind:value={fontName}>
        {#each ["Segoe Script", "Ink Free", "Lucida Handwriting", "Brush Script MT", "Segoe Print"] as f}<option value={f}>{f}</option>{/each}
      </select>
      <input type="color" bind:value={color} />
    </div>
  {:else}
    <button class="btn outline" onclick={pickImage}>Choose an image of your signature…</button>
    {#if imgPng}<p class="small muted">{imgPng.slice(5)}</p>{/if}
  {/if}
  {#snippet footer()}
    <button class="btn outline" onclick={() => close(undefined)}>Cancel</button>
    {#if tabSel !== "saved"}
      <button class="btn outline" onclick={() => useCurrent(false)} data-testid="sig-use-once">Use once</button>
      <button class="btn primary" onclick={() => useCurrent(true)} data-testid="sig-save-use">Save &amp; use</button>
    {/if}
  {/snippet}
</Modal>

<style>
  .tabs {
    display: flex;
    gap: 4px;
    border-bottom: 1px solid var(--border);
  }
  .tabs button {
    border: 0;
    background: transparent;
    padding: 8px 14px;
    border-bottom: 2px solid transparent;
  }
  .tabs button.on {
    border-bottom-color: var(--accent);
    font-weight: 600;
  }
  .pad {
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius-l);
    background: #fff;
    touch-action: none;
    cursor: crosshair;
    width: 100%;
  }
  .big {
    height: 64px;
    font-size: 34px;
    background: #fff;
  }
  .saved {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .sv {
    display: flex;
    align-items: flex-start;
  }
  .svb {
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
    background: #fff;
    padding: 6px;
    min-width: 200px;
    min-height: 70px;
  }
  .svb:hover {
    border-color: var(--accent);
  }
  .svb img {
    max-width: 200px;
    max-height: 70px;
  }
  input[type="color"] {
    width: 32px;
    height: 28px;
    border: 0;
    padding: 0;
    background: transparent;
  }
</style>
