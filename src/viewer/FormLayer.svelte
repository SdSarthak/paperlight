<script lang="ts">
  import { api, type FieldInfo } from "../lib/ipc";
  import { ui, type DocTab } from "../lib/state.svelte";
  import { applyChanged, fail, showDialog } from "../lib/actions.svelte";

  let { tab, page, scale }: { tab: DocTab; page: number; scale: number } = $props();
  let fields = $state<FieldInfo[]>([]);
  let focused = $state<number | null>(null);
  let drafts = $state<Record<number, string>>({});

  $effect(() => {
    const rev = tab.revs[page];
    void tab.epoch;
    const c = tab.cached(tab.fields, page);
    if (c) {
      fields = c;
      return;
    }
    let live = true;
    api
      .fieldsPage(tab.id, page)
      .then((d) => {
        tab.fields.set(page, { rev, data: d });
        if (live) fields = d;
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  });

  async function setValue(f: FieldInfo, value: string, values?: string[]) {
    if (f.readonly) return;
    try {
      const r = await api.fieldSet(tab.id, page, f.id, value, values ?? null);
      applyChanged(tab, r);
      fields = r.value;
      tab.fields.set(page, { rev: tab.revs[page], data: r.value });
    } catch (e) {
      fail(e);
    }
  }

  function box(f: FieldInfo) {
    const [x0, y0, x1, y1] = f.rect;
    return `left:${x0 * scale}px;top:${y0 * scale}px;width:${(x1 - x0) * scale}px;height:${(y1 - y0) * scale}px`;
  }
  function fontPx(f: FieldInfo) {
    const h = (f.rect[3] - f.rect[1]) * scale;
    const auto = Math.min(h * 0.62, 14 * scale);
    return f.font_size > 0 ? f.font_size * scale : f.multiline ? Math.min(12 * scale, auto) : auto;
  }

  function commitText(f: FieldInfo) {
    focused = null;
    const v = drafts[f.id];
    if (v !== undefined && v !== f.value) setValue(f, v);
    delete drafts[f.id];
  }

  async function signField(f: FieldInfo) {
    if (ui.mode !== "fill") {
      ui.mode = "fill";
    }
    const sig = await showDialog<{ mode: string; png: string; strokes: [number, number][][]; color: string } | undefined>("signature", { pick: true });
    if (!sig) return;
    try {
      const [x0, y0, x1, y1] = f.rect;
      const r =
        sig.mode === "ink" && sig.strokes.length
          ? await api.annotCreate(tab.id, page, { type: "ink", strokes: sig.strokes.map((s) => s.map(([u, v]) => [x0 + u * (x1 - x0), y0 + v * (y1 - y0)] as [number, number])), color: sig.color || "#1a1a6e", width: 1.4, opacity: 1 })
          : await api.annotCreate(tab.id, page, { type: "image", rect: f.rect, ...(sig.png.startsWith("path:") ? { path: sig.png.slice(5) } : { png_base64: sig.png }), contents: "Signature" });
      applyChanged(tab, r);
    } catch (e) {
      fail(e);
    }
  }

  // Fill & Sign is for filling forms: its fields work whatever tool is active (they sit above the
  // drawing layer, so a click on a field fills it and a click elsewhere uses the tool).
  const interactive = $derived(ui.tool === "select" || ui.tool === "hand" || ui.mode === "view" || ui.mode === "fill");
</script>

{#if interactive}
  {#each fields as f (f.id)}
    {#if f.kind === "text"}
      {#if f.multiline}
        <textarea
          class="pf"
          class:focus={focused === f.id}
          style="{box(f)};font-size:{fontPx(f)}px"
          value={drafts[f.id] ?? f.value}
          readonly={f.readonly}
          maxlength={f.max_len ?? undefined}
          onfocus={() => (focused = f.id)}
          oninput={(e) => (drafts[f.id] = (e.target as HTMLTextAreaElement).value)}
          onblur={() => commitText(f)}
          title={f.name}
          data-testid="field-text"
          data-name={f.name}
        ></textarea>
      {:else}
        <input
          class="pf"
          class:focus={focused === f.id}
          type={f.password ? "password" : "text"}
          style="{box(f)};font-size:{fontPx(f)}px;text-align:{['left', 'center', 'right'][f.align] ?? 'left'}"
          value={drafts[f.id] ?? f.value}
          readonly={f.readonly}
          maxlength={f.max_len ?? undefined}
          onfocus={() => (focused = f.id)}
          oninput={(e) => (drafts[f.id] = (e.target as HTMLInputElement).value)}
          onblur={() => commitText(f)}
          onkeydown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
          title={f.name}
          data-testid="field-text"
          data-name={f.name}
        />
      {/if}
    {:else if f.kind === "checkbox" || f.kind === "radio"}
      <button
        class="pf toggle"
        style={box(f)}
        title={f.name}
        disabled={f.readonly}
        aria-pressed={f.value !== "Off" && f.value !== ""}
        onclick={() => {
          const on = f.on_state ?? "Yes";
          const checked = f.value === on;
          setValue(f, f.kind === "radio" ? on : checked ? "Off" : on);
        }}
        data-testid="field-{f.kind}"
        data-name={f.name}
      ></button>
    {:else if f.kind === "combo" || f.kind === "list"}
      <select
        class="pf"
        class:focus={focused === f.id}
        style="{box(f)};font-size:{fontPx(f)}px"
        multiple={f.multiselect}
        disabled={f.readonly}
        onfocus={() => (focused = f.id)}
        onblur={() => (focused = null)}
        onchange={(e) => {
          const el = e.target as HTMLSelectElement;
          if (f.multiselect) {
            const vals = Array.from(el.selectedOptions).map((o) => o.value);
            setValue(f, vals[0] ?? "", vals);
          } else setValue(f, el.value);
        }}
        title={f.name}
        data-testid="field-choice"
        data-name={f.name}
      >
        {#each f.options as [exp, label]}
          <option value={exp} selected={f.multiselect ? f.selected.includes(exp) : f.value === exp}>{label}</option>
        {/each}
      </select>
    {:else if f.kind === "signature" && !f.signed}
      <button class="pf sig" style={box(f)} title="Sign here" onclick={() => signField(f)} data-testid="field-signature">Sign here</button>
    {/if}
  {/each}
{/if}

<style>
  .pf {
    position: absolute;
    z-index: 6;
    margin: 0;
    padding: 0 2px;
    border: 0;
    border-radius: 0;
    background: var(--field-tint);
    color: transparent;
    caret-color: #000;
    outline: none;
    font-family: Helvetica, Arial, sans-serif;
    resize: none;
  }
  .pf:hover {
    background: var(--field-tint-hover);
  }
  .pf.focus {
    background: #fff;
    color: #000;
    box-shadow: 0 0 0 2px var(--accent);
  }
  select.pf {
    appearance: none;
  }
  select.pf option {
    color: #000;
    background: #fff;
  }
  .toggle {
    cursor: pointer;
  }
  .sig {
    color: var(--accent);
    font-size: 11px;
    border: 1px dashed var(--accent);
  }
</style>
