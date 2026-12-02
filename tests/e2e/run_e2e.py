"""Paperlight end-to-end feature checks. One app session per group; results -> tests/out/results.json.

usage: python -I tests/e2e/run_e2e.py [group ...]
"""
import glob
import shutil
import http.server
import os
import socketserver
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(__file__))
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "oracle"))
import harness as H  # noqa: E402
import oracle as O  # noqa: E402
from harness import check, fresh, out, record  # noqa: E402
from selenium.webdriver.common.action_chains import ActionChains  # noqa: E402
from selenium.webdriver.common.by import By  # noqa: E402
from selenium.webdriver.common.keys import Keys  # noqa: E402

RESULTS_PATH = os.path.join(H.ROOT, "tests", "out", "results.json")
os.makedirs(os.path.dirname(RESULTS_PATH), exist_ok=True)
F = lambda n: os.path.join(H.FIX, n)  # noqa: E731


# ---------------------------------------------------------------- helpers

def sc(a):
    return a.js("return window.__pl.A.effectiveScale(window.__pl.activeTab())")


def paper(a, p):
    return a.wait(lambda: a.d.find_element(By.CSS_SELECTOR, f'[data-page="{p}"] .page-paper'), 10, f"page {p}")


def off(a, p, x, y):
    """Selenium offsets (from element centre) for page-space point (x, y)."""
    el = paper(a, p)
    s = sc(a)
    w = el.size["width"]
    h = el.size["height"]
    return el, x * s - w / 2, y * s - h / 2


def drag(a, p, pts, hold_ms=30):
    el, x0, y0 = off(a, p, *pts[0])
    s = sc(a)
    ch = ActionChains(a.d, duration=20).move_to_element_with_offset(el, x0, y0).click_and_hold().pause(hold_ms / 1000)
    px, py = pts[0]
    for x, y in pts[1:]:
        ch = ch.move_by_offset((x - px) * s, (y - py) * s)
        px, py = x, y
    ch.release().perform()


def click_at(a, p, x, y, double=False):
    el, ox, oy = off(a, p, x, y)
    ch = ActionChains(a.d).move_to_element_with_offset(el, ox, oy)
    (ch.double_click() if double else ch.click()).perform()


def set_tool(a, mode, tool):
    a.click(f"mode-{mode}")
    a.js(f"window.__pl.ui.tool = '{tool}'")
    time.sleep(0.2)


def annots_now(a, page=0):
    return a.invoke("annots_page", {"id": a.doc_id(), "page": page})


def wait_annots(a, n, page=0, timeout=8):
    return a.wait(lambda: len(annots_now(a, page)) >= n, timeout, f"{n} annotations")


def save_as(a, path):
    return a.invoke("save", {"id": a.doc_id(), "request": {"dest": path}})


def fit_page(a):
    a.run_async("pl.A.setZoomMode('fit-page');")
    a.js("window.__pl.activeTab().go(0)")
    time.sleep(0.6)


def select_line(a, page, line_idx):
    """Drag across one text-layer line (a real mouse selection)."""
    span = a.wait(lambda: a.d.find_element(By.CSS_SELECTOR, f'[data-page="{page}"] span.tl[data-line="{line_idx}"]'), 8, "text line")
    r = a.js("const r = arguments[0].getBoundingClientRect(); return [r.width, r.height];", span)
    w = r[0]
    ActionChains(a.d, duration=40).move_to_element_with_offset(span, -w / 2 + 1, 0).click_and_hold().move_by_offset(w - 3, 0).release().perform()


def search_hits(a, q, case=False, whole=False):
    doc = a.doc_id()
    hits, frm = [], 0
    while frm is not None:
        c = a.invoke("search", {"id": doc, "query": q, "caseSensitive": case, "wholeWord": whole, "from": frm, "count": 50})
        hits += c["hits"]
        frm = c["next"]
    return hits


def ok(fid, cond, ev):
    record(fid, bool(cond), ev)


# ---------------------------------------------------------------- groups

def g_view():
    a = H.App([F("text.pdf")])
    try:
        with check("view.open"):
            imgs = a.wait(lambda: a.js("return [...document.querySelectorAll('img.tile')].filter(i => i.complete && i.naturalWidth > 0).length"), 10, "tiles")
            ok("view.open", imgs > 0 and a.tab("t.count") == 5, f"5 pages, {imgs} tiles painted")
        with check("view.page_nav"):
            inp = a.el("page-input")
            inp.click()
            inp.send_keys(Keys.CONTROL, "a")
            inp.send_keys("3", Keys.ENTER)
            a.wait(lambda: a.tab("t.page") == 2, 5, "page 3")
            a.click("page-next")
            a.wait(lambda: a.tab("t.page") == 3, 5, "page 4")
            a.d.find_element(By.TAG_NAME, "body").send_keys(Keys.END)
            a.wait(lambda: a.tab("t.page") == 4, 5, "last page")
            a.d.find_element(By.TAG_NAME, "body").send_keys(Keys.HOME)
            a.wait(lambda: a.tab("t.page") == 0, 5, "first page")
            ok("view.page_nav", True, "typed 3, next, End, Home all landed on the right page")
        with check("view.zoom.fit_width", "view.zoom.fit_page", "view.zoom.actual", "view.zoom.steps"):
            vw = a.js("return document.querySelector('.viewer-scroll').clientWidth")
            vh = a.js("return document.querySelector('.viewer-scroll').clientHeight")
            a.run_async("pl.A.setZoomMode('fit-width')")
            time.sleep(0.4)
            w = paper(a, 0).size["width"]
            ok("view.zoom.fit_width", abs(w - (vw - 48)) <= 2, f"page {w}px in a {vw}px viewer")
            a.run_async("pl.A.setZoomMode('fit-page')")
            time.sleep(0.4)
            h = paper(a, 0).size["height"]
            ok("view.zoom.fit_page", h <= vh - 47 and h >= vh - 60, f"page {h}px in a {vh}px viewer")
            a.run_async("pl.A.setZoomMode('actual')")
            time.sleep(0.4)
            w = paper(a, 0).size["width"]
            ok("view.zoom.actual", abs(w - 595 * 96 / 72) <= 1.5, f"page {w}px = 595pt at 96dpi")
            a.click("zoom-in")
            time.sleep(0.3)
            z1 = a.el("zoom-input").get_attribute("value")
            zi = a.el("zoom-input")
            zi.click()
            zi.send_keys(Keys.CONTROL, "a")
            zi.send_keys("150", Keys.ENTER)
            time.sleep(0.4)
            w2 = paper(a, 0).size["width"]
            ok("view.zoom.steps", z1 == "110%" and abs(w2 - 595 * 96 / 72 * 1.5) <= 2, f"zoom in -> {z1}; typed 150 -> {w2:.0f}px")
        with check("view.zoom.marquee"):
            a.run_async("pl.A.setZoomMode('fit-page')")
            time.sleep(0.4)
            before = sc(a)
            a.js("window.__pl.ui.tool = 'marquee'")
            el = a.d.find_element(By.CSS_SELECTOR, ".viewer-scroll")
            ActionChains(a.d, duration=30).move_to_element_with_offset(el, -100, -100).click_and_hold().move_by_offset(160, 120).release().perform()
            time.sleep(0.6)
            after = sc(a)
            a.js("window.__pl.ui.tool = 'select'")
            ok("view.zoom.marquee", after > before * 2, f"scale {before:.2f} -> {after:.2f}")
        with check("view.layout.continuous", "view.layout.two", "view.layout.cover", "view.layout.single"):
            a.run_async("pl.A.setZoomMode('fit-page')")
            def boxes():
                return a.js("return [...document.querySelectorAll('[data-testid=page]')].map(e => [Number(e.dataset.page), e.offsetTop, e.offsetLeft])")
            a.run_async("pl.A.setLayout('continuous')"); time.sleep(0.5)
            b = {p: (t, l) for p, t, l in boxes()}
            ok("view.layout.continuous", 1 in b and b[1][0] > b[0][0], f"page tops {b.get(0)}, {b.get(1)}")
            a.run_async("pl.A.setLayout('two')"); time.sleep(0.5)
            b = {p: (t, l) for p, t, l in boxes()}
            ok("view.layout.two", 1 in b and abs(b[1][0] - b[0][0]) < 2 and b[1][1] > b[0][1], f"pages 1+2 side by side {b.get(0)} {b.get(1)}")
            a.run_async("pl.A.setLayout('cover')"); time.sleep(0.5)
            b = {p: (t, l) for p, t, l in boxes()}
            ok("view.layout.cover", 2 in b and b[1][0] > b[0][0] and abs(b[1][0] - b[2][0]) < 2, f"cover alone, then 2+3 {b.get(0)} {b.get(1)} {b.get(2)}")
            a.run_async("pl.A.setLayout('single')"); time.sleep(0.5)
            n = len(boxes())
            a.click("page-next"); time.sleep(0.3)
            shown = [p for p, _, _ in boxes()]
            ok("view.layout.single", n == 1 and shown == [1], f"{n} page shown; next -> {shown}")
            a.run_async("pl.A.setLayout('continuous')"); time.sleep(0.4)
        with check("view.rotate_view"):
            a.run_async("pl.A.setZoomMode('actual')"); a.js("window.__pl.activeTab().go(0)"); time.sleep(0.5)
            b0 = a.js("const e=document.querySelector('[data-page=\"0\"]'); return [e.offsetWidth, e.offsetHeight]")
            a.run_async("pl.A.rotateView(90)"); time.sleep(0.4)
            b1 = a.js("const e=document.querySelector('[data-page=\"0\"]'); return [e.offsetWidth, e.offsetHeight]")
            a.run_async("pl.A.rotateView(-90)"); time.sleep(0.3)
            ok("view.rotate_view", abs(b1[0] - b0[1]) <= 2 and abs(b1[1] - b0[0]) <= 2, f"{b0} -> {b1}")
        with check("view.thumbnails"):
            a.js("window.__pl.ui.sidebarOpen = true; window.__pl.ui.sidebarTab = 'thumbs'")
            th = a.wait(lambda: len(a.els("thumb")) >= 4 and a.els("thumb"), 8, "thumbnails")
            th[3].click()
            a.wait(lambda: a.tab("t.page") == 3, 5, "page 4 via thumbnail")
            ok("view.thumbnails", True, f"{len(th)} thumbnails; clicking #4 went to page 4")
        with check("view.outline"):
            a.click("sidebar-outline")
            items = a.wait(lambda: len(a.els("outline-item")) >= 3 and a.els("outline-item"), 8, "bookmarks")
            target = [i for i in items if i.text.strip() == "Chapter 3"][0]
            target.click()
            a.wait(lambda: a.tab("t.page") == 2, 5, "chapter 3")
            ok("view.outline", True, f"{len(items)} top-level bookmarks; 'Chapter 3' -> page 3")
        with check("view.search", "view.search.case", "view.search.whole_word"):
            expect = sum(len(p.search_for("BLUEHERON")) for p in O.open_pdf(F("text.pdf")))
            a.click("sidebar-search")
            q = a.el("search-input")
            q.clear()
            q.send_keys("BLUEHERON")
            a.wait(lambda: "of" in a.el("search-count").text, 10, "search results")
            n = len(a.js("return window.__pl.activeTab().search.hits"))
            marks = a.wait(lambda: len(a.els("search-hit")), 5, "highlights")
            ok("view.search", n == expect and marks > 0, f"{n} hits (PyMuPDF finds {expect}); {marks} highlighted on screen")
            ok("view.search.case", len(search_hits(a, "blueheron", case=True)) == 0 and len(search_hits(a, "blueheron")) == expect, "match case: 0 vs case-insensitive matches")
            whole = len(search_hits(a, "Corp", whole=True))
            part = len(search_hits(a, "Corp"))
            ok("view.search.whole_word", whole == 0 and part > 0, f"'Corp' whole word {whole}, partial {part}")
            a.click("sidebar-thumbs")
        with check("view.select_copy"):
            a.js("window.__pl.activeTab().go(0)"); time.sleep(0.5)
            select_line(a, 0, 1)
            sel = a.js("return window.getSelection().toString()")
            truth = O.text(F("text.pdf"), 0)
            words = [w for w in sel.split() if len(w) > 3]
            ok("view.select_copy", len(words) >= 4 and all(w in truth for w in words), f"selected '{sel[:60]}…' all words in the PDF text")
            a.js("window.getSelection().removeAllRanges()")
        with check("view.links.internal", "view.links.back_forward"):
            a.run_async("pl.A.setZoomMode('fit-page')"); a.js("window.__pl.activeTab().go(0)"); time.sleep(0.6)
            links = a.wait(lambda: [l for l in a.d.find_elements(By.CSS_SELECTOR, '[data-page="0"] [data-testid=link]')], 8, "links")
            links[0].click()
            a.wait(lambda: a.tab("t.page") == 2, 5, "link target")
            ok("view.links.internal", True, "link on page 1 -> page 3")
            a.run_async("pl.A.goBack()")
            a.wait(lambda: a.tab("t.page") == 0, 5, "back")
            a.run_async("pl.A.goForward()")
            a.wait(lambda: a.tab("t.page") == 2, 5, "forward")
            ok("view.links.back_forward", True, "back -> page 1, forward -> page 3")
        with check("security.link_confirm"):
            a.js("window.__pl.activeTab().go(1)"); time.sleep(0.6)
            ext = a.wait(lambda: a.d.find_elements(By.CSS_SELECTOR, '[data-page="1"] [data-testid=link]'), 8, "external link")
            ext[0].click()
            a.el("dialog-confirm")
            txt = a.text_of("dialog-confirm", "example.com")
            time.sleep(0.5)
            still_open = bool(a.els("dialog-confirm"))
            a.click("confirm-cancel")
            ok("security.link_confirm", "https://example.com/" in txt and still_open,
               "external link shows https://example.com/ and waits for confirmation (nothing opened)")
        with check("view.properties"):
            a.run_async("pl.C.runCommand('file.properties')")
            dlg = a.el("dialog-properties")
            a.wait(lambda: "Paperlight test document" in dlg.text, 5, "metadata")
            ok("view.properties", "Paperlight Tests" in dlg.text and "5" in dlg.text, "title, author, page count shown")
            dlg.send_keys(Keys.ESCAPE)
        with check("view.reading_mode"):
            a.run_async("await pl.A.toggleFullscreen()"); time.sleep(0.8)
            hidden = a.js("return !document.querySelector('header.chrome')")
            a.run_async("await pl.A.toggleFullscreen()"); time.sleep(0.6)
            back = a.js("return !!document.querySelector('header.chrome')")
            ok("view.reading_mode", hidden and back, "chrome hidden in reading mode and back after")
        with check("view.night_mode"):
            a.run_async("pl.A.toggleNight()"); time.sleep(0.3)
            f = a.js("return getComputedStyle(document.querySelector('.page-paper')).filter")
            a.run_async("pl.A.toggleNight()")
            ok("view.night_mode", "invert" in f, f"page filter: {f}")
        with check("view.read_aloud"):
            a.js("window.__pl.activeTab().go(0)")
            a.js("window.__pl.R.readAloudState.on = true")
            a.wait(lambda: a.js("return window.__pl.R.readAloudState.started"), 15, "speech start")
            s1 = a.js("return window.__pl.R.readAloudState.index")
            a.wait(lambda: a.js("return window.__pl.R.readAloudState.index") > s1, 25, "next sentence")
            sent = a.js("return window.__pl.R.readAloudState.sentence")
            a.js("window.__pl.R.readAloudState.on = false; window.__pl.R.stop()")
            ok("view.read_aloud", bool(sent), f"speech started and advanced to sentence {s1 + 1}+: '{sent[:50]}'")
        with check("view.tabs"):
            a.open(F("form.pdf"))
            n2 = a.js("return window.__pl.tabs.list.length")
            a.els("tab")[0].click()
            first = a.tab("t.name")
            a.els("tab-close")[1].click()
            time.sleep(0.4)
            n1 = a.js("return window.__pl.tabs.list.length")
            ok("view.tabs", n2 == 2 and first == "text.pdf" and n1 == 1, f"2 tabs, switched to {first}, closed one -> {n1}")
        with check("view.recent"):
            a.click("tab-home")
            items = a.wait(lambda: a.els("recent-item"), 5, "recent list")
            names = [i.text for i in items]
            ok("view.recent", any("text.pdf" in n for n in names) and any("form.pdf" in n for n in names), f"{len(items)} recent files incl. text.pdf, form.pdf")
            items[0].click()
            a.wait_doc()
        with check("view.restore_position"):
            p = fresh("text.pdf")
            a.open(p)
            a.js("window.__pl.activeTab().go(3)")
            a.run_async("pl.A.setZoom(pl.activeTab(), 150)")
            time.sleep(0.8)
            a.run_async("await pl.A.closeTab(pl.tabs.active, true)")
            time.sleep(0.5)
            a.open(p)
            time.sleep(0.8)
            pg = a.tab("t.page")
            z = a.tab("Math.round(window.__pl.A.effectiveScale(t) / (96/72) * 100)")
            ok("view.restore_position", pg == 3 and z == 150, f"reopened at page {pg + 1}, {z}%")
        with check("view.password_open"):
            a.run_async("pl.A.openPaths([arguments[0]])", F("encrypted.pdf"))
            dlg = a.el("dialog-password")
            inp = a.el("password-input")
            inp.send_keys("wrong", Keys.ENTER)
            a.wait(lambda: "not correct" in a.el("dialog-password").text, 5, "wrong password message")
            inp = a.el("password-input")
            inp.clear()
            inp.send_keys("secret", Keys.ENTER)
            a.wait(lambda: a.tab("t.name") == "encrypted.pdf", 8, "opened")
            ok("view.password_open", True, "wrong password refused; 'secret' opened it")
            _ = dlg
        with check("view.auto_reload"):
            p = fresh("text.pdf")
            a.open(p)
            time.sleep(2.5)
            import pymupdf
            d = pymupdf.open(p)
            d.new_page()
            d.saveIncr()
            d.close()
            a.wait(lambda: a.tab("t.count") == 6, 10, "reload")
            ok("view.auto_reload", True, "file changed on disk (page added) -> tab reloaded with 6 pages")
        with check("view.big_file"):
            t0 = time.time()
            a.open(F("big-1000.pdf"))
            n = a.tab("t.count")
            a.js("window.__pl.activeTab().go(899)")
            a.wait(lambda: a.js("return [...document.querySelectorAll('[data-page=\"899\"] img.tile')].some(i => i.complete && i.naturalWidth > 0)"), 10, "page 900 tiles")
            ok("view.big_file", n == 1000, f"1,000 pages; jumped to page 900 and painted in {time.time() - t0:.1f}s")
        with check("view.other_formats"):
            a.open(F("photo.png"))
            n1 = a.tab("t.count")
            a.open(F("comic.cbz"))
            n2 = a.tab("t.count")
            ok("view.other_formats", n1 == 1 and n2 == 3, f"PNG -> {n1} page, CBZ -> {n2} pages")
        with check("view.cjk"):
            a.open(F("cjk.pdf"))
            n = len(search_hits(a, "你好"))
            ok("view.cjk", n >= 1, f"'你好' found {n}x")
        with check("view.attachments"):
            a.open(F("attachments.pdf"))
            a.js("window.__pl.ui.sidebarOpen = true; window.__pl.ui.sidebarTab = 'attachments'")
            saves = a.wait(lambda: a.els("attachment-save"), 6, "attachments")
            ok("view.attachments", len(saves) == 2, f"{len(saves)} attachments listed")
    finally:
        a.close()


def g_comment():
    p = fresh("text.pdf")
    a = H.App([p])
    try:
        fit_page(a)
        a.click("mode-comment")
        time.sleep(0.3)
        # text markup through real selections
        for i, (tool, sub) in enumerate([("highlight", "Highlight"), ("underline", "Underline"), ("strikeout", "StrikeOut"), ("squiggly", "Squiggly")]):
            fid = f"comment.{tool}"
            with check(fid):
                a.click(f"tool-{tool}")
                before = len(annots_now(a))
                select_line(a, 0, 1 + i)
                a.wait(lambda: len(annots_now(a)) > before, 8, sub)
                kinds = [x["kind"] for x in annots_now(a)]
                ok(fid, sub in kinds, f"{sub} created from a text selection")
        shapes = [
            ("rect", [(80, 660), (200, 720)], "Square"),
            ("ellipse", [(220, 660), (330, 720)], "Circle"),
            ("line", [(350, 660), (480, 700)], "Line"),
            ("arrow", [(350, 710), (480, 740)], "Line"),
            ("pen", [(80, 760), (110, 780), (140, 760), (170, 790), (200, 765)], "Ink"),
        ]
        for tool, pts, kind in shapes:
            fid = f"comment.{tool}"
            with check(fid):
                a.click(f"tool-{tool}")
                n = len(annots_now(a))
                drag(a, 0, pts)
                a.wait(lambda: len(annots_now(a)) > n, 8, kind)
                last = annots_now(a)[-1]
                ok(fid, last["kind"] == kind and (tool != "arrow" or last["line_end"] == "open"), f"{kind} drawn by mouse")
        with check("comment.polygon"):
            a.click("tool-polygon")
            n = len(annots_now(a))
            for pt in [(420, 560), (500, 560), (470, 620)]:
                click_at(a, 0, *pt)
            click_at(a, 0, 470, 620, double=True)
            a.wait(lambda: len(annots_now(a)) > n, 8, "polygon")
            ok("comment.polygon", annots_now(a)[-1]["kind"] == "Polygon", "3-point polygon by clicks + double-click")
        with check("comment.note"):
            a.click("tool-note")
            n = len(annots_now(a))
            click_at(a, 0, 520, 90)
            ed = a.el("annot-editor")
            ed.send_keys("Remember to check the totals")
            a.d.find_element(By.CSS_SELECTOR, "[data-testid=mode-comment]").click()
            a.wait(lambda: any(x["kind"] == "Text" and "totals" in x["contents"] for x in annots_now(a)), 8, "note text")
            ok("comment.note", True, "sticky note placed and its text saved")
        with check("comment.freetext"):
            a.click("tool-freetext")
            click_at(a, 0, 300, 40)
            ed = a.el("annot-editor")
            ed.send_keys("Reviewed by QA")
            a.d.find_element(By.CSS_SELECTOR, "[data-testid=mode-comment]").click()
            a.wait(lambda: any(x["kind"] == "FreeText" and "Reviewed" in x["contents"] for x in annots_now(a)), 8, "text box")
            ok("comment.freetext", True, "text box with typed text")
        with check("comment.stamp"):
            a.js("window.__pl.ui.stamp = 'Approved'; window.__pl.ui.tool = 'stamp'")
            n = len(annots_now(a))
            click_at(a, 0, 360, 560)
            a.wait(lambda: len(annots_now(a)) > n, 8, "stamp")
            ok("comment.stamp", annots_now(a)[-1]["kind"] == "Stamp", "Approved stamp placed")
        with check("comment.image_stamp"):
            a.js("window.__pl.ui.pendingImage = {path: arguments[0], w: 800, h: 600}; window.__pl.ui.tool = 'image-stamp'", F("photo.png"))
            n = len(annots_now(a))
            click_at(a, 0, 80, 520)
            a.wait(lambda: len(annots_now(a)) > n, 8, "image stamp")
            ok("comment.image_stamp", annots_now(a)[-1]["image"], "image stamp placed (movable annotation)")
        with check("comment.eraser"):
            # An L-shaped stroke (the middle of its bounding box is empty paper) and two short ones.
            a.js("window.__pl.ui.tool = 'pen'")
            n0 = len(annots_now(a))
            drag(a, 0, [(100, 620), (200, 620), (300, 620), (300, 690), (300, 760)])
            wait_annots(a, n0 + 1)
            drag(a, 0, [(110, 790), (210, 790)])
            wait_annots(a, n0 + 2)
            drag(a, 0, [(110, 815), (210, 815)])
            wait_annots(a, n0 + 3)
            inks = [x for x in annots_now(a) if x["kind"] == "Ink"]
            stroke_l, short1, short2 = inks[-3]["id"], inks[-2]["id"], inks[-1]["id"]
            ids = lambda: {x["id"] for x in annots_now(a)}
            a.js("window.__pl.ui.tool = 'eraser'")
            click_at(a, 0, 200, 690)  # inside the L's box but off its line: nothing may go
            time.sleep(0.8)
            kept = stroke_l in ids()
            click_at(a, 0, 200, 620)  # on the line
            a.wait(lambda: stroke_l not in ids(), 8, "stroke erased")
            drag(a, 0, [(160, 780), (160, 800), (160, 825)])  # one drag across both short strokes
            a.wait(lambda: short1 not in ids() and short2 not in ids(), 8, "both strokes erased by one drag")
            a.click("mode-fill")
            in_fill = bool(a.els("tool-eraser"))
            a.click("mode-comment")
            ok("comment.eraser", kept and in_fill,
               f"click beside a stroke (inside its box) kept it: {kept}; click on the line erased it; one drag erased two strokes; eraser also in Fill & Sign: {in_fill}")
        doc = a.doc_id()
        with check("comment.properties", "comment.move", "comment.resize", "comment.delete"):
            sq = [x for x in annots_now(a) if x["kind"] == "Square"][0]
            a.js("window.__pl.ui.tool = 'select'; window.__pl.activeTab().selected = {page: 0, id: arguments[0]}", sq["id"])
            a.el("properties")
            r = a.invoke("annot_update", {"id": doc, "page": 0, "annot": sq["id"], "changes": {"color": "#2f6fed", "opacity": 0.5, "width": 4, "contents": "Blue box"}})
            ok("comment.properties", r["value"]["color"] == "#2f6fed" and abs(r["value"]["opacity"] - 0.5) < 0.01 and r["value"]["width"] == 4, "colour, opacity, width, text changed")
            r0 = r["value"]["rect"]
            r = a.invoke("annot_update", {"id": doc, "page": 0, "annot": sq["id"], "changes": {"offset": [20, 30]}})
            r1 = r["value"]["rect"]
            ok("comment.move", abs(r1[0] - r0[0] - 20) < 1 and abs(r1[1] - r0[1] - 30) < 1, f"{r0[:2]} -> {r1[:2]}")
            r = a.invoke("annot_update", {"id": doc, "page": 0, "annot": sq["id"], "changes": {"rect": [r1[0], r1[1], r1[0] + 200, r1[1] + 90]}})
            r2 = r["value"]["rect"]
            ok("comment.resize", abs((r2[2] - r2[0]) - 200) < 6, f"width now {r2[2] - r2[0]:.0f}pt")
            circ = [x for x in annots_now(a) if x["kind"] == "Circle"][0]
            a.js("window.__pl.activeTab().selected = {page: 0, id: arguments[0]}", circ["id"])
            a.click("annot-delete")
            a.wait(lambda: not any(x["kind"] == "Circle" for x in annots_now(a)), 6, "deleted")
            ok("comment.delete", True, "ellipse deleted from the properties panel")
        with check("comment.sidebar"):
            a.js("window.__pl.ui.sidebarOpen = true; window.__pl.ui.sidebarTab = 'comments'")
            items = a.wait(lambda: a.els("comment-item"), 6, "comments list")
            ok("comment.sidebar", len(items) == len(annots_now(a)), f"{len(items)} comments listed")
        dest = out("commented.pdf")
        save_as(a, dest)
        types = [x["type"] for x in O.annots(dest)]
        pyp = [t for _, t in O.pypdf_annot_subtypes(dest)]
        record("comment.oracle_types", True, f"PyMuPDF sees {sorted(set(types))}; pypdf sees {sorted(set(pyp))}")
        for fid, need in [("comment.highlight", "Highlight"), ("comment.underline", "Underline"), ("comment.strikeout", "StrikeOut"), ("comment.squiggly", "Squiggly"),
                          ("comment.note", "Text"), ("comment.freetext", "FreeText"), ("comment.rect", "Square"), ("comment.line", "Line"),
                          ("comment.polygon", "Polygon"), ("comment.stamp", "Stamp")]:
            if need not in types or f"/{need}" not in pyp:
                record(fid, False, f"{need} missing in the saved file (PyMuPDF {need in types}, pypdf {f'/{need}' in pyp})")
        bl = [x for x in O.annots(dest) if x["type"] == "Square"][0]
        if not (bl["stroke"] and abs(bl["stroke"][2] - 0.929) < 0.02 and bl["contents"] == "Blue box"):
            record("comment.properties", False, f"saved square colour/contents wrong: {bl}")
    finally:
        a.close()

    # undo / redo restores identical renders; Ctrl+S appends incrementally
    p = fresh("text.pdf")
    orig = open(p, "rb").read()
    a = H.App([p])
    try:
        with check("comment.undo_redo"):
            doc = a.doc_id()
            base = out("undo-base.pdf")
            save_as(a, base)
            a.invoke("close_doc", {"id": doc})
            a.run_async("await pl.A.closeTab(0, true)")
            q = fresh("text.pdf")
            a.open(q)
            doc = a.doc_id()
            ops = [
                {"type": "shape", "shape": "rect", "rect": [80, 100, 200, 160], "color": "#e5484d", "width": 2, "opacity": 1},
                {"type": "markup", "subtype": "highlight", "quads": [[72, 110, 300, 110, 72, 124, 300, 124]], "color": "#ffd400", "opacity": 1},
                {"type": "ink", "strokes": [[[100, 300], [150, 340], [200, 300]]], "color": "#2f6fed", "width": 2, "opacity": 1},
                {"type": "note", "at": [400, 300], "text": "x", "color": "#ffd400"},
                {"type": "line", "a": [100, 400], "b": [300, 450], "color": "#000000", "width": 1, "opacity": 1, "arrow_end": True},
            ]
            for sp in ops:
                a.invoke("annot_create", {"id": doc, "page": 0, "spec": sp})
            a.invoke("pages_rotate", {"id": doc, "pages": [1], "delta": 90})
            a.invoke("stamp", {"id": doc, "spec": {"kind": "footer", "text": "UNDOTEST", "size": 10, "color": "#000000"}})
            a.invoke("pages_insert_blank", {"id": doc, "at": 2})
            a.invoke("pages_delete", {"id": doc, "pages": [4]})
            a.invoke("annot_create", {"id": doc, "page": 1, "spec": {"type": "shape", "shape": "ellipse", "rect": [80, 100, 200, 160], "color": "#000000", "width": 1, "opacity": 1}})
            for _ in range(10):
                a.invoke("undo", {"id": doc})
            # capture the undone state without saving (a full save starts a new undo history)
            und = out("undo-after.pdf")
            a.invoke("pages_extract", {"id": doc, "pages": list(range(len(a.invoke("doc_info", {"id": doc})["sizes"]))), "dest": und})
            diffs = [O.pixel_diff(O.render(base, i), O.render(und, i)) for i in range(5)]
            same_count = O.page_count(und) == 5 and len(O.annots(und)) == 0
            for _ in range(10):
                a.invoke("redo", {"id": doc})
            red = out("redo-after.pdf")
            save_as(a, red)
            ok("comment.undo_redo", max(diffs) < 0.5 and same_count and len(O.annots(red)) == 6 and O.page_count(red) == 5 and "UNDOTEST" in O.text(red),
               f"10 mixed edits undone: pages identical (max diff {max(diffs):.2f}); redone: 6 comments, footer back")
        with check("comment.save_incremental"):
            a.open(p)
            doc = a.doc_id()
            a.invoke("annot_create", {"id": doc, "page": 0, "spec": {"type": "note", "at": [300, 300], "text": "incremental", "color": "#ffd400"}})
            a.click("save")
            a.wait(lambda: not a.tab("t.dirty"), 8, "saved")
            ok("comment.save_incremental", O.ends_with_original(orig, p) and len(orig) < os.path.getsize(p) and any("incremental" in x["contents"] for x in O.annots(p)),
               f"saved file = original {len(orig)} bytes + appended update ({os.path.getsize(p) - len(orig)} bytes)")
    finally:
        a.close()


def g_fill():
    p = fresh("form.pdf")
    a = H.App([p])
    try:
        fit_page(a)
        doc = a.doc_id()
        with check("fill.text"):
            f = a.wait(lambda: [e for e in a.els("field-text") if e.get_attribute("data-name") == "full_name"][0], 8, "name field")
            f.click()
            f.send_keys("Ada Lovelace")
            a.d.find_element(By.CSS_SELECTOR, "[data-testid=page-input]").click()
            a.wait(lambda: any(x["name"] == "full_name" and x["value"] == "Ada Lovelace" for x in a.invoke("fields_page", {"id": doc, "page": 0})), 8, "value")
            ok("fill.text", True, "typed into 'full_name'")
        with check("fill.multiline"):
            f = [e for e in a.els("field-text") if e.get_attribute("data-name") == "notes"][0]
            f.click()
            f.send_keys("Line one", Keys.ENTER, "Line two")
            a.d.find_element(By.CSS_SELECTOR, "[data-testid=page-input]").click()
            a.wait(lambda: any(x["name"] == "notes" and "Line two" in x["value"] for x in a.invoke("fields_page", {"id": doc, "page": 0})), 8, "notes")
            ok("fill.multiline", True, "two lines in 'notes'")
        with check("fill.checkbox"):
            cb = [e for e in a.els("field-checkbox") if e.get_attribute("data-name") == "agree"][0]
            cb.click()
            a.wait(lambda: any(x["name"] == "agree" and x["value"] not in ("", "Off") for x in a.invoke("fields_page", {"id": doc, "page": 0})), 8, "checked")
            ok("fill.checkbox", True, "'agree' ticked")
        with check("fill.radio"):
            rb = [e for e in a.els("field-radio") if e.get_attribute("data-name") == "colour"]
            rb[1].click()
            time.sleep(0.6)
            vals = [x for x in a.invoke("fields_page", {"id": doc, "page": 0}) if x["name"] == "colour"]
            on = [x for x in vals if x["value"] not in ("", "Off")]
            ok("fill.radio", len(on) >= 1, f"radio group value: {on[0]['value'] if on else None}")
        with check("fill.combo"):
            from selenium.webdriver.support.ui import Select
            sel = [e for e in a.els("field-choice") if e.get_attribute("data-name") == "country"][0]
            Select(sel).select_by_value("Japan")
            a.wait(lambda: any(x["name"] == "country" and x["value"] == "Japan" for x in a.invoke("fields_page", {"id": doc, "page": 0})), 8, "Japan")
            ok("fill.combo", True, "dropdown -> Japan")
        with check("fill.list_multi"):
            fid = [x for x in a.invoke("fields_page", {"id": doc, "page": 0}) if x["name"] == "skills"][0]["id"]
            a.invoke("field_set", {"id": doc, "page": 0, "field": fid, "value": "Rust", "values": ["Rust", "PDF"]})
            got = [x for x in a.invoke("fields_page", {"id": doc, "page": 0}) if x["name"] == "skills"][0]["selected"]
            ok("fill.list_multi", set(got) == {"Rust", "PDF"}, f"selected {got}")
        a.click("mode-fill")
        time.sleep(0.3)
        with check("fill.add_text"):
            a.click("tool-fill-text")
            n = len(annots_now(a))
            click_at(a, 0, 80, 700)
            ed = a.el("annot-editor")
            ed.send_keys("Filled by hand")
            a.d.find_element(By.CSS_SELECTOR, "[data-testid=mode-fill]").click()
            a.wait(lambda: len(annots_now(a)) > n, 8, "text")
            ok("fill.add_text", annots_now(a)[-1]["contents"] == "Filled by hand", "text placed on the page")
        with check("fill.marks"):
            kinds = []
            for tool, x in [("check", 300), ("cross", 330), ("dot", 360)]:
                a.click(f"tool-{tool}")
                n = len(annots_now(a))
                click_at(a, 0, x, 700)
                a.wait(lambda: len(annots_now(a)) > n, 8, tool)
                kinds.append(annots_now(a)[-1]["kind"])
            ok("fill.marks", kinds == ["Ink", "Ink", "Circle"], f"marks: {kinds}")
        with check("fill.date"):
            a.click("tool-date")
            n = len(annots_now(a))
            click_at(a, 0, 400, 700)
            a.wait(lambda: len(annots_now(a)) > n, 8, "date")
            c = annots_now(a)[-1]["contents"]
            ok("fill.date", any(ch.isdigit() for ch in c), f"date text '{c}'")
        with check("fill.signature_draw"):
            a.click("tool-signature")
            n = len(annots_now(a))
            click_at(a, 0, 220, 720)
            a.click("sig-tab-draw")
            cv = a.el("sig-canvas")
            ActionChains(a.d, duration=20).move_to_element_with_offset(cv, -150, 10).click_and_hold().move_by_offset(60, -30).move_by_offset(60, 40).move_by_offset(60, -30).move_by_offset(60, 30).release().perform()
            a.click("sig-save-use")
            a.wait(lambda: len(annots_now(a)) > n, 8, "signature")
            saved = a.invoke("signatures_get")
            ok("fill.signature_draw", annots_now(a)[-1]["kind"] == "Ink" and len(saved) >= 1, f"drawn signature placed as ink; {len(saved)} saved for reuse")
        with check("fill.signature_type"):
            a.click("tool-initials")
            n = len(annots_now(a))
            click_at(a, 0, 420, 760)
            a.click("sig-tab-type")
            a.el("sig-typed").send_keys("A.L.")
            a.click("sig-use-once")
            a.wait(lambda: len(annots_now(a)) > n, 8, "typed")
            ok("fill.signature_type", annots_now(a)[-1]["image"], "typed initials placed as an image")
        dest = out("filled.pdf")
        save_as(a, dest)
        f = O.fields(dest)
        pf = O.pypdf_fields(dest)
        good = f.get("full_name") == "Ada Lovelace" and f.get("country") == "Japan" and str(pf.get("full_name")) == "Ada Lovelace"
        record("fill.oracle", good, f"PyMuPDF {dict((k, f[k]) for k in ('full_name', 'country', 'agree'))}; pypdf full_name={pf.get('full_name')}")
        if not good:
            record("fill.text", False, f"saved values wrong: {f}")
        with check("fill.reset"):
            q = fresh("form.pdf")
            a.open(q)
            d2 = a.doc_id()
            fid = [x for x in a.invoke("fields_page", {"id": d2, "page": 0}) if x["name"] == "full_name"][0]["id"]
            a.invoke("field_set", {"id": d2, "page": 0, "field": fid, "value": "Temp"})
            a.invoke("fields_reset", {"id": d2})
            v = [x for x in a.invoke("fields_page", {"id": d2, "page": 0}) if x["name"] == "full_name"][0]["value"]
            ok("fill.reset", v == "", f"after Clear form: '{v}'")
        with check("fill.fields_in_fill_mode"):
            # Fill & Sign starts with its Add text tool: form fields must still be fillable there
            a.click("mode-fill")
            tool = a.js("return window.__pl.ui.tool")
            f = a.wait(lambda: [e for e in a.els("field-text") if e.get_attribute("data-name") == "full_name"][0], 8, "name field in Fill & Sign")
            f.click()
            f.send_keys("Grace Hopper")
            a.d.find_element(By.CSS_SELECTOR, "[data-testid=page-input]").click()
            a.wait(lambda: any(x["name"] == "full_name" and x["value"] == "Grace Hopper" for x in a.invoke("fields_page", {"id": d2, "page": 0})), 8, "value")
            loose = [x for x in a.invoke("annots_page", {"id": d2, "page": 0}) if x["kind"] == "FreeText"]
            a.click("mode-view")
            ok("fill.fields_in_fill_mode", tool != "select" and not loose,
               f"Fill & Sign with its '{tool}' tool: clicking the field filled it ('Grace Hopper'), no loose text box added ({len(loose)})")
        with check("fill.flatten"):
            a.open(dest)
            d3 = a.doc_id()
            a.invoke("flatten", {"id": d3, "annotsToo": True, "fields": True})
            fl = out("flattened.pdf")
            save_as(a, fl)
            ok("fill.flatten", O.widget_count(fl) == 0 and len(O.annots(fl)) == 0 and "Ada Lovelace" in O.text(fl), "0 fields, 0 comments; values now page text")
    finally:
        a.close()


def g_edit():
    p = fresh("text.pdf")
    a = H.App([p])
    try:
        fit_page(a)
        doc = a.doc_id()
        with check("edit.text"):
            a.click("mode-edit")
            a.click("tool-edit-text")
            blocks = a.wait(lambda: a.els("edit-block"), 8, "text blocks")
            # the paragraph block is the tallest one
            heights = [b.size["height"] for b in blocks]
            blocks[heights.index(max(heights))].click()
            ed = a.el("text-editor")
            ed.send_keys(Keys.CONTROL, "a")
            ed.send_keys("This paragraph was rewritten in Paperlight. EDITMARKER")
            ed.send_keys(Keys.CONTROL, Keys.ENTER)
            a.wait(lambda: "EDITMARKER" in a.invoke("plain_text", {"id": doc, "from": 0, "to": 1}), 10, "edited text")
            dest = out("edited.pdf")
            save_as(a, dest)
            t = O.text(dest, 0)
            before = O.render(F("text.pdf"), 0, 72)
            after = O.render(dest, 0, 72)
            # the blue box below the text must be untouched
            box = (72, 660, 300, 720)
            d = O.pixel_diff(before.crop(box), after.crop(box))
            ok("edit.text", "EDITMARKER" in t and "PAGEMARK001" not in t and d < 1.0, f"new text in, old text gone, drawing below unchanged (diff {d:.2f})")
        with check("edit.add_text"):
            a.click("tool-add-text")
            click_at(a, 0, 80, 760)
            ed = a.el("text-editor")
            ed.send_keys("Added as page content ADDMARKER")
            a.el("mode-edit").click()
            a.wait(lambda: "ADDMARKER" in a.invoke("plain_text", {"id": doc, "from": 0, "to": 1}), 10, "added text")
            ok("edit.add_text", not any(x["kind"] == "FreeText" for x in annots_now(a)), "text is part of the page (no annotation)")
        with check("edit.add_image"):
            n0 = len(a.invoke("page_text", {"id": doc, "page": 0})["images"])
            a.js("window.__pl.ui.pendingImage = {path: arguments[0], w: 800, h: 600}; window.__pl.ui.tool = 'add-image'", F("photo.jpg"))
            click_at(a, 0, 330, 560)
            a.wait(lambda: len(a.invoke("page_text", {"id": doc, "page": 0})["images"]) > n0, 10, "image")
            ok("edit.add_image", True, "image added to the page")
        with check("edit.link_add", "edit.link_remove"):
            a.invoke("add_link", {"id": doc, "page": 0, "rect": [72, 600, 220, 620], "uri": "https://paperlight.example/", "targetPage": None})
            dest = out("links.pdf")
            save_as(a, dest)
            has = any(l.get("uri") == "https://paperlight.example/" for l in O.links(dest, 0))
            ok("edit.link_add", has, "link to https://paperlight.example/ saved")
            a.invoke("remove_links", {"id": doc, "page": 0, "rect": [72, 600, 220, 620]})
            dest2 = out("links-removed.pdf")
            save_as(a, dest2)
            ok("edit.link_remove", not any(l.get("uri") == "https://paperlight.example/" for l in O.links(dest2, 0)), "link removed")
        with check("edit.header", "edit.footer", "edit.page_numbers", "edit.watermark"):
            for spec in [
                {"kind": "header", "text": "HEADERMARK", "size": 9, "color": "#333333", "align": "left"},
                {"kind": "footer", "text": "FOOTERMARK", "size": 9, "color": "#333333", "align": "right"},
                {"kind": "footer", "text": "Page {n} of {total}", "size": 9, "color": "#333333", "align": "center"},
                {"kind": "watermark", "text": "DRAFTWM", "size": 60, "color": "#c42b1c", "opacity": 0.3, "angle": 45},
            ]:
                a.invoke("stamp", {"id": doc, "spec": spec})
            dest = out("stamped.pdf")
            save_as(a, dest)
            pages = [O.text(dest, i) for i in range(5)]
            ok("edit.header", all("HEADERMARK" in t for t in pages), "on all 5 pages")
            ok("edit.footer", all("FOOTERMARK" in t for t in pages), "on all 5 pages")
            ok("edit.page_numbers", all(f"Page {i + 1} of 5" in pages[i] for i in range(5)), "'Page n of 5' on each page")
            ok("edit.watermark", all("DRAFTWM" in t for t in pages), "watermark on all 5 pages")
        with check("edit.crop"):
            a.invoke("pages_crop", {"id": doc, "pages": [0], "rect": [50, 50, 400, 500]})
            dest = out("cropped.pdf")
            save_as(a, dest)
            w, h = O.page_sizes(dest)[0]
            ok("edit.crop", abs(w - 350) < 1 and abs(h - 450) < 1, f"page 1 now {w}x{h} pt")
        # images: delete / replace on the images fixture
        q = fresh("images.pdf")
        a.open(q)
        d2 = a.doc_id()
        with check("edit.delete_image"):
            imgs = a.invoke("page_text", {"id": d2, "page": 0})["images"]
            a.invoke("delete_image", {"id": d2, "page": 0, "rect": imgs[0]})
            dest = out("img-deleted.pdf")
            save_as(a, dest)
            ok("edit.delete_image", O.image_count(dest, 0) == 0 and "Image page 1" in O.text(dest, 0), "image gone, text kept")
        with check("edit.replace_image"):
            imgs = a.invoke("page_text", {"id": d2, "page": 1})["images"]
            r = imgs[0]
            a.invoke("delete_image", {"id": d2, "page": 1, "rect": r})
            a.invoke("add_image", {"id": d2, "page": 1, "rect": r, "source": {"path": F("photo.jpg"), "png_base64": None}})
            dest = out("img-replaced.pdf")
            save_as(a, dest)
            ok("edit.replace_image", O.image_count(dest, 1) == 1, "page 2 shows the new image")
    finally:
        a.close()


def fingerprints(path):
    import re
    return [int(m.group(1)) if (m := re.search(r"Fingerprint page (\d+)", O.text(path, i))) else 0 for i in range(O.page_count(path))]


def g_organize():
    p = fresh("text.pdf")
    a = H.App([p])
    try:
        doc = a.doc_id()
        with check("organize.rotate", "organize.delete", "organize.reorder", "organize.duplicate", "organize.insert_blank"):
            a.click("mode-organize")
            cells = a.wait(lambda: a.els("org-page"), 8, "organize grid")
            cells[0].click()
            a.click("org-rotate-right")
            time.sleep(0.8)
            a.invoke("pages_reorder", {"id": doc, "order": [4, 3, 2, 1, 0]})
            a.invoke("pages_delete", {"id": doc, "pages": [0]})
            a.invoke("pages_duplicate", {"id": doc, "pages": [0]})
            a.invoke("pages_insert_blank", {"id": doc, "at": 1})
            dest = out("organized.pdf")
            save_as(a, dest)
            fp = fingerprints(dest)
            rot = O.rotations(dest)
            ok("organize.rotate", rot[-1] == 90, f"rotations {rot}")
            ok("organize.reorder", fp[2:] == [4, 3, 2, 1], f"order {fp}")
            ok("organize.delete", 5 not in fp, "page 5 deleted")
            ok("organize.duplicate", fp[0] == 4 and fp[2] == 4, f"page 4 duplicated: {fp}")
            ok("organize.insert_blank", fp[1] == 0 and O.text(dest, 1).strip() == "", "blank page at position 2")
        with check("organize.insert_file", "organize.replace"):
            n = len(a.invoke("doc_info", {"id": doc})["sizes"])
            a.invoke("pages_insert_file", {"id": doc, "at": n, "path": F("table.pdf"), "password": None})
            a.invoke("pages_replace", {"id": doc, "page": 0, "path": F("cjk.pdf"), "srcPage": 0})
            dest = out("inserted.pdf")
            save_as(a, dest)
            ok("organize.insert_file", "TABLEMARKER" in O.text(dest, O.page_count(dest) - 1), "table.pdf appended")
            ok("organize.replace", "你好" in O.text(dest, 0), "page 1 replaced by cjk.pdf page 1")
        a.run_async("pl.A.setMode('view')")
        q = fresh("text.pdf")
        a.open(q)
        d2 = a.doc_id()
        with check("organize.extract"):
            dest = out("extract.pdf")
            a.invoke("pages_extract", {"id": d2, "pages": [1, 2], "dest": dest})
            ok("organize.extract", fingerprints(dest) == [2, 3], f"{fingerprints(dest)}")
        with check("organize.split_every", "organize.split_ranges", "organize.split_bookmarks"):
            dd = os.path.join(H.OUT, "split")
            os.makedirs(dd, exist_ok=True)
            for f in glob.glob(os.path.join(dd, "*")):
                os.remove(f)
            files = a.invoke("pages_split", {"id": d2, "ranges": [[0, 1], [2, 3], [4]], "dir": dd, "stem": "every2"})
            ok("organize.split_every", [O.page_count(f) for f in files] == [2, 2, 1], f"{[os.path.basename(f) for f in files]}")
            files = a.invoke("pages_split", {"id": d2, "ranges": [[0, 1], [2, 3, 4]], "dir": dd, "stem": "ranges"})
            ok("organize.split_ranges", [fingerprints(f) for f in files] == [[1, 2], [3, 4, 5]], "1-2; 3-5")
            outline = a.invoke("outline", {"id": d2})
            starts = sorted({o["page"] for o in outline})
            groups = [list(range(s, (starts[i + 1] if i + 1 < len(starts) else 5))) for i, s in enumerate(starts)]
            files = a.invoke("pages_split", {"id": d2, "ranges": groups, "dir": dd, "stem": "bm"})
            ok("organize.split_bookmarks", len(files) == 5, f"{len(files)} files at {len(starts)} bookmarks")
        with check("organize.combine"):
            info = a.invoke("create_pdf", {"paths": [F("text.pdf"), F("report.docx"), F("photo.jpg")]})
            dest = out("combined.pdf")
            a.invoke("save", {"id": info["id"], "request": {"dest": dest}})
            t = O.text(dest)
            ok("organize.combine", O.page_count(dest) == 5 + 1 + 1 and "WORDMARKER" in t and "PAGEMARK001" in t, f"{O.page_count(dest)} pages: PDF 5 + Word 1 + JPG 1")
    finally:
        a.close()


def office_pids():
    r = subprocess.run(["tasklist", "/FO", "CSV", "/NH"], capture_output=True, text=True).stdout
    return {line.split('","')[0].strip('"').upper(): line for line in r.splitlines() if any(x in line.upper() for x in ("WINWORD", "EXCEL.EXE", "POWERPNT"))}


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *a):
        pass


def g_convert():
    a = H.App([F("text.pdf")])
    srv = None
    try:
        doc = a.doc_id()
        before_office = office_pids()
        with check("convert.to_docx"):
            dest = out("export.docx")
            how = a.invoke("export_office", {"id": doc, "format": "docx", "dest": dest})
            t = O.docx_text(dest)
            ok("convert.to_docx", "Chapter 1" in t and "PAGEMARK001" in t, f"via {how}; docx contains the text")
        with check("security.office_macros"):
            v = a.invoke("office_security_check")["automation_security"]
            ok("security.office_macros", v == 3, f"Word AutomationSecurity read back = {v} (3 = force disable)")
        a.open(F("table.pdf"))
        d_table = a.doc_id()
        with check("convert.to_xlsx"):
            dest = out("export.xlsx")
            a.invoke("export_office", {"id": d_table, "format": "xlsx", "dest": dest})
            cells = O.xlsx_cells(dest)
            ok("convert.to_xlsx", "Apples" in cells and any("2.5" in c for c in cells), f"{len(cells)} cells incl. Apples, 2.50")
        with check("convert.to_pptx"):
            dest = out("export.pptx")
            a.invoke("export_office", {"id": doc, "format": "pptx", "dest": dest})
            slides, pics = O.pptx_info(dest)
            ok("convert.to_pptx", slides == 5 and pics == 5, f"{slides} slides, {pics} pictures")
        with check("convert.to_png", "convert.to_jpg", "convert.to_tiff"):
            from PIL import Image
            dd = os.path.join(H.OUT, "img")
            os.makedirs(dd, exist_ok=True)
            for f in glob.glob(os.path.join(dd, "*")):
                os.remove(f)
            for fmt, fid, pil in [("png", "convert.to_png", "PNG"), ("jpg", "convert.to_jpg", "JPEG"), ("tif", "convert.to_tiff", "TIFF")]:
                files = a.invoke("export_images", {"id": doc, "pages": [0, 1], "dir": dd, "stem": f"pg-{fmt}", "format": fmt, "dpi": 150})
                im = Image.open(files[0])
                ok(fid, len(files) == 2 and im.format == pil and abs(im.size[0] - round(595 / 72 * 150)) <= 2, f"{len(files)} files, {im.format} {im.size}")
        with check("convert.to_txt", "convert.to_html"):
            dest = out("export.txt")
            a.invoke("export_text", {"id": doc, "dest": dest})
            ok("convert.to_txt", "PAGEMARK003" in open(dest, encoding="utf-8").read(), "text file contains page 3 marker")
            dest = out("export.html")
            a.invoke("export_html", {"id": doc, "dest": dest})
            h = open(dest, encoding="utf-8").read()
            ok("convert.to_html", "<html" in h and "BLUEHERON" in h, "HTML with the document text")
        with check("convert.extract_images"):
            a.open(F("images.pdf"))
            dd = os.path.join(H.OUT, "extracted")
            os.makedirs(dd, exist_ok=True)
            files = a.invoke("extract_images", {"id": a.doc_id(), "dir": dd, "stem": "img"})
            ok("convert.extract_images", len(files) >= 1 and all(os.path.getsize(f) > 1000 for f in files), f"{len(files)} image file(s)")
        for fid, files, marker, pages in [
            ("convert.from_docx", ["report.docx"], "WORDMARKER", 1),
            ("convert.from_xlsx", ["sales.xlsx"], "EXCELMARKER", 1),
            ("convert.from_pptx", ["deck.pptx"], "PPTMARKER", 2),
            ("convert.from_images", ["photo.jpg", "photo.png"], None, 2),
            ("convert.from_webp_tiff", ["photo.webp", "multi.tif"], None, 3),
            ("convert.from_cbz", ["comic.cbz"], None, 3),
        ]:
            with check(fid):
                info = a.invoke("create_pdf", {"paths": [F(x) for x in files]})
                dest = out(f"{fid}.pdf")
                a.invoke("save", {"id": info["id"], "request": {"dest": dest}})
                n = O.page_count(dest)
                ok(fid, n == pages and (marker is None or marker in O.text(dest)), f"{n} page(s){' with ' + marker if marker else ''}")
        with check("convert.from_text"):
            info = a.invoke("create_pdf", {"paths": [F("notes.txt"), F("notes.md"), F("page.html")]})
            dest = out("from-text.pdf")
            a.invoke("save", {"id": info["id"], "request": {"dest": dest}})
            t = O.text(dest)
            ok("convert.from_text", all(m in t for m in ("TXTMARKER", "MDMARKER", "HTMLMARKER")) and "SCRIPTRAN" not in t, "TXT, Markdown, HTML converted; page script did not run")
        with check("convert.from_url"):
            os.chdir(H.FIX)
            srv = socketserver.TCPServer(("127.0.0.1", 0), Quiet)
            port = srv.server_address[1]
            threading.Thread(target=srv.serve_forever, daemon=True).start()
            info = a.invoke("url_to_pdf", {"url": f"http://127.0.0.1:{port}/page.html"})
            dest = out("from-url.pdf")
            a.invoke("save", {"id": info["id"], "request": {"dest": dest}})
            ok("convert.from_url", "HTMLMARKER" in O.text(dest) and info["from_internet"], "web page saved as PDF; treated as downloaded")
        with check("convert.compress"):
            a.open(F("images.pdf"))
            d_img = a.doc_id()
            dest = out("compressed.pdf")
            r = a.invoke("save", {"id": d_img, "request": {"dest": dest, "compress": {"dpi": 120, "threshold_dpi": 180, "jpeg_quality": 75}}})
            s0, s1 = os.path.getsize(F("images.pdf")), os.path.getsize(dest)
            sim = O.ssim(O.render(F("images.pdf"), 0, 96), O.render(dest, 0, 96))
            ok("convert.compress", s1 < s0 and O.page_count(dest) == 2 and "Image page 2" in O.text(dest) and sim >= 0.95,
               f"{s0 / 1e6:.1f} MB -> {s1 / 1e6:.2f} MB, SSIM {sim:.3f}")
            _ = r
        with check("convert.ocr"):
            a.open(F("scanned.pdf"))
            d_scan = a.doc_id()
            r = a.invoke("ocr_run", {"id": d_scan, "pages": [], "lang": "en-US", "force": False})
            dest = out("ocr.pdf")
            a.invoke("save", {"id": d_scan, "request": {"dest": dest}})
            sys.path.insert(0, os.path.join(H.ROOT, "tools"))
            words = " ".join(["Scanned letter for recognition", "The meeting is on Tuesday at ten", "Please bring the signed contract", "Reference number 4471 and invoice 9932"]).lower().split()
            got = O.text(dest).lower()
            found = sum(1 for w in words if w in got)
            ok("convert.ocr", found / len(words) >= 0.95 and r["words"] > 0, f"{found}/{len(words)} words searchable after OCR ({r['words']} recognised)")
        with check("convert.office_cleanup"):
            time.sleep(2)
            after = office_pids()
            leaked = set(after) - set(before_office)
            ok("convert.office_cleanup", not leaked, f"Office processes before {sorted(before_office)}, after {sorted(after)}")
    finally:
        if srv:
            srv.shutdown()
        a.close()


def ppt_pids():
    r = subprocess.run(["tasklist", "/FI", "IMAGENAME eq POWERPNT.EXE", "/FO", "CSV", "/NH"], capture_output=True, text=True).stdout
    return {int(line.split('","')[1]) for line in r.splitlines() if "POWERPNT" in line.upper()}


def g_office_ppt_open():
    """A PowerPoint the user already has open stays open through a PDF -> PPTX export.
    The test only ever touches the PowerPoint process it started itself (by PID)."""
    with check("convert.office_cleanup.user_ppt"):
        before = ppt_pids()
        if before:
            record("convert.office_cleanup.user_ppt", True, "PowerPoint was already running; not started or touched by the test")
            return
        user_ppt = H.fresh("deck.pptx")
        subprocess.Popen(["cmd", "/c", "start", "", "/min", user_ppt])
        mine = set()
        end = time.time() + 20
        while time.time() < end and not mine:
            time.sleep(0.5)
            mine = ppt_pids() - before
        time.sleep(4)
        a = None
        try:
            a = H.App([F("text.pdf")])
            dest = out("while-open.pptx")
            a.invoke("export_office", {"id": a.doc_id(), "format": "pptx", "dest": dest})
            time.sleep(2)
            alive = bool(mine) and mine <= ppt_pids()
            slides = O.pptx_info(dest)[0]
            record("convert.office_cleanup.user_ppt", alive and slides == 5,
                   f"user's PowerPoint (pid {sorted(mine)}) {'still running' if alive else 'NOT running'} after the export; export has {slides} slides")
        finally:
            if a:
                a.close()
            for pid in mine:  # only the instance this test started
                subprocess.run(["taskkill", "/PID", str(pid)], capture_output=True)
            time.sleep(3)
            for pid in mine & ppt_pids():
                subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True)


def g_protect():
    a = H.App([fresh("text.pdf")])
    try:
        doc = a.doc_id()
        with check("protect.password", "protect.permissions"):
            dest = out("protected.pdf")
            a.invoke("save", {"id": doc, "request": {"dest": dest, "protect": {"user_password": "open-me", "owner_password": "owner-1", "allow_print": True, "allow_copy": False, "allow_edit": False, "allow_annotate": True, "allow_forms": True}}})
            need, enc = O.is_encrypted(dest, "open-me")
            ok("protect.password", need and "AES" in (enc or "") and "256" in (enc or ""), f"needs password; {enc}")
            import pymupdf
            perm = O.permissions(dest, "open-me")
            ok("protect.permissions", bool(perm & pymupdf.PDF_PERM_PRINT) and not perm & pymupdf.PDF_PERM_COPY, f"print allowed, copy blocked (bits {perm})")
        with check("protect.remove_password"):
            d2 = a.doc_id()
            dest2 = out("unprotected.pdf")
            a.invoke("save", {"id": d2, "request": {"dest": dest2, "remove_protection": True}})
            ok("protect.remove_password", not O.is_encrypted(dest2)[0] and "PAGEMARK001" in O.text(dest2), "opens without a password")
        a.open(fresh("text.pdf"))
        doc = a.doc_id()
        with check("protect.redact_area", "protect.redact_text", "protect.search_redact"):
            a.invoke("annot_create", {"id": doc, "page": 0, "spec": {"type": "redact", "rect": [60, 270, 560, 330]}})
            hits = search_hits(a, "Acme")
            for h in hits:
                a.invoke("annot_create", {"id": doc, "page": h["page"], "spec": {"type": "redact", "quads": h["quads"]}})
            hits = search_hits(a, "BLUEHERON", whole=True)
            for h in hits:
                a.invoke("annot_create", {"id": doc, "page": h["page"], "spec": {"type": "redact", "quads": h["quads"]}})
            a.invoke("apply_redactions", {"id": doc})
            dest = out("redacted.pdf")
            save_as(a, dest)
            t = O.text(dest)
            raw = O.raw_content(dest)
            ok("protect.search_redact", "BLUEHERON" not in t and b"BLUEHERON" not in raw, "'BLUEHERON' gone from text and raw content streams")
            ok("protect.redact_text", "Acme" not in t and b"Acme" not in raw, "'Acme' gone everywhere")
            import pymupdf
            area_text = pymupdf.open(dest)[0].get_text(clip=pymupdf.Rect(60, 270, 560, 330)).strip()
            ok("protect.redact_area", area_text == "", f"nothing left inside the redacted area ('{area_text[:30]}')")
        with check("protect.sanitize"):
            a.open(fresh("attachments.pdf"))
            d3 = a.doc_id()
            dest = out("sanitized.pdf")
            a.invoke("save", {"id": d3, "request": {"dest": dest, "sanitize": True}})
            md = O.metadata(dest)
            ok("protect.sanitize", not md.get("author") and not md.get("title") and not O.embedded_files(dest), f"metadata {dict((k, v) for k, v in md.items() if v)}; attachments {O.embedded_files(dest)}")
    finally:
        a.close()


def g_print():
    a = H.App([F("text.pdf")])
    try:
        with check("print.dialog"):
            a.click("print")
            dlg = a.el("dialog-print")
            sel = a.wait(lambda: [o.text for o in a.el("print-printer").find_elements(By.TAG_NAME, "option")], 8, "printers")
            ok("print.dialog", any("Microsoft Print to PDF" in s for s in sel) and len(dlg.find_elements(By.CSS_SELECTOR, ".pv img")) == 5, f"{len(sel)} printers; preview of 5 pages")
            dlg.send_keys(Keys.ESCAPE)
        with check("print.pages"):
            if os.path.exists(H.PRINT_TO):
                os.remove(H.PRINT_TO)
            a.invoke("print_doc", {"id": a.doc_id(), "options": {"printer": "Microsoft Print to PDF", "pages": [0, 2], "copies": 1, "collate": True, "scaling": "fit", "orientation": "auto", "grayscale": False, "annotations": True, "title": "test"}})
            a.wait(lambda: os.path.exists(H.PRINT_TO) and os.path.getsize(H.PRINT_TO) > 1000, 30, "printed file")
            time.sleep(1)
            n = O.page_count(H.PRINT_TO)
            d = O.pixel_diff(O.render(F("text.pdf"), 2, 50), O.render(H.PRINT_TO, 1, 50))
            ok("print.pages", n == 2 and d < 25, f"printed 2 pages (1 and 3); page 3 matches the original (diff {d:.1f})")
    finally:
        a.close()


def g_ui():
    a = H.App([F("text.pdf")])
    try:
        with check("ui.modes"):
            seen = {}
            for m, tid in [("comment", "tool-highlight"), ("fill", "tool-signature"), ("edit", "tool-edit-text"), ("convert", "cmd-convert.word"), ("protect", "tool-redact-area")]:
                a.click(f"mode-{m}")
                seen[m] = bool(a.el(tid))
            a.click("mode-organize")
            seen["organize"] = bool(a.el("organize"))
            a.click("mode-view")
            ok("ui.modes", all(seen.values()), f"{seen}")
        with check("ui.snap_layouts"):
            # record whether the maximize button ever gets the native-hover highlight
            a.js("window.__maxHot=false;const b=document.querySelector('[data-testid=win-max]');"
                 "new MutationObserver(()=>{if(b.classList.contains('hot'))window.__maxHot=true}).observe(b,{attributes:true});")
            def highlighted():
                try:
                    return bool(a.wait(lambda: a.js("return window.__maxHot"), 3, "hover highlight"))
                except TimeoutError:
                    return False
            ok_, ev = snap_hit_test(highlighted)
            ok("ui.snap_layouts", ok_, ev)
        with check("ui.default_app_detect"):
            # Oracle: the choice Windows stores (newer Windows 11 builds: UserChoiceLatest\ProgId,
            # older: UserChoice). Paperlight must agree, and offer "Set as default" only if not.
            import winreg
            def progid(path):
                try:
                    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, path) as k:
                        return winreg.QueryValueEx(k, "ProgId")[0]
                except OSError:
                    return None
            base = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf"
            effective = progid(base + r"\UserChoiceLatest\ProgId") or progid(base + r"\UserChoice")
            st = a.invoke("default_app_status")
            was = a.js("return window.__pl.tabs.active")
            a.js("window.__pl.tabs.active = -1")
            time.sleep(0.6)
            card = bool(a.els("default-app-button"))
            a.js("window.__pl.tabs.active = arguments[0]", was)  # back to the document for the next checks
            time.sleep(0.4)
            want = (effective or "").lower() == "paperlight.pdf"
            ok("ui.default_app_detect", st["is_default"] == want and card == (not want),
               f"Windows opens .pdf with {effective}; Paperlight says default={st['is_default']}; 'Set as default' card on Home: {card}")
        with check("ui.command_palette"):
            body = a.d.find_element(By.TAG_NAME, "body")
            body.send_keys(Keys.CONTROL, "k")
            inp = a.el("palette-input")
            inp.send_keys("fit page")
            inp.send_keys(Keys.ENTER)
            a.wait(lambda: a.tab("t.zoomMode") == "fit-page", 5, "fit page")
            ok("ui.command_palette", True, "Ctrl+K, typed 'fit page', Enter -> zoom changed")
        with check("ui.shortcuts"):
            a.d.find_element(By.CSS_SELECTOR, ".viewer-scroll").click()
            body = a.d.find_element(By.TAG_NAME, "body")
            # wait for each result (a key handled a moment late still counts; a lost key still fails)
            def settle(read, want, t=3):
                try:
                    return a.wait(lambda: (lambda v: v if v == want else None)(read()), t, str(want))
                except TimeoutError:
                    return read()
            a.run_async("pl.A.setZoomMode('fit-page')")
            body.send_keys(Keys.CONTROL, "2")
            m1 = settle(lambda: a.tab("t.zoomMode"), "fit-width")
            body.send_keys(Keys.CONTROL, "1")
            z = settle(lambda: a.tab("Math.round(window.__pl.A.effectiveScale(t) / (96/72) * 100)"), 100)
            was = a.js("return window.__pl.ui.sidebarOpen")
            body.send_keys(Keys.F4)
            sb = settle(lambda: a.js("return window.__pl.ui.sidebarOpen"), not was) == (not was)
            body.send_keys(Keys.F4)
            ok("ui.shortcuts", m1 == "fit-width" and z == 100 and sb is True, f"Ctrl+2 {m1}, Ctrl+1 {z}%, F4 sidebar {sb}")
        with check("ui.theme.override", "ui.theme.follow_system"):
            sysdark = a.invoke("startup")["dark"]
            cur = a.js("return document.documentElement.dataset.theme")
            ok("ui.theme.follow_system", (cur == "dark") == sysdark, f"Windows dark={sysdark}, app theme={cur}")
            a.run_async("pl.C.runCommand('app.settings')")
            a.click("theme-light"); time.sleep(0.3)
            l = a.js("return document.documentElement.dataset.theme")
            a.click("theme-dark"); time.sleep(0.3)
            d = a.js("return document.documentElement.dataset.theme")
            a.click("theme-system"); time.sleep(0.3)
            s = a.js("return document.documentElement.dataset.theme")
            a.el("dialog-settings").send_keys(Keys.ESCAPE)
            ok("ui.theme.override", l == "light" and d == "dark" and (s == "dark") == sysdark, f"light->{l}, dark->{d}, system->{s}")
        with check("ui.theme.live_switch"):
            res = subprocess.run([r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", os.path.join(H.ROOT, "tests", "system", "set-theme.ps1"), "-Mode", "flip"], capture_output=True, text=True)
            original_dark = "orig=0" in res.stdout
            target = "light" if original_dark else "dark"
            try:
                a.wait(lambda: a.js("return document.documentElement.dataset.theme") == target, 6, f"live switch to {target}")
                ok("ui.theme.live_switch", True, f"Windows switched to {target}; app followed without restart")
            finally:
                subprocess.run([r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", os.path.join(H.ROOT, "tests", "system", "set-theme.ps1"), "-Mode", "restore"], capture_output=True, text=True)
                time.sleep(1.5)
        with check("ui.contrast"):
            worst = {}
            for theme in ["light", "dark"]:
                a.run_async(f"pl.app.settings.theme = '{theme}'; pl.T.applyTheme();")
                time.sleep(0.4)
                ratios = a.js(CONTRAST_JS)
                worst[theme] = min(r for _, r in ratios) if ratios else 0
            a.run_async("pl.app.settings.theme = 'system'; pl.T.applyTheme();")
            ok("ui.contrast", all(v >= 4.5 for v in worst.values()), f"lowest text contrast: light {worst['light']:.2f}, dark {worst['dark']:.2f} (AA needs 4.5)")
        with check("ui.screens"):
            shots = screens(a)
            ok("ui.screens", len(shots) >= 20, f"{len(shots)} screenshots in {os.path.join(H.OUT, 'screens')} (reviewed by hand)")
    finally:
        a.close()


LAYOUT_JS = r"""
const probs = [], W = innerWidth;
const vis = (el) => { const r = el.getBoundingClientRect(), s = getComputedStyle(el); return r.width > 0 && r.height > 0 && s.visibility !== "hidden" && s.display !== "none"; };
const name = (el) => (el.dataset.testid || el.title || el.textContent.trim()).slice(0, 32);
function overlaps(list, where) {
  for (let i = 0; i < list.length; i++) for (let j = i + 1; j < list.length; j++) {
    if (list[i].contains(list[j]) || list[j].contains(list[i])) continue;
    const a = list[i].getBoundingClientRect(), b = list[j].getBoundingClientRect();
    if (Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1)
      probs.push(`${where}: "${name(list[i])}" overlaps "${name(list[j])}"`);
  }
}
const strip = document.querySelector("[data-testid=toolstrip]");
if (strip) {
  const tools = [...strip.querySelectorAll("button")].filter(vis);
  overlaps(tools, "tool strip");
  for (const b of tools) {
    const l = b.querySelector(".lbl");
    if (l && vis(l) && (l.scrollWidth > l.clientWidth + 1 || l.getBoundingClientRect().right > b.getBoundingClientRect().right + 1))
      probs.push(`tool strip: label of "${name(b)}" spills out of its button`);
  }
  const hidden = strip.scrollWidth - strip.clientWidth;
  // overflow is fine only when the user can see and reach it (thin scrollbar, wheel scrolls sideways)
  if (hidden > 1 && getComputedStyle(strip).scrollbarWidth === "none") probs.push(`tool strip: ${hidden}px of tools hidden with no visible way to scroll to them`);
}
const header = document.querySelector("header.chrome");
const ctrls = header ? [...header.querySelectorAll("button, input, select")].filter(vis).filter((el) => !(strip && strip.contains(el))) : [];
overlaps(ctrls, "toolbar");
for (const el of ctrls) { const r = el.getBoundingClientRect(); if (r.right > W + 1 || r.left < -1) probs.push(`toolbar: "${name(el)}" runs off the window`); }
return probs;
"""


def g_layout():
    """Every mode at several window widths: nothing in the toolbar or tool strip may overlap, spill
    out of its button, run off the window, or hide behind a sideways scroll."""
    import ctypes
    from ctypes import wintypes
    u = ctypes.windll.user32
    a = H.App([F("form.pdf")])
    try:
        h = H.main_hwnd()
        dpi = u.GetDpiForWindow(wintypes.HWND(h)) or 96
        problems = {}
        modes = ["view", "comment", "fill", "edit", "organize", "convert", "protect"]
        widths = [800, 1024, 1280, 1366, 1600, 1920]
        with check("ui.layout_widths"):
            for w in widths:
                wr, cr = wintypes.RECT(), wintypes.RECT()
                u.GetWindowRect(wintypes.HWND(h), ctypes.byref(wr))
                u.GetClientRect(wintypes.HWND(h), ctypes.byref(cr))
                dx, dy = (wr.right - wr.left) - cr.right, (wr.bottom - wr.top) - cr.bottom
                u.SetWindowPos(wintypes.HWND(h), None, 0, 0, int(w * dpi / 96) + dx, int(760 * dpi / 96) + dy, 0x0004 | 0x0010)  # NOZORDER | NOACTIVATE
                time.sleep(0.5)
                for m in modes:
                    a.click(f"mode-{m}")
                    time.sleep(0.35)
                    for p in a.js(LAYOUT_JS):
                        problems.setdefault(p, []).append(f"{m}@{w}")
            summary = [f"{p} [{', '.join(where[:4])}{'…' if len(where) > 4 else ''}]" for p, where in problems.items()]
            for line in summary:
                print(f"    layout: {line}")
            ok("ui.layout_widths", not problems,
               f"{len(modes)} modes × widths {widths}: " + ("no overlaps, spills or clipping" if not problems else f"{len(problems)} problems: " + " | ".join(summary[:8])))
    finally:
        a.close()


def g_first_frame():
    """Cold start with Windows in dark mode: from the moment the window is visible, every captured
    frame is dark (no white flash before the UI paints). Windows' setting is restored afterwards."""
    import ctypes
    from ctypes import wintypes
    u = ctypes.windll.user32
    u.SetProcessDPIAware()
    psx = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"
    ps1 = os.path.join(H.ROOT, "tests", "system", "set-theme.ps1")
    with check("ui.theme.first_frame"):
        H.kill_app()
        subprocess.run([psx, "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", ps1, "-Mode", "dark"], capture_output=True, text=True)
        env = dict(os.environ)
        data = os.path.join(H.OUT, "appdata-firstframe")
        shutil.rmtree(data, ignore_errors=True)
        os.makedirs(data, exist_ok=True)
        env["PAPERLIGHT_DATA_DIR"] = data  # theme = system, default window size
        frames, p, launches = [], None, 3
        try:
            for run in range(launches):  # worst of several cold starts: a startup race shows up only sometimes
                H.kill_app()
                time.sleep(1.0)
                p = subprocess.Popen([H.exe_path()], env=env)
                found = []

                @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
                def cb(h, _):
                    pid = wintypes.DWORD()
                    u.GetWindowThreadProcessId(h, ctypes.byref(pid))
                    r = wintypes.RECT()
                    if pid.value == p.pid and u.IsWindowVisible(h) and u.GetWindowRect(h, ctypes.byref(r)) and r.right - r.left > 300:
                        found.append((h, (r.left, r.top, r.right, r.bottom)))
                    return True

                end = time.time() + 5
                while time.time() < end and not found:
                    u.EnumWindows(cb, 0)
                    if not found:
                        time.sleep(0.005)
                t_vis = time.time()
                # The window's own pixels (PrintWindow), not a screen grab: until its first paint the
                # transparent (Mica) window shows whatever is behind it, which says nothing about Paperlight.
                last = None
                while found and time.time() - t_vis < 2.0:
                    last = H.window_image(found[0][0])
                    img = last.convert("L").resize((96, 60))
                    px = list(img.getdata())
                    frames.append((round((time.time() - t_vis) * 1000), sum(px) / len(px), sum(1 for v in px if v > 200) / len(px)))
                shot = os.path.join(H.OUT, "screens", "first-frame-dark.png")
                os.makedirs(os.path.dirname(shot), exist_ok=True)
                if last is not None:
                    last.save(shot)
                p.kill()
                p = None
        finally:
            if p:
                p.kill()
            H.kill_app()
            subprocess.run([psx, "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", ps1, "-Mode", "restore"], capture_output=True, text=True)
        worst = max(frames, key=lambda f: f[2]) if frames else None
        ok("ui.theme.first_frame", bool(frames) and worst[2] < 0.10 and worst[1] < 110,
           f"{launches} cold starts, {len(frames)} frames captured in the first 2 s after each window appeared; brightest frame at {worst[0] if worst else '-'} ms: "
           f"mean {worst[1]:.0f}/255, {worst[2]*100:.1f}% near-white pixels (a white flash would be ~100%)" if worst else "window never appeared")


def snap_hit_test(hover_check=None):
    """Ask the real window what is under the maximize button: HTMAXBUTTON (9) makes Windows 11
    show the Snap Layouts flyout on hover."""
    import ctypes
    from ctypes import wintypes
    u = ctypes.windll.user32
    u.SetProcessDPIAware()
    pids = [int(l.split('","')[1]) for l in subprocess.run(["tasklist", "/FI", "IMAGENAME eq paperlight.exe", "/FO", "CSV", "/NH"], capture_output=True, text=True).stdout.splitlines() if "paperlight" in l.lower()]
    found = []
    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def cb(h, _):
        pid = wintypes.DWORD()
        u.GetWindowThreadProcessId(h, ctypes.byref(pid))
        if pid.value in pids and u.IsWindowVisible(h) and u.GetParent(h) == 0:
            found.append(h)
        return True
    u.EnumWindows(cb, 0)
    if not found:
        return False, "main window not found"
    h = found[0]
    # measure from the client area (the window rect includes invisible resize borders)
    c = wintypes.RECT()
    u.GetClientRect(h, ctypes.byref(c))
    org = wintypes.POINT(0, 0)
    u.ClientToScreen(h, ctypes.byref(org))
    dpi = u.GetDpiForWindow(h) or 96
    right = org.x + c.right
    x = right - int(46 * 1.5 * dpi / 96)
    y = org.y + int(16 * dpi / 96)
    lp = (y << 16) | (x & 0xFFFF)
    res = u.SendMessageW(h, 0x84, 0, lp)
    close_x = right - int(23 * dpi / 96)
    res2 = u.SendMessageW(h, 0x84, 0, (y << 16) | (close_x & 0xFFFF))
    # The system asks the topmost child under the cursor first: that must be our overlay, and it
    # must answer HTMAXBUTTON itself (the WebView below is another process and would claim the spot).
    u.GetWindow.restype = wintypes.HWND
    u.GetWindow.argtypes = [wintypes.HWND, wintypes.UINT]
    top = u.GetWindow(wintypes.HWND(h), 5)  # GW_CHILD: topmost child
    buf = ctypes.create_unicode_buffer(128)
    u.GetClassNameW(top, buf, 128)
    ov_res = u.SendMessageW(top, 0x84, 0, lp) if top else 0
    # Then the real thing: the real cursor over the button must reach Paperlight as its maximize
    # button (the same signal Windows uses for the Snap Layouts flyout). The cursor is put back.
    real = None
    if hover_check:
        saved = wintypes.POINT()
        u.GetCursorPos(ctypes.byref(saved))
        try:
            for k in (0, 1, 2, 1):
                u.SetCursorPos(x + k, y)
                time.sleep(0.05)
            real = hover_check()
        finally:
            u.SetCursorPos(saved.x, saved.y)
    ok_ = res == 9 and res2 == 1 and buf.value == "PaperlightSnapOverlay" and ov_res == 9 and real is not False
    return ok_, (f"topmost window over the maximize button: {buf.value}, answers WM_NCHITTEST = {ov_res} (HTMAXBUTTON=9); "
                 f"close button = {res2} (1 = page); real cursor over the button reached Paperlight as its maximize button: {real}")


CONTRAST_JS = r"""
function lum(c){const m=c.match(/\d+(\.\d+)?/g);if(!m)return 1;const [r,g,b]=m.slice(0,3).map(Number).map(v=>{v/=255;return v<=0.03928?v/12.92:Math.pow((v+0.055)/1.055,2.4)});return 0.2126*r+0.7152*g+0.0722*b;}
function bg(el){while(el){const c=getComputedStyle(el).backgroundColor;const a=(c.match(/[\d.]+/g)||[]).map(Number);if(a.length>=3&&(a.length<4||a[3]>0.5))return c;el=el.parentElement;}return document.documentElement.dataset.theme==='dark'?'rgb(32,32,34)':'rgb(243,243,243)';}
const out=[];
document.querySelectorAll('.mode, .btn, .menu-item, .muted, .name, .tab, h1, h2, label, span, .count').forEach(el=>{
  if(!el.offsetParent||!el.textContent.trim()||el.closest('.page-paper')||el.closest('.text-layer'))return;
  const st=getComputedStyle(el); if(st.visibility==='hidden'||+st.opacity<0.5)return;
  if(el.disabled||el.closest('button:disabled'))return;
  const f=lum(st.color),b=lum(bg(el));const r=(Math.max(f,b)+0.05)/(Math.min(f,b)+0.05);out.push([el.textContent.trim().slice(0,20),r]);
});
return out;
"""


def screens(a):
    dd = os.path.join(H.OUT, "screens")
    os.makedirs(dd, exist_ok=True)
    shots = []
    steps = [
        ("home", "pl.tabs.active = -1"),
        ("view", "pl.tabs.active = 0; pl.A.setMode('view')"),
        ("sidebar-thumbs", "pl.ui.sidebarOpen = true; pl.ui.sidebarTab = 'thumbs'"),
        ("sidebar-outline", "pl.ui.sidebarTab = 'outline'"),
        ("sidebar-search", "pl.ui.sidebarTab = 'search'"),
        ("sidebar-comments", "pl.ui.sidebarTab = 'comments'"),
        ("comment", "pl.ui.sidebarOpen = false; pl.A.setMode('comment')"),
        ("fill", "pl.A.setMode('fill')"),
        ("edit", "pl.A.setMode('edit')"),
        ("organize", "pl.A.setMode('organize')"),
        ("convert", "pl.A.setMode('convert')"),
        ("protect", "pl.A.setMode('protect')"),
        ("dlg-print", "pl.A.setMode('view'); pl.C.runCommand('file.print')"),
        ("dlg-export", "pl.C.runCommand('convert.word')"),
        ("dlg-protect", "pl.C.runCommand('protect.password')"),
        ("dlg-compress", "pl.C.runCommand('convert.compress')"),
        ("dlg-ocr", "pl.C.runCommand('convert.ocr')"),
        ("dlg-settings", "pl.C.runCommand('app.settings')"),
        ("dlg-stamp", "pl.C.runCommand('content.watermark')"),
        ("dlg-signature", "pl.C.runCommand('form.signature')"),
        ("palette", "pl.ui.palette = true"),
    ]
    for theme in ["light", "dark"]:
        a.run_async(f"pl.app.settings.theme = '{theme}'; pl.T.applyTheme();")
        for name, js in steps:
            a.run_async(js)
            time.sleep(0.7)
            shots.append(a.screenshot(os.path.join("screens", f"{theme}-{name}.png")))
            # close any dialog / palette before the next step
            a.run_async("for (const d of [...(window.__plDialogs?.stack ?? [])]) {} ; pl.ui.palette = false;")
            for _ in range(3):
                try:
                    a.d.find_element(By.TAG_NAME, "body").send_keys(Keys.ESCAPE)
                except Exception:
                    pass
            time.sleep(0.2)
    a.run_async("pl.app.settings.theme = 'system'; pl.T.applyTheme(); pl.A.setMode('view')")
    return shots


def g_security():
    a = H.App([F("with-js.pdf")])
    try:
        doc = a.doc_id()
        with check("security.js_off", "security.js_opt_in"):
            fv = lambda name: [x for x in a.invoke("fields_page", {"id": doc, "page": 0}) if x["name"] == name][0]["value"]
            v, c = fv("full_name"), fv("calc_total")
            banner = bool(a.el("banner-scripts"))
            ok("security.js_off", v != "SCRIPT_RAN" and c != "CALC_RAN" and banner,
               f"after open: full_name='{v}', calc_total='{c}' (scripts would write SCRIPT_RAN / CALC_RAN); warning bar shown")
            a.invoke("enable_scripts", {"id": doc})
            v2, c2 = fv("full_name"), fv("calc_total")
            ok("security.js_opt_in", c2 == "CALC_RAN", f"after 'Enable form calculations': calc_total='{c2}', full_name='{v2}'")
        with check("security.launch_blocked"):
            a.open(F("launch.pdf"))
            links = a.invoke("links", {"id": a.doc_id(), "page": 0})
            calc_before = "CalculatorApp.exe" in subprocess.run(["tasklist"], capture_output=True, text=True).stdout
            for l in a.d.find_elements(By.CSS_SELECTOR, '[data-page="0"] [data-testid=link]'):
                l.click()
            time.sleep(1.5)
            calc_after = "CalculatorApp.exe" in subprocess.run(["tasklist"], capture_output=True, text=True).stdout or "calc.exe" in subprocess.run(["tasklist"], capture_output=True, text=True).stdout.lower()
            ok("security.launch_blocked", all(l["uri"] is None or l["uri"].startswith("http") for l in links) and calc_after == calc_before, f"links offered: {links}; no program started")
        with check("security.motw_detect", "security.motw_propagate"):
            p = fresh("downloaded.pdf")
            a.open(p)
            d = a.doc_id()
            info = a.invoke("doc_info", {"id": d})
            ok("security.motw_detect", info["from_internet"] and info["origin"] == "files.example.org" and bool(a.el("banner-internet")), f"from_internet={info['from_internet']}, origin={info['origin']}")
            s1 = out("dl-saveas.pdf")
            a.invoke("save", {"id": d, "request": {"dest": s1}})
            s2 = out("dl-extract.pdf")
            a.invoke("pages_extract", {"id": d, "pages": [0], "dest": s2})
            dd = os.path.join(H.OUT, "dlimg")
            os.makedirs(dd, exist_ok=True)
            imgs = a.invoke("export_images", {"id": d, "pages": [0], "dir": dd, "stem": "dl", "format": "png", "dpi": 72})
            zones = {os.path.basename(x): ("ZoneId=3" in O.zone(x)) for x in [s1, s2, imgs[0]]}
            ok("security.motw_propagate", all(zones.values()), f"Mark-of-the-Web on derived files: {zones}")
        with check("security.attachment_scan", "security.attachment_warn"):
            a.open(F("attachments.pdf"))
            d = a.doc_id()
            dest = out("readme-saved.txt")
            a.invoke("save_attachment", {"id": d, "name": "readme.txt", "dest": dest})
            z = O.zone(dest)
            ok("security.attachment_scan", os.path.exists(dest) and "ZoneId=3" in z, f"saved via attachment services; zone: {z.strip()[:40]!r}")
            dangerous = a.invoke("is_dangerous_name", {"name": "tool.exe"})
            a.js("window.__pl.ui.sidebarOpen = true; window.__pl.ui.sidebarTab = 'attachments'")
            btns = a.wait(lambda: a.els("attachment-save"), 6, "attachments")
            a.js("arguments[0].click()", btns[1])
            a.el("dialog-confirm")
            txt = a.text_of("dialog-confirm", "can run code")
            a.click("confirm-cancel")
            ok("security.attachment_warn", dangerous and "can run code" in txt, f"tool.exe flagged; warning shown before saving: {txt[:90]!r}")
        with check("security.mitigations"):
            s = a.invoke("security_status")
            ok("security.mitigations", s["safe_dll_search"] and s["image_load_flags"] & 7 == 7 and s["font_disable_flags"] & 1, f"{s}")
        with check("security.navigation_locked"):
            a.js("try { window.location.href = 'https://example.com/'; } catch (e) {}")
            time.sleep(2)
            loc = a.js("return location.host")
            alive = a.invoke("since_start") > 0
            ok("security.navigation_locked", "example.com" not in loc and alive, f"still at {loc}")
        with check("security.malformed"):
            res = {}
            for f in ["bad-truncated.pdf", "bad-garbage.pdf", "bad-empty.pdf", "bad-xref.pdf", "bad-huge-page.pdf"]:
                r = a.invoke("open_files", {"paths": [F(f)], "password": None})[0]
                res[f] = r["status"]
                if r["status"] == "ok":
                    did = r["info"]["id"]
                    a.invoke("page_text", {"id": did, "page": 0})
                    a.js("return fetch(`http://plt.localhost/p/${arguments[0]}/0/1/400.png`).then(r => r.status)", did)
                    a.invoke("close_doc", {"id": did})
            alive = a.invoke("since_start") > 0
            ok("security.malformed", alive, f"app alive after hostile files: {res}")
    finally:
        a.close()


def static_checks():
    with check("security.no_html_injection"):
        hits = []
        for f in glob.glob(os.path.join(H.ROOT, "src", "**", "*.svelte"), recursive=True):
            for i, line in enumerate(open(f, encoding="utf-8"), 1):
                if "{@html" in line:
                    hits.append(f"{os.path.relpath(f, H.ROOT)}:{i}")
        ok("security.no_html_injection", hits == [os.path.join("src", "app", "Icon.svelte") + ":" + hits[0].split(":")[-1]] if hits else True,
           f"{{@html}} only in {hits} (bundled icons, never document content)")


GROUPS = {
    "view": g_view, "comment": g_comment, "fill": g_fill, "edit": g_edit, "organize": g_organize,
    "convert": g_convert, "pptopen": g_office_ppt_open, "protect": g_protect, "print": g_print, "ui": g_ui, "layout": g_layout, "firstframe": g_first_frame, "security": g_security,
}


def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    names = sys.argv[1:] or list(GROUPS)
    static_checks()
    drv = H.Driver()
    drv.start()
    try:
        for n in names:
            if n == "static":
                continue
            print(f"== {n}", flush=True)
            H.GROUP = n
            t0 = time.time()
            try:
                GROUPS[n]()
            except Exception as e:  # noqa: BLE001
                record(f"group.{n}", False, f"group crashed: {e}")
            print(f"   ({time.time() - t0:.0f}s)", flush=True)
    finally:
        drv.stop()
        H.save_results(RESULTS_PATH)
    # script errors anywhere in the run fail; error messages shown to the user are listed for review
    errs = H.WATCHED["errors"]
    record("ui.no_script_errors", not errs, "no uncaught script errors or unhandled rejections in any group" if not errs
           else f"{len(errs)}: " + " | ".join(f"[{g}] {m}" for g, m in errs[:10]))
    print("\nerror messages shown during the run (expected ones come from deliberately broken inputs):")
    for g, m in H.WATCHED["toasts"]:
        print(f"  [{g}] {m}")
    H.save_results(RESULTS_PATH)
    bad = [k for k, v in H.RESULTS.items() if not v["ok"]]
    print(f"\n{len(H.RESULTS) - len(bad)} passed, {len(bad)} failed")
    for k in bad:
        print("  FAIL", k, "-", H.RESULTS[k]["evidence"][:200])


if __name__ == "__main__":
    main()
