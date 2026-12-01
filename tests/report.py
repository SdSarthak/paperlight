"""Build ACCEPTANCE.md from tests/features.json + tests/out/results.json (+ metrics.json).
Exit code 1 if any listed feature has no result or a failing one (coverage is enforced)."""
import json
import os
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
features = json.load(open(os.path.join(ROOT, "tests", "features.json"), encoding="utf-8"))
results = json.load(open(os.path.join(ROOT, "tests", "out", "results.json"), encoding="utf-8"))
mp = os.path.join(ROOT, "tests", "out", "metrics.json")
metrics = json.load(open(mp, encoding="utf-8")) if os.path.exists(mp) else {}

GROUPS = {"view": "View", "comment": "Comment", "fill": "Fill & Sign", "edit": "Edit", "organize": "Organize", "convert": "Convert",
          "protect": "Protect", "print": "Print", "ui": "Interface & theme", "security": "Security", "system": "System (installed app)"}

lines = ["# Paperlight acceptance report", ""]
missing, failed, passed = [], [], []
by_group = {}
for f in features:
    g = f["id"].split(".")[0]
    r = results.get(f["id"])
    if r is None:
        missing.append(f["id"])
        status = "NO CHECK"
    elif r["ok"]:
        passed.append(f["id"])
        status = "PASS"
    else:
        failed.append(f["id"])
        status = "FAIL"
    by_group.setdefault(g, []).append((f, status, (r or {}).get("evidence", "")))

lines.append(f"**{len(passed)} of {len(features)} features pass** · {len(failed)} fail · {len(missing)} without a check")
lines.append("")
if metrics:
    lines.append("## Measurements")
    lines.append("")
    if "startup" in metrics:
        lines.append("| Startup (first page on screen, from process start) | median | worst | runs |")
        lines.append("|---|---|---|---|")
        for k, v in metrics["startup"].items():
            if isinstance(v, dict):
                lines.append(f"| {k} | {v['median_ms']} ms | {v['max_ms']} ms | {v['runs']} |")
        if metrics.get("first_launch_after_install_ms"):
            lines.append(f"| first launch right after install | {metrics['first_launch_after_install_ms']:.0f} ms | | 1 |")
        lines.append("")
    if "ram_mb" in metrics:
        r = metrics["ram_mb"]
        lines.append(f"**RAM** (paperlight.exe + its {r.get('processes', 1) - 1} WebView2 processes, 1,000-page file):")
        lines.append("")
        lines.append("| | open | after scrolling 400 pages | minimised |")
        lines.append("|---|---|---|---|")
        lines.append(f"| private memory (Task Manager's Memory column) | {r.get('open_private', '-')} MB | {r['private_after_scrolling']} MB | {r.get('minimised_private', '-')} MB |")
        lines.append(f"| working set (includes pages shared between the processes) | {r['open_1000_pages']} MB | {r['after_scrolling_400_pages']} MB | {r['minimised_14s']} MB |")
        lines.append("")
    if metrics.get("acrobat"):
        a = metrics["acrobat"]
        if "skipped" in a:
            lines.append(f"**Acrobat comparison:** {a['skipped']}.")
        else:
            lines.append(f"**Acrobat on the same files:** " + "; ".join(f"{k}: window after {v['window_ms']} ms, {v['ram_mb']} MB working set" for k, v in a.items()))
    if "size_mb" in metrics:
        s = metrics["size_mb"]
        lines.append(f"**Disk:** install {s['install']} MB + settings & WebView2 profile {s['data_and_webview_profile']} MB = **{s['total']} MB** (Acrobat: 1,007 MB).")
    lines.append("")

for g, title in GROUPS.items():
    if g not in by_group:
        continue
    lines.append(f"## {title}")
    lines.append("")
    lines.append("| Feature | Result | Evidence |")
    lines.append("|---|---|---|")
    for f, status, ev in by_group[g]:
        ev = ev.replace("|", "/").replace("\n", " ")
        lines.append(f"| {f['title']} (`{f['id']}`) | {status} | {ev} |")
    lines.append("")

extra = [k for k in results if k not in {f["id"] for f in features}]
if extra:
    lines.append("## Supporting checks")
    lines.append("")
    for k in extra:
        r = results[k]
        lines.append(f"- `{k}`: {'PASS' if r['ok'] else 'FAIL'} — {r['evidence']}")
    lines.append("")

text = "\n".join(lines)
# The report is published: show folders as %TEMP% / %LOCALAPPDATA% / %USERPROFILE%, not this PC's paths.
for var in ("TEMP", "LOCALAPPDATA", "APPDATA", "USERPROFILE"):
    path = os.environ.get(var)
    if path:
        text = text.replace(path, f"%{var}%").replace(path.replace("\\", "/"), f"%{var}%")
text = text.replace(ROOT, ".")
open(os.path.join(ROOT, "ACCEPTANCE.md"), "w", encoding="utf-8").write(text)
print(f"{len(passed)} pass, {len(failed)} fail, {len(missing)} missing")
if failed:
    print("FAILED:", ", ".join(failed))
if missing:
    print("NO CHECK:", ", ".join(missing))
sys.exit(1 if failed or missing else 0)
