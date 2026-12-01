// Theme: follows Windows (prefers-color-scheme + the startup value from the registry) unless
// Settings forces light or dark. Applied to <html data-theme> and to the native window (Mica).
import { getCurrentWindow } from "@tauri-apps/api/window";
import { app } from "./state.svelte";

const mq = window.matchMedia("(prefers-color-scheme: dark)");

export function effectiveDark(): boolean {
  const pref = app.settings?.theme ?? "system";
  if (pref === "dark") return true;
  if (pref === "light") return false;
  return app.systemDark;
}

export function applyTheme() {
  const dark = effectiveDark();
  app.dark = dark;
  const root = document.documentElement;
  root.dataset.theme = dark ? "dark" : "light";
  root.style.setProperty("--accent", app.accent || "#0067c0");
  const pref = app.settings?.theme ?? "system";
  // null = follow the system (Tauri then tracks Windows itself)
  getCurrentWindow()
    .setTheme(pref === "system" ? null : dark ? "dark" : "light")
    .catch(() => {});
}

export function initTheme(systemDarkAtStartup: boolean) {
  // The registry value read by Rust at startup is the truth for the first frame; after that
  // WebView2's prefers-color-scheme and Tauri's theme events report live changes.
  app.systemDark = systemDarkAtStartup;
  applyTheme();
  mq.addEventListener("change", (e) => {
    app.systemDark = e.matches;
    applyTheme();
  });
  getCurrentWindow()
    .onThemeChanged(({ payload }) => {
      if ((app.settings?.theme ?? "system") === "system") {
        app.systemDark = payload === "dark";
        applyTheme();
      }
    })
    .catch(() => {});
}
