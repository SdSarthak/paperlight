"""System checks on the INSTALLED Paperlight: install, registry, default-app link, launch,
single instance, startup time, nothing left after close, no background presence, size, RAM,
uninstall. Results are merged into tests/out/results.json.

usage: python -I tests/system/run_system.py <setup.exe> [--with-uninstall] [--runs 10]  (uninstall is opt-in: it also drops Paperlight as the default PDF app)
"""
import ctypes
import glob
import json
import os
import re
import statistics
import subprocess
import sys
import time
import winreg

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
FIX = os.path.join(ROOT, "tests", "fixtures", "generated")
RESULTS_PATH = os.path.join(ROOT, "tests", "out", "results.json")
LOCAL = os.environ["LOCALAPPDATA"]
ROAMING = os.environ["APPDATA"]
INSTALL_DIR = os.path.join(LOCAL, "Paperlight")
EXE = os.path.join(INSTALL_DIR, "paperlight.exe")
PERF_LOG = os.path.join(LOCAL, "app.paperlight.desktop", "perf.log")
WEBVIEW_DATA = os.path.join(LOCAL, "app.paperlight.desktop")
# settings / recent files of test launches go here, never into the user's %APPDATA%\Paperlight
TEST_DATA = os.path.join(os.environ.get("TEMP", ROOT), "paperlight", "system-appdata")
os.makedirs(TEST_DATA, exist_ok=True)
APP_ENV = dict(os.environ, PAPERLIGHT_DATA_DIR=TEST_DATA)
RESULTS = {}
METRICS = {}

sys.stdout.reconfigure(encoding="utf-8", errors="replace")


USERCHOICE = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf\UserChoice"


def record(fid, ok, ev):
    RESULTS[fid] = {"ok": bool(ok), "evidence": str(ev)[:900]}
    print(f"  [{'PASS' if ok else 'FAIL'}] {fid}: {str(ev)[:200]}", flush=True)


def reg_get(root, path, name=""):
    try:
        with winreg.OpenKey(root, path) as k:
            return winreg.QueryValueEx(k, name)[0]
    except OSError:
        return None


def reg_exists(root, path):
    try:
        winreg.OpenKey(root, path).Close()
        return True
    except OSError:
        return False


def ps(cmd, timeout=120):
    r = subprocess.run([r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", cmd], capture_output=True, text=True, timeout=timeout)
    return r.stdout.strip()


def kill_all():
    """End Paperlight and wait until its WebView2 processes are gone too, so every timed launch
    really starts with nothing of ours running (a lingering WebView2 holds the profile lock)."""
    subprocess.run(["taskkill", "/F", "/IM", "paperlight.exe"], capture_output=True)
    end = time.time() + 10
    while time.time() < end and our_pids():
        time.sleep(0.2)
    time.sleep(0.3)


def our_pids():
    """paperlight.exe plus the WebView2 processes that use Paperlight's profile."""
    out = ps("Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'paperlight.exe' -or ($_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -like '*app.paperlight.desktop*') } | ForEach-Object { \"$($_.ProcessId)|$($_.Name)\" }")
    return [tuple(l.split("|")) for l in out.splitlines() if "|" in l]


def working_set_mb(pids):
    if not pids:
        return 0.0
    ids = ",".join(p for p, _ in pids)
    out = ps(f"(Get-Process -Id {ids} -ErrorAction SilentlyContinue | Measure-Object WorkingSet64 -Sum).Sum")
    try:
        return int(out) / 1048576
    except ValueError:
        return 0.0


TREE_MEM_PS = r"""
$all = Get-CimInstance Win32_Process
$root = $all | Where-Object { $_.Name -eq 'paperlight.exe' } | Select-Object -First 1
if (-not $root) { '0|0|0'; return }
$ids = @($root.ProcessId); $changed = $true
while ($changed) { $changed = $false; foreach ($p in $all) { if ($ids -contains $p.ParentProcessId -and -not ($ids -contains $p.ProcessId)) { $ids += $p.ProcessId; $changed = $true } } }
$perf = Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $ids -contains $_.IDProcess }
'{0}|{1}|{2}' -f @($perf).Count, (($perf | Measure-Object WorkingSet -Sum).Sum / 1MB), (($perf | Measure-Object WorkingSetPrivate -Sum).Sum / 1MB)
"""


def tree_mem():
    """(processes, working set MB, private working set MB) of paperlight.exe and every process it
    started (its WebView2 processes), found by parent id: works however the app was launched."""
    out = ps(TREE_MEM_PS)
    try:
        n, ws, priv = out.strip().splitlines()[-1].split("|")
        return int(n), float(ws), float(priv)
    except (ValueError, IndexError):
        return 0, 0.0, 0.0


def private_mb(pids):
    if not pids:
        return 0.0
    ids = ",".join(p for p, _ in pids)
    out = ps(f"(Get-Process -Id {ids} -ErrorAction SilentlyContinue | Measure-Object PrivateMemorySize64 -Sum).Sum")
    try:
        return int(out) / 1048576
    except ValueError:
        return 0.0


def dir_mb(path):
    total = 0
    for dp, _, files in os.walk(path):
        for f in files:
            try:
                total += os.path.getsize(os.path.join(dp, f))
            except OSError:
                pass
    return total / 1048576


def snapshot_background():
    services = ps("Get-Service | ForEach-Object { $_.Name }").splitlines()
    tasks = ps("Get-ScheduledTask | ForEach-Object { $_.TaskPath + $_.TaskName }").splitlines()
    runs = []
    for root, path in [(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Run"), (winreg.HKEY_LOCAL_MACHINE, r"Software\Microsoft\Windows\CurrentVersion\Run")]:
        try:
            with winreg.OpenKey(root, path) as k:
                i = 0
                while True:
                    n, v, _ = winreg.EnumValue(k, i)
                    runs.append(f"{n}={v}")
                    i += 1
        except OSError:
            pass
    return set(services), set(tasks), set(runs)


def launch(args, wait_mark="first page painted", timeout=12):
    """Start the installed app; return (proc, ms of the mark since process creation)."""
    if os.path.exists(PERF_LOG):
        os.remove(PERF_LOG)
    env = dict(APP_ENV, PAPERLIGHT_PERF="1")
    p = subprocess.Popen([EXE, *args], env=env)
    end = time.time() + timeout
    while time.time() < end:
        if os.path.exists(PERF_LOG):
            txt = open(PERF_LOG, encoding="utf-8", errors="replace").read()
            m = re.search(r"^\s*([\d.]+) ms\s+" + re.escape(wait_mark), txt, re.M)
            if m:
                return p, float(m.group(1))
        time.sleep(0.05)
    return p, None


def uia_names(pid, depth_limit=8000):
    """Names of UI Automation elements in the process's main window (to read tab titles)."""
    script = rf"""
$env:LIB = $null
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$root = [System.Windows.Automation.AutomationElement]::RootElement
$cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ProcessIdProperty, {pid})
$win = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
if ($win) {{ $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | Select-Object -First {depth_limit} | ForEach-Object {{ $_.Current.Name }} }}
"""
    return [l for l in ps(script, 60).splitlines() if l.strip()]


# ---------------------------------------------------------------- checks

def check_install(setup):
    before = snapshot_background()
    backup_choice = reg_get(winreg.HKEY_CURRENT_USER, USERCHOICE, "ProgId")
    with open(setup, "rb") as f:
        data = f.read()
    as_invoker = b'level="asInvoker"' in data or b"level='asInvoker'" in data
    t0 = time.time()
    r = subprocess.run([setup, "/S"], capture_output=True, timeout=300)
    dt = time.time() - t0
    elevated = bool(ctypes.windll.shell32.IsUserAnAdmin())
    installed = os.path.exists(EXE)
    record("system.install_no_uac", installed and r.returncode == 0 and as_invoker and not elevated,
           f"installer manifest asInvoker={as_invoker}; ran from a non-elevated process (admin={elevated}) in {dt:.1f}s; exit {r.returncode}; installed to {INSTALL_DIR}")
    prog = reg_get(winreg.HKEY_CURRENT_USER, r"Software\Classes\Paperlight.Pdf\shell\open\command")
    owp = reg_exists(winreg.HKEY_CURRENT_USER, r"Software\Classes\.pdf\OpenWithProgids") and reg_get(winreg.HKEY_CURRENT_USER, r"Software\Classes\.pdf\OpenWithProgids", "Paperlight.Pdf") is not None
    regapp = reg_get(winreg.HKEY_CURRENT_USER, r"Software\RegisteredApplications", "Paperlight")
    cap = reg_get(winreg.HKEY_CURRENT_USER, r"Software\Paperlight\Capabilities\FileAssociations", ".pdf")
    hklm_touched = reg_exists(winreg.HKEY_LOCAL_MACHINE, r"Software\Classes\Paperlight.Pdf")
    record("system.registry", bool(prog and "paperlight.exe" in prog.lower() and owp and regapp and cap == "Paperlight.Pdf" and not hklm_touched),
           f"ProgId command={prog}; OpenWithProgids={owp}; RegisteredApplications={regapp}; Capabilities .pdf={cap}; HKLM untouched={not hklm_touched}; UserChoice still {reg_get(winreg.HKEY_CURRENT_USER, USERCHOICE, 'ProgId')} (Windows lets only the user change it)")
    return before, backup_choice


def check_default_app_link():
    # Settings is single-instance: if the user already has it open, our link reuses their window,
    # so we only close it afterwards when the test was the one that started it.
    settings_was_open = "systemsettings.exe" in subprocess.run(["tasklist", "/FI", "IMAGENAME eq SystemSettings.exe", "/NH"], capture_output=True, text=True).stdout.lower()
    subprocess.run(["cmd", "/c", "start", "", "ms-settings:defaultapps?registeredAppUser=Paperlight"])
    time.sleep(4)
    names = ps(r"""
$env:LIB = $null
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$p = Get-Process SystemSettings -ErrorAction SilentlyContinue | Select-Object -First 1
if ($p) {
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, 'Settings')
  $win = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
  if ($win) { $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | Select-Object -First 400 | ForEach-Object { $_.Current.Name } }
}
""", 60)
    found = "Paperlight" in names
    if not settings_was_open:
        subprocess.run(["taskkill", "/F", "/IM", "SystemSettings.exe"], capture_output=True)
    record("system.default_app_link", found, "Settings opened on Paperlight's default-apps page (UI Automation sees 'Paperlight'); the one 'Set default' click is left to the user" if found else f"Paperlight not found on the Settings page: {names[:300]}")


def check_open_and_single_instance():
    kill_all()
    p, ms = launch([os.path.join(FIX, "text.pdf")])
    time.sleep(1.5)
    names1 = uia_names(p.pid)
    record("system.open_with_arg", ms is not None and any("text.pdf" in n for n in names1), f"double-click equivalent: first page painted at {ms} ms; tab 'text.pdf' present")
    t0 = time.time()
    p2 = subprocess.Popen([EXE, os.path.join(FIX, "form.pdf")], env=APP_ENV)
    try:
        p2.wait(10)
    except subprocess.TimeoutExpired:
        pass
    second_exit = time.time() - t0
    time.sleep(1.5)
    names = uia_names(p.pid)
    procs = [x for x in our_pids() if x[1] == "paperlight.exe"]
    record("system.single_instance", p2.poll() is not None and len(procs) == 1 and any("form.pdf" in n for n in names) and any("text.pdf" in n for n in names),
           f"second launch exited after {second_exit:.2f}s; 1 paperlight.exe; tabs: {[n for n in names if '.pdf' in n][:6]}")
    return p


def check_nothing_after_close(p):
    # Temp clean-up must remove only this process's own scratch folder (%TEMP%/Paperlight/run-<pid>),
    # never other files under %TEMP%/Paperlight. Plant one of each before closing.
    base = os.path.join(os.environ["TEMP"], "Paperlight")
    own = os.path.join(base, f"run-{p.pid}")
    os.makedirs(own, exist_ok=True)
    open(os.path.join(own, "scratch.tmp"), "w").close()
    sentinel = os.path.join(base, "not-paperlights.txt")
    open(sentinel, "w").write("must survive Paperlight's exit")
    # left behind by a Paperlight that was killed (PID 3 never exists: Windows PIDs are multiples of 4)
    stale = os.path.join(base, "run-3")
    os.makedirs(stale, exist_ok=True)
    open(os.path.join(stale, "old.tmp"), "w").close()
    ps(f"$p = Get-Process -Id {p.pid} -ErrorAction SilentlyContinue; if ($p) {{ [void]$p.CloseMainWindow() }}")
    end = time.time() + 15
    left = our_pids()
    while time.time() < end and left:
        time.sleep(0.5)
        left = our_pids()
    record("system.nothing_after_close", not left, "closing the window ended paperlight.exe and all its WebView2 processes" if not left else f"still running: {left}")
    own_gone, stale_gone, kept = not os.path.exists(own), not os.path.exists(stale), os.path.exists(sentinel)
    record("system.temp_cleanup", own_gone and stale_gone and kept,
           f"on exit: own scratch folder run-{p.pid} removed ({own_gone}); run-3 of a Paperlight that no longer runs removed ({stale_gone}); "
           f"someone else's file in %TEMP%/Paperlight kept ({kept})")
    if kept:
        os.remove(sentinel)  # our own marker


def check_startup(runs):
    cases = [("1-page", [os.path.join(FIX, "cjk.pdf")], "first page painted"),
             ("1000-page", [os.path.join(FIX, "big-1000.pdf")], "first page painted"),
             ("200MB-images", [os.path.join(FIX, "huge-images.pdf")], "first page painted"),
             ("no file (Home)", [], "ui ready")]
    table = {}
    worst = 0.0
    for name, args, mark in cases:
        if args and not os.path.exists(args[0]):
            table[name] = "fixture missing"
            continue
        times = []
        for _ in range(runs):
            kill_all()
            p, ms = launch(args, mark, timeout=15)
            times.append(ms if ms is not None else 99999)
            kill_all()
        worst = max(worst, max(times))
        table[name] = {"median_ms": round(statistics.median(times)), "max_ms": round(max(times)), "runs": len(times), "all_ms": [round(t) for t in times]}
    METRICS["startup"] = table
    record("system.startup_time", worst <= 3000, f"every launch <= 3 s (worst {worst:.0f} ms): {table}")


def acrobat_startup():
    exe = None
    for c in [r"C:\Program Files\Adobe\Acrobat DC\Acrobat\Acrobat.exe", r"C:\Program Files (x86)\Adobe\Acrobat Reader DC\Reader\AcroRd32.exe", r"C:\Program Files\Adobe\Acrobat DC\Acrobat\AcroRd32.exe"]:
        if os.path.exists(c):
            exe = c
            break
    if not exe:
        return None
    # Never touch an Acrobat the user has open (it could hold unsaved work, and Acrobat is
    # single-instance, so our launch would just hand over to it). Only processes we start are closed.
    running = subprocess.run(["tasklist", "/FI", f"IMAGENAME eq {os.path.basename(exe)}", "/NH"], capture_output=True, text=True).stdout
    if os.path.basename(exe).lower() in running.lower():
        return {"skipped": "Acrobat was already open; comparison skipped so the user's Acrobat is left alone"}
    res = {}
    for name, f in [("1-page", "cjk.pdf"), ("1000-page", "big-1000.pdf")]:
        time.sleep(1)
        t0 = time.time()
        p = subprocess.Popen([exe, os.path.join(FIX, f)])
        # Acrobat has no paint mark: time until its main window has a title with the file name
        end = time.time() + 30
        ms = None
        while time.time() < end:
            # by name, not PID: the launched Acrobat.exe hands over to another process. Safe because
            # this comparison only runs when the user had no Acrobat open.
            t = ps("(Get-Process Acrobat,AcroRd32 -ErrorAction SilentlyContinue | ForEach-Object { $_.MainWindowTitle }) -join '|'")
            if f.split(".")[0] in t:
                ms = (time.time() - t0) * 1000
                break
            time.sleep(0.1)
        time.sleep(3)
        ws = ps("(Get-Process Acrobat,AcroCEF,AcroRd32,RdrCEF -ErrorAction SilentlyContinue | Measure-Object WorkingSet64 -Sum).Sum")
        res[name] = {"window_ms": round(ms) if ms else None, "ram_mb": round(int(ws or 0) / 1048576)}
        # only the process tree we started (Acrobat + its AcroCEF children)
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(p.pid)], capture_output=True)
        # Acrobat may have handed over to a process outside that tree: close only the Acrobat
        # processes that started after our own launch (none were running before this check).
        since = time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(t0 - 1))
        ps(f"Get-Process Acrobat,AcroCEF,AcroRd32,RdrCEF -ErrorAction SilentlyContinue | Where-Object {{ $_.StartTime -ge [datetime]'{since}' }} | Stop-Process -Force -ErrorAction SilentlyContinue")
        time.sleep(1)
    return res


def check_size():
    inst = dir_mb(INSTALL_DIR)
    # settings live in TEST_DATA during the tests (same files the real %APPDATA%\Paperlight would hold)
    data = max(dir_mb(os.path.join(ROAMING, "Paperlight")), dir_mb(TEST_DATA)) + dir_mb(WEBVIEW_DATA)
    total = inst + data
    METRICS["size_mb"] = {"install": round(inst, 1), "data_and_webview_profile": round(data, 1), "total": round(total, 1)}
    record("system.size", total <= 100, f"install {inst:.1f} MB + settings & WebView2 profile {data:.1f} MB = {total:.1f} MB (limit 100 MB; Acrobat is 1,007 MB)")


def check_no_background(before):
    after = snapshot_background()
    new = [sorted(after[i] - before[i]) for i in range(3)]
    ours = [[x for x in grp if "paperlight" in x.lower()] for grp in new]
    record("system.no_background", not any(ours), f"new services {ours[0]}, scheduled tasks {ours[1]}, Run keys {ours[2]} (none expected)")


def check_uninstall(backup_choice):
    unins = os.path.join(INSTALL_DIR, "uninstall.exe")
    if not os.path.exists(unins):
        record("system.uninstall", False, "uninstall.exe not found")
        return
    r = subprocess.run([unins, "/S"], capture_output=True, timeout=120)
    time.sleep(3)
    keys = {
        "ProgId": reg_exists(winreg.HKEY_CURRENT_USER, r"Software\Classes\Paperlight.Pdf"),
        "OpenWithProgids": reg_get(winreg.HKEY_CURRENT_USER, r"Software\Classes\.pdf\OpenWithProgids", "Paperlight.Pdf") is not None,
        "RegisteredApplications": reg_get(winreg.HKEY_CURRENT_USER, r"Software\RegisteredApplications", "Paperlight") is not None,
        "Capabilities": reg_exists(winreg.HKEY_CURRENT_USER, r"Software\Paperlight"),
        "exe": os.path.exists(EXE),
    }
    choice = reg_get(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf\UserChoice", "ProgId")
    record("system.uninstall", r.returncode == 0 and not any(keys.values()) and choice == backup_choice,
           f"left behind: {[k for k, v in keys.items() if v] or 'nothing'}; .pdf still opens with {choice} (as before install: {backup_choice})")


def check_ram():
    """RAM while reading a 1,000-page file, and after minimising (uses the e2e driver to scroll)."""
    sys.path.insert(0, os.path.join(ROOT, "tests", "e2e"))
    os.environ["PAPERLIGHT_EXE"] = EXE
    import harness as H

    d = H.Driver()
    d.start()
    a = None
    try:
        a = H.App([os.path.join(FIX, "big-1000.pdf")])
        time.sleep(2)
        n_proc, idle, idle_priv = tree_mem()
        for p in range(0, 400, 8):
            a.js(f"window.__pl.activeTab().go({p})")
            time.sleep(0.12)
        time.sleep(2)
        _, busy, priv = tree_mem()
        ps("$p = Get-Process paperlight -ErrorAction SilentlyContinue | Select-Object -First 1; if ($p) { $sig = '[DllImport(\"user32.dll\")] public static extern bool ShowWindow(System.IntPtr h, int c);'; $env:LIB=$null; $t = Add-Type -MemberDefinition $sig -Name W -Namespace X -PassThru; [void]$t::ShowWindow($p.MainWindowHandle, 6) }")
        time.sleep(14)
        _, mini, mini_priv = tree_mem()
        METRICS["ram_mb"] = {"processes": n_proc, "open_1000_pages": round(idle), "open_private": round(idle_priv),
                             "after_scrolling_400_pages": round(busy), "private_after_scrolling": round(priv),
                             "minimised_14s": round(mini), "minimised_private": round(mini_priv)}
        # Fixed budget: private memory (Task Manager's "Memory") <= 300 MB after scrolling, and
        # minimising gives back at least a quarter of the working set.
        record("system.ram", n_proc >= 2 and priv <= 300 and mini <= busy * 0.75,
               f"paperlight.exe + {n_proc - 1} WebView2 processes: private (Task Manager) {round(idle_priv)} MB open, {round(priv)} MB after scrolling 400 pages, "
               f"{round(mini_priv)} MB minimised; working set {round(idle)} / {round(busy)} / {round(mini)} MB")
    except Exception as e:  # noqa: BLE001
        record("system.ram", False, f"{type(e).__name__}: {e}")
    finally:
        if a:
            a.close()
        d.stop()
        os.environ.pop("PAPERLIGHT_EXE", None)


def main():
    setup = sys.argv[1]
    runs = int(sys.argv[sys.argv.index("--runs") + 1]) if "--runs" in sys.argv else 10
    # Paperlight is in daily use: never close the user's window, and never uninstall unless asked
    # (uninstalling also drops Paperlight as the default PDF app, which only the user can set).
    sys.path.insert(0, os.path.join(ROOT, "tests", "e2e"))
    import harness as _H
    _H.ensure_no_user_instance()
    kill_all()
    before, backup = check_install(setup)
    # first launch after install (Defender scans the new exe)
    p, ms = launch([os.path.join(FIX, "text.pdf")])
    METRICS["first_launch_after_install_ms"] = ms
    kill_all()
    check_default_app_link()
    p = check_open_and_single_instance()
    check_nothing_after_close(p)
    check_startup(runs)
    if METRICS.get("first_launch_after_install_ms") is not None and METRICS["first_launch_after_install_ms"] > 3000:
        record("system.startup_time", False, f"first launch after install took {METRICS['first_launch_after_install_ms']} ms")
    check_ram()
    METRICS["acrobat"] = acrobat_startup()
    check_size()
    check_no_background(before)
    if "--with-uninstall" in sys.argv:
        check_uninstall(backup)
    data = json.load(open(RESULTS_PATH, encoding="utf-8")) if os.path.exists(RESULTS_PATH) else {}
    data.update(RESULTS)
    json.dump(data, open(RESULTS_PATH, "w", encoding="utf-8"), indent=1)
    json.dump(METRICS, open(os.path.join(ROOT, "tests", "out", "metrics.json"), "w", encoding="utf-8"), indent=1)
    print(json.dumps(METRICS, indent=1))


if __name__ == "__main__":
    main()
    _ = glob
