"""End-to-end harness: drives the real Paperlight app through tauri-driver + msedgedriver.

Each feature check gets a fresh app session (or reuses one), talks to the UI with Selenium,
calls the app's own IPC through window.__TAURI_INTERNALS__.invoke when it needs exact
coordinates, and verifies saved files with independent readers (PyMuPDF / pypdf / python-docx /
openpyxl / python-pptx).
"""
import json
import os
import shutil
import subprocess
import sys
import time
import traceback
from contextlib import contextmanager

from selenium import webdriver
from selenium.webdriver.common.by import By
from selenium.webdriver.common.options import ArgOptions

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
FIX = os.path.join(ROOT, "tests", "fixtures", "generated")
OUT = os.path.join(os.environ.get("TEMP", "/tmp"), "paperlight", "e2e")
DRIVER_DIR = os.path.join(os.environ.get("TEMP", "/tmp"), "paperlight", "driver")
DEFAULT_EXE = os.path.join(ROOT, "target", "release", "paperlight.exe")
INSTALLED_EXE = os.path.join(os.environ.get("LOCALAPPDATA", ""), "Paperlight", "paperlight.exe")
PRINT_TO = os.path.join(OUT, "printed.pdf")

os.makedirs(OUT, exist_ok=True)

# Per-monitor DPI awareness, declared before anything else can set a different mode: window
# rectangles and PrintWindow captures are then both in physical pixels (the display may be 125 %).
try:
    import ctypes as _ctypes

    _ctypes.windll.shcore.SetProcessDpiAwareness(2)
except Exception:  # noqa: BLE001
    pass


def exe_path():
    return os.environ.get("PAPERLIGHT_EXE") or (INSTALLED_EXE if os.path.exists(INSTALLED_EXE) and os.environ.get("PAPERLIGHT_USE_INSTALLED") == "1" else DEFAULT_EXE)


def ensure_no_user_instance():
    """Paperlight is the user's PDF app: never run (and later kill by name) while they have it
    open. Their unsaved work would be lost, and being single-instance, the test's launches would
    hand their files to the user's window."""
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq paperlight.exe", "/NH"], capture_output=True, text=True).stdout
    if "paperlight.exe" in out.lower():
        raise SystemExit("Paperlight is open. Close it (save your work first), then run the tests again.")


def kill_app():
    subprocess.run(["taskkill", "/F", "/IM", "paperlight.exe"], capture_output=True)
    time.sleep(0.3)


class Driver:
    """tauri-driver process (one per run)."""

    def __init__(self):
        self.proc = None

    def start(self):
        ensure_no_user_instance()
        env = dict(os.environ)
        env["PAPERLIGHT_TEST"] = "1"
        env["PAPERLIGHT_PERF"] = "1"
        env["PAPERLIGHT_TEST_PRINT_TO"] = PRINT_TO
        # disposable settings / recent files / signatures for the tests
        data = os.path.join(OUT, "appdata")
        shutil.rmtree(data, ignore_errors=True)
        os.makedirs(data, exist_ok=True)
        env["PAPERLIGHT_DATA_DIR"] = data
        td = shutil.which("tauri-driver") or os.path.expanduser("~/.cargo/bin/tauri-driver.exe")
        native = os.path.join(DRIVER_DIR, "msedgedriver.exe")
        self.proc = subprocess.Popen([td, "--port", "4444", "--native-driver", native], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(1.5)

    def stop(self):
        if self.proc:
            self.proc.terminate()
            try:
                self.proc.wait(5)
            except Exception:
                self.proc.kill()
        subprocess.run(["taskkill", "/F", "/IM", "msedgedriver.exe"], capture_output=True)


class App:
    def __init__(self, files=None):
        kill_app()
        opts = ArgOptions()
        opts.set_capability("browserName", "wry")
        opts.set_capability("tauri:options", {"application": exe_path()})
        self.d = webdriver.Remote(command_executor="http://127.0.0.1:4444", options=opts)
        self.d.set_script_timeout(180)
        self.wait(lambda: self.js("return !!(window.__pl && window.__pl.app.ready)"), 20, "app ready")
        self.js(WATCH_JS)  # collect script errors and error messages for the whole session
        # tauri-driver does not forward command-line arguments: open through the app itself
        for f in files or []:
            self.open(f)

    # ---- plumbing ----
    def js(self, script, *args):
        return self.d.execute_script(script, *args)

    def invoke(self, cmd, args=None):
        res = self.d.execute_async_script(
            """
            const [cmd, args, done] = arguments;
            window.__TAURI_INTERNALS__.invoke(cmd, args || {}).then(v => done({ok: v}), e => done({err: String(e)}));
            """,
            cmd,
            args or {},
        )
        if "err" in res:
            raise RuntimeError(f"{cmd}: {res['err']}")
        return res["ok"]

    def run_async(self, body, *args):
        """Run an async JS body; `pl` is window.__pl. Return value via `return`."""
        res = self.d.execute_async_script(
            "const done = arguments[arguments.length - 1]; const pl = window.__pl;"
            "(async () => {" + body + "})().then(v => done({ok: v === undefined ? null : v}), e => done({err: String(e && e.stack || e)}));",
            *args,
        )
        if "err" in res:
            raise RuntimeError(res["err"])
        return res["ok"]

    def wait(self, cond, timeout=10, what="condition"):
        end = time.time() + timeout
        last = None
        while time.time() < end:
            try:
                v = cond()
                if v:
                    return v
            except Exception as e:  # noqa: BLE001
                last = e
            time.sleep(0.15)
        raise TimeoutError(f"timed out waiting for {what} ({last})")

    def el(self, testid, timeout=8):
        return self.wait(lambda: self.d.find_element(By.CSS_SELECTOR, f'[data-testid="{testid}"]'), timeout, testid)

    def text_of(self, testid, contains, timeout=5):
        """textContent of an element once it contains `contains` ('' if it never does). Not .text:
        dialogs fade in, and Selenium reports '' for content whose opacity is still 0."""
        js = f"return document.querySelector('[data-testid=\"{testid}\"]')?.textContent || ''"
        end = time.time() + timeout
        t = ""
        while time.time() < end:
            t = self.js(js) or ""
            if contains in t:
                return t
            time.sleep(0.1)
        return t

    def els(self, testid):
        return self.d.find_elements(By.CSS_SELECTOR, f'[data-testid="{testid}"]')

    def click(self, testid):
        self.el(testid).click()

    def doc_id(self):
        return self.js("const t = window.__pl.activeTab(); return t ? t.id : null")

    def tab(self, expr):
        return self.js(f"const t = window.__pl.activeTab(); return {expr};")

    def wait_doc(self, n=1, timeout=20):
        return self.wait(lambda: self.js("return window.__pl.tabs.list.length") >= n and self.doc_id(), timeout, "document open")

    def open(self, path):
        self.run_async("await pl.A.openPaths([arguments[0]]);", os.path.abspath(path))
        return self.wait_doc()

    def screenshot(self, name):
        """The real window as Windows composes it (Mica, title bar, WebView) via PrintWindow.
        Selenium's screenshot has only the WebView layer: the see-through chrome then sits on a
        light background and dark mode looks grey, which is not what the user sees."""
        p = os.path.join(OUT, name)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        h = main_hwnd()
        if h:
            client_image(h).save(p)
        else:
            self.d.save_screenshot(p)
        return p

    def close(self):
        try:
            w = self.js("return window.__plWatch || null")
            if w:
                WATCHED["errors"] += [(GROUP, m) for m in w["errors"]]
                WATCHED["toasts"] += [(GROUP, m) for m in w["toasts"]]
        except Exception:
            pass
        try:
            self.d.quit()
        except Exception:
            pass
        kill_app()


# Script errors and error messages seen while the tests drive the app (reported by run_e2e).
GROUP = "?"
WATCHED = {"errors": [], "toasts": []}
WATCH_JS = r"""
if (!window.__plWatch) {
  const w = (window.__plWatch = { errors: [], toasts: [] });
  addEventListener("error", (e) => w.errors.push("error: " + e.message + (e.filename ? " @" + e.filename.split("/").pop() + ":" + e.lineno : "")));
  addEventListener("unhandledrejection", (e) => w.errors.push("unhandled rejection: " + String((e.reason && (e.reason.message || e.reason)) || e.reason)));
  new MutationObserver((muts) => {
    for (const m of muts) for (const n of m.addedNodes) {
      if (n.nodeType !== 1) continue;
      const t = n.matches("[data-testid=toast-error]") ? n : n.querySelector("[data-testid=toast-error]");
      if (t) w.toasts.push(t.textContent.trim().replace(/\s+/g, " ").slice(0, 200));
    }
  }).observe(document.body, { childList: true, subtree: true });
}
"""


# ---------- results ----------

RESULTS = {}


def record(fid, ok, evidence):
    prev = RESULTS.get(fid)
    if prev and not prev["ok"]:
        return  # keep the first failure
    RESULTS[fid] = {"ok": bool(ok), "evidence": str(evidence)[:600]}
    mark = "PASS" if ok else "FAIL"
    print(f"  [{mark}] {fid}: {str(evidence)[:160]}")


@contextmanager
def check(*fids):
    """Wrap a block; on exception every listed feature id fails with the error."""
    try:
        yield
    except Exception as e:  # noqa: BLE001
        tb = traceback.format_exc(limit=3)
        for f in fids:
            record(f, False, f"{type(e).__name__}: {e} | {tb.splitlines()[-2].strip() if len(tb.splitlines()) > 1 else ''}")


def save_results(path):
    data = {}
    if os.path.exists(path):
        data = json.load(open(path, encoding="utf-8"))
    data.update(RESULTS)
    json.dump(data, open(path, "w", encoding="utf-8"), indent=1)


def fresh(name):
    """A writable copy of a fixture (tests never modify the originals)."""
    src = os.path.join(FIX, name)
    dst = os.path.join(OUT, f"{int(time.time() * 1000) % 10_000_000}-{name}")
    shutil.copyfile(src, dst)
    zi = src + ":Zone.Identifier"
    if os.path.exists(zi):
        with open(zi) as f, open(dst + ":Zone.Identifier", "w") as g:
            g.write(f.read())
    return dst


def out(name):
    p = os.path.join(OUT, name)
    if os.path.exists(p):
        os.remove(p)
    return p


def window_image(hwnd):
    """The window's own pixels via PrintWindow(PW_RENDERFULLCONTENT), which includes WebView2 /
    DirectComposition content. Unlike a screen grab it never shows what is behind the window."""
    import ctypes
    from ctypes import wintypes
    from PIL import Image

    class BMIH(ctypes.Structure):
        _fields_ = [("biSize", wintypes.DWORD), ("biWidth", wintypes.LONG), ("biHeight", wintypes.LONG), ("biPlanes", wintypes.WORD),
                    ("biBitCount", wintypes.WORD), ("biCompression", wintypes.DWORD), ("biSizeImage", wintypes.DWORD),
                    ("biXPelsPerMeter", wintypes.LONG), ("biYPelsPerMeter", wintypes.LONG), ("biClrUsed", wintypes.DWORD), ("biClrImportant", wintypes.DWORD)]

    user, gdi = ctypes.windll.user32, ctypes.windll.gdi32
    user.SetProcessDPIAware()  # physical pixels (the display may be scaled, e.g. 125 %)
    r = wintypes.RECT()
    user.GetWindowRect(wintypes.HWND(hwnd), ctypes.byref(r))
    w, h = r.right - r.left, r.bottom - r.top
    sdc = user.GetDC(0)
    mdc = gdi.CreateCompatibleDC(sdc)
    bmp = gdi.CreateCompatibleBitmap(sdc, w, h)
    old = gdi.SelectObject(mdc, bmp)
    try:
        user.PrintWindow(wintypes.HWND(hwnd), mdc, 2)  # 2 = PW_RENDERFULLCONTENT
        bi = BMIH(ctypes.sizeof(BMIH), w, -h, 1, 32, 0, 0, 0, 0, 0, 0)  # top-down 32 bpp
        buf = ctypes.create_string_buffer(w * h * 4)
        gdi.GetDIBits(mdc, bmp, 0, h, buf, ctypes.byref(bi), 0)
        return Image.frombuffer("RGBX", (w, h), buf, "raw", "BGRX", 0, 1).convert("RGB")
    finally:
        gdi.SelectObject(mdc, old)
        gdi.DeleteObject(bmp)
        gdi.DeleteDC(mdc)
        user.ReleaseDC(0, sdc)


def main_hwnd():
    """The visible top-level 'Tauri Window' of a running paperlight.exe, or None."""
    import ctypes
    from ctypes import wintypes
    user = ctypes.windll.user32
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq paperlight.exe", "/FO", "CSV", "/NH"], capture_output=True, text=True).stdout
    pids = {int(l.split('","')[1]) for l in out.splitlines() if "paperlight" in l.lower()}
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def cb(h, _):
        pid = wintypes.DWORD()
        user.GetWindowThreadProcessId(h, ctypes.byref(pid))
        buf = ctypes.create_unicode_buffer(64)
        user.GetClassNameW(h, buf, 64)
        if pid.value in pids and buf.value == "Tauri Window" and user.IsWindowVisible(h):
            found.append(h)
        return True

    user.EnumWindows(cb, 0)
    return found[0] if found else None


def client_image(hwnd):
    """window_image() cropped to the client area (drops the invisible resize borders)."""
    import ctypes
    from ctypes import wintypes
    user = ctypes.windll.user32
    user.SetProcessDPIAware()
    wr, cr = wintypes.RECT(), wintypes.RECT()
    user.GetWindowRect(wintypes.HWND(hwnd), ctypes.byref(wr))
    user.GetClientRect(wintypes.HWND(hwnd), ctypes.byref(cr))
    org = wintypes.POINT(0, 0)
    user.ClientToScreen(wintypes.HWND(hwnd), ctypes.byref(org))
    x, y = org.x - wr.left, org.y - wr.top
    return window_image(hwnd).crop((x, y, x + cr.right, y + cr.bottom))


if __name__ == "__main__":
    print(exe_path())
    sys.exit(0)
