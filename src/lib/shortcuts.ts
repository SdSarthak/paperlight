// Keyboard shortcuts (Acrobat-compatible where Acrobat has one).
import { activeTab, tabs, ui } from "./state.svelte";
import * as A from "./actions.svelte";
import { commands } from "./commands";

function typing(e: KeyboardEvent) {
  const t = e.target as HTMLElement | null;
  return !!t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable);
}

export function keyName(e: KeyboardEvent) {
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  let k = e.key;
  if (k === " ") k = "Space";
  if (k.length === 1) k = k.toUpperCase();
  if (k === "+") k = "=";
  parts.push(k);
  return parts.join("+");
}

export function installShortcuts(): () => void {
  const onKey = (e: KeyboardEvent) => {
    const k = keyName(e);
    const inField = typing(e);
    // Shortcuts that work everywhere, even while typing.
    const global = new Set(["Ctrl+S", "Ctrl+Shift+S", "Ctrl+O", "Ctrl+P", "Ctrl+W", "Ctrl+Tab", "Ctrl+Shift+Tab", "Ctrl+K", "F11", "Ctrl+F"]);
    if (inField && !global.has(k) && k !== "Escape") return;
    if (inField && k === "Escape") return; // fields handle their own Escape

    const cmd = commands().find((c) => c.keys?.includes(k));
    if (cmd && (cmd.enabled?.() ?? true)) {
      e.preventDefault();
      cmd.run();
      return;
    }
    const t = activeTab();
    switch (k) {
      case "Escape":
        if (ui.palette) ui.palette = false;
        else if (t?.selected) t.selected = null;
        else if (ui.reading) A.toggleFullscreen();
        else if (ui.tool !== "select" && ui.mode !== "comment" && ui.mode !== "edit" && ui.mode !== "fill") ui.tool = "select";
        return;
      case "Ctrl+Tab":
      case "Ctrl+PageDown":
        e.preventDefault();
        if (tabs.list.length) tabs.active = (tabs.active + 1) % tabs.list.length;
        return;
      case "Ctrl+Shift+Tab":
      case "Ctrl+PageUp":
        e.preventDefault();
        if (tabs.list.length) tabs.active = (tabs.active - 1 + tabs.list.length) % tabs.list.length;
        return;
      case "Home":
        if (t && !e.defaultPrevented) {
          e.preventDefault();
          t.go(0);
        }
        return;
      case "End":
        if (t) {
          e.preventDefault();
          t.go(t.count - 1);
        }
        return;
      case "ArrowLeft":
      case "ArrowRight": {
        if (!t) return;
        const sc = document.querySelector<HTMLElement>(".viewer-scroll");
        if (sc && sc.scrollWidth > sc.clientWidth + 2) return; // let it scroll horizontally
        e.preventDefault();
        A.nextPage(k === "ArrowRight" ? 1 : -1);
        return;
      }
    }
    if (/^[1-9]$/.test(k) && e.altKey === false && tabs.list.length && e.ctrlKey) {
      // Ctrl+1/2 are zoom; tab switching uses Alt+number
    }
    if (e.altKey && /^Alt\+[1-9]$/.test(k)) {
      const i = parseInt(k.slice(4), 10) - 1;
      if (i < tabs.list.length) tabs.active = i;
    }
  };
  window.addEventListener("keydown", onKey);
  return () => window.removeEventListener("keydown", onKey);
}
