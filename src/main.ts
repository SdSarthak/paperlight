import { mount } from "svelte";
import App from "./App.svelte";

// Theme before the first render. Rust sets __PL_BOOT_DARK__ (Settings + the Windows setting) in an
// initialization script; without it the default tokens are light and a dark-mode start could
// paint one light frame before App's startup IPC returns.
declare global {
  interface Window {
    __PL_BOOT_DARK__?: boolean;
  }
}
const bootDark = window.__PL_BOOT_DARK__ ?? window.matchMedia("(prefers-color-scheme: dark)").matches;
document.documentElement.dataset.theme = bootDark ? "dark" : "light";

const app = mount(App, { target: document.getElementById("app")! });
export default app;
