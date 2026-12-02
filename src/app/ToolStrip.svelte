<script lang="ts">
  import Icon from "./Icon.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";
  import { ui, type DocTab, type Tool } from "../lib/state.svelte";
  import * as A from "../lib/actions.svelte";
  import { runCommand } from "../lib/commands";
  import { open as openNative } from "@tauri-apps/plugin-dialog";
  import { api } from "../lib/ipc";

  let { tab }: { tab: DocTab } = $props();

  type Item = { tool?: Tool; cmd?: string; run?: () => void; icon: string; label: string; tip?: string; testid?: string } | "sep";

  const STAMPS = ["Approved", "NotApproved", "Draft", "Final", "Confidential", "ForComment", "ForPublicRelease", "NotForPublicRelease", "Experimental", "Expired", "Sold", "TopSecret", "AsIs", "Departmental"];
  const SWATCHES = ["#ffd400", "#7cd06b", "#5ac8fa", "#ff7eb6", "#ff9f40", "#e5484d", "#2f6fed", "#8e5cf7", "#1a1a1c", "#ffffff"];

  async function pickImage(tool: Tool) {
    const p = await openNative({ multiple: false, filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff"] }] });
    if (!p || Array.isArray(p)) return;
    try {
      const [w, h] = await api.imageSize(p);
      ui.pendingImage = { path: p, w, h };
      ui.tool = tool;
    } catch (e) {
      A.fail(e);
    }
  }

  const items = $derived.by((): Item[] => {
    switch (ui.mode) {
      case "comment":
        return [
          { tool: "highlight", icon: "highlight", label: "Highlight" },
          { tool: "underline", icon: "text_underline", label: "Underline" },
          { tool: "strikeout", icon: "text_strikethrough", label: "Strikethrough" },
          { tool: "squiggly", icon: "ink_stroke", label: "Squiggly" },
          "sep",
          { tool: "note", icon: "note_edit", label: "Sticky note" },
          { tool: "freetext", icon: "textbox", label: "Text box" },
          "sep",
          { tool: "pen", icon: "pen", label: "Pen" },
          { tool: "eraser", icon: "eraser", label: "Eraser", tip: "Eraser: click or drag over pen strokes" },
          "sep",
          { tool: "rect", icon: "rectangle_landscape", label: "Rectangle" },
          { tool: "ellipse", icon: "circle", label: "Ellipse" },
          { tool: "line", icon: "line", label: "Line" },
          { tool: "arrow", icon: "arrow_up_right", label: "Arrow" },
          { tool: "polygon", icon: "shapes", label: "Polygon (double-click to finish)" },
          "sep",
          { tool: "stamp", icon: "approvals_app", label: "Stamp" },
          { run: () => pickImage("image-stamp"), icon: "image_add", label: "Image stamp", testid: "tool-image-stamp" },
        ];
      case "fill":
        return [
          { tool: "fill-text", icon: "text_add", label: "Add text" },
          { tool: "check", icon: "checkmark", label: "Check mark" },
          { tool: "cross", icon: "dismiss", label: "Cross" },
          { tool: "dot", icon: "circle_small", label: "Dot" },
          { tool: "date", icon: "calendar_ltr", label: "Date" },
          { tool: "eraser", icon: "eraser", label: "Eraser", tip: "Eraser: click or drag over marks and pen strokes" },
          "sep",
          { tool: "signature", icon: "signature", label: "Sign" },
          { tool: "initials", icon: "draw_text", label: "Initials" },
          "sep",
          { cmd: "form.reset", icon: "arrow_undo", label: "Clear form" },
          { cmd: "protect.flatten", icon: "square_multiple", label: "Flatten" },
        ];
      case "edit":
        return [
          { tool: "edit-text", icon: "text_edit_style", label: "Edit text" },
          { tool: "add-text", icon: "text_add", label: "Add text" },
          { run: () => pickImage("add-image"), icon: "image_add", label: "Add image", testid: "tool-add-image" },
          { tool: "edit-image", icon: "image", label: "Edit / delete image" },
          { tool: "link", icon: "link", label: "Links" },
          "sep",
          { cmd: "content.header", icon: "document_header", label: "Header" },
          { cmd: "content.footer", icon: "document_footer", label: "Footer" },
          { cmd: "content.pagenumbers", icon: "document_page_number", label: "Page numbers" },
          { cmd: "content.watermark", icon: "text_font", label: "Watermark" },
          "sep",
          { tool: "crop", icon: "crop", label: "Crop" },
        ];
      case "convert":
        return [
          { cmd: "convert.word", icon: "document_text", label: "Word" },
          { cmd: "convert.excel", icon: "table", label: "Excel" },
          { cmd: "convert.ppt", icon: "slide_text", label: "PowerPoint" },
          { cmd: "convert.image", icon: "image", label: "Images" },
          { cmd: "convert.text", icon: "document_bullet_list", label: "Text" },
          { cmd: "convert.html", icon: "code", label: "HTML" },
          { cmd: "convert.extractimages", icon: "image_multiple", label: "Extract images" },
          "sep",
          { cmd: "convert.create", icon: "document_add", label: "Create PDF" },
          { cmd: "convert.combine", icon: "document_multiple", label: "Combine" },
          { cmd: "convert.web", icon: "globe", label: "Web page" },
          "sep",
          { cmd: "convert.compress", icon: "arrow_minimize", label: "Compress" },
          { cmd: "convert.ocr", icon: "scan_text", label: "OCR" },
        ];
      case "protect":
        return [
          { cmd: "protect.password", icon: "lock_closed", label: "Password" },
          { cmd: "protect.unlock", icon: "lock_open", label: "Remove password" },
          "sep",
          { tool: "redact-area", icon: "rectangle_landscape", label: "Redact area" },
          { tool: "redact-text", icon: "text_strikethrough", label: "Redact text" },
          { cmd: "protect.searchredact", icon: "document_search", label: "Find & redact" },
          { cmd: "protect.apply", icon: "shield_checkmark", label: "Apply redactions" },
          "sep",
          { cmd: "protect.sanitize", icon: "shield_lock", label: "Remove hidden info" },
          { cmd: "protect.flatten", icon: "square_multiple", label: "Flatten" },
        ];
      default:
        return [];
    }
  });

  const markupTool = $derived(["highlight", "underline", "strikeout", "squiggly"].includes(ui.tool));
  const strokeTool = $derived(["pen", "rect", "ellipse", "line", "arrow", "polygon"].includes(ui.tool));
  const textTool = $derived(["freetext", "fill-text", "add-text", "date"].includes(ui.tool));
  const showOptions = $derived(markupTool || strokeTool || textTool || ui.tool === "note" || ui.tool === "stamp");

  const currentColor = $derived(markupTool || ui.tool === "note" ? ui.color : textTool ? ui.textColor : ui.strokeColor);
  function setColor(c: string) {
    if (markupTool || ui.tool === "note") ui.color = c;
    else if (textTool) ui.textColor = c;
    else ui.strokeColor = c;
  }

  // Labels next to the icons only when the whole row fits; otherwise icons alone (tooltips keep
  // the names). Measured, not guessed from the window width: the Comment strip has far more tools
  // than Convert, and labels that do not fit would overlap.
  let stripEl = $state<HTMLDivElement>();
  let compact = $state(false);
  let overflowing = $state(false); // even icons alone do not fit: thin scrollbar + wheel scrolls sideways
  let needed = 0; // strip width with labels, measured while they were shown
  function fit() {
    if (!stripEl) return;
    if (!compact) needed = stripEl.scrollWidth;
    compact = needed > stripEl.clientWidth + 1;
    requestAnimationFrame(() => {
      if (stripEl) overflowing = compact && stripEl.scrollWidth > stripEl.clientWidth + 1;
    });
  }
  function wheel(e: WheelEvent) {
    if (!overflowing || !stripEl || Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
    stripEl.scrollLeft += e.deltaY;
    e.preventDefault();
  }
  $effect(() => {
    items; // a different tool set: measure again with labels shown
    compact = false;
    requestAnimationFrame(fit);
  });
  $effect(() => {
    if (!stripEl) return;
    const ro = new ResizeObserver(() => requestAnimationFrame(fit)); // next frame: no ResizeObserver loop
    ro.observe(stripEl);
    return () => ro.disconnect();
  });

  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  function stampMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = { x: r.left, y: r.bottom + 4, items: STAMPS.map((s) => ({ label: s.replace(/([a-z])([A-Z])/g, "$1 $2"), checked: ui.stamp === s, run: () => { ui.stamp = s; ui.tool = "stamp"; } })) };
  }
</script>

<div class="strip" class:compact class:overflowing bind:this={stripEl} onwheel={wheel} data-testid="toolstrip">
  {#each items as it}
    {#if it === "sep"}
      <span class="sep"></span>
    {:else}
      <button
        class="btn tool"
        class:on={!!it.tool && ui.tool === it.tool}
        title={it.tip ?? it.label}
        data-testid={it.testid ?? (it.tool ? `tool-${it.tool}` : `cmd-${it.cmd}`)}
        onclick={(e) => {
          if (it.tool === "stamp") return stampMenu(e);
          if (it.tool) A.setTool(it.tool);
          else if (it.cmd) runCommand(it.cmd);
          else it.run?.();
        }}
      >
        <Icon name={it.icon} size={18} />
        <span class="lbl">{it.label}</span>
      </button>
    {/if}
  {/each}

  {#if showOptions}
    <span class="sep"></span>
    <div class="opts">
      {#each SWATCHES as c}
        <button class="sw" class:on={currentColor.toLowerCase() === c} style:background={c} title={c} onclick={() => setColor(c)} aria-label="Colour {c}"></button>
      {/each}
      <input type="color" class="custom" value={currentColor} oninput={(e) => setColor((e.target as HTMLInputElement).value)} title="Custom colour" />
      {#if strokeTool}
        <label class="row small" title="Line width">
          <Icon name="line" size={16} />
          <input type="range" min="0.5" max="12" step="0.5" bind:value={ui.width} />
        </label>
      {/if}
      {#if strokeTool || markupTool}
        <label class="row small" title="Opacity">
          <span class="muted">{Math.round(ui.opacity * 100)}%</span>
          <input type="range" min="0.1" max="1" step="0.05" bind:value={ui.opacity} />
        </label>
      {/if}
      {#if textTool}
        <select class="select sm" bind:value={ui.font} title="Font">
          <option value="sans">Sans</option>
          <option value="serif">Serif</option>
          <option value="mono">Mono</option>
        </select>
        <input class="input sz" type="number" min="4" max="144" bind:value={ui.fontSize} title="Font size" />
      {/if}
    </div>
  {/if}
</div>

{#if menu}
  <Menu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} width={220} />
{/if}

<style>
  .strip {
    height: var(--strip-h);
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 0 8px 4px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .strip::-webkit-scrollbar {
    display: none;
  }
  .tool {
    height: 32px;
    padding: 0 8px;
    gap: 6px;
    flex: none; /* never squeeze: a squeezed button spills its label, and hides the real overflow */
  }
  .strip.overflowing {
    scrollbar-width: thin;
  }
  .lbl {
    font-size: 12.5px;
  }
  @media (max-width: 1350px) {
    .lbl {
      display: none;
    }
    .tool {
      width: 34px;
      padding: 0;
    }
  }
  .compact .lbl {
    display: none;
  }
  .compact .tool {
    width: 34px;
    padding: 0;
  }
  .opts {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .sw {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 1px solid var(--border-strong);
    padding: 0;
  }
  .sw.on {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .custom {
    width: 22px;
    height: 22px;
    border: 0;
    padding: 0;
    background: transparent;
  }
  input[type="range"] {
    width: 80px;
    accent-color: var(--accent);
  }
  .select.sm,
  .sz {
    height: 28px;
  }
  .sz {
    width: 56px;
  }
</style>
