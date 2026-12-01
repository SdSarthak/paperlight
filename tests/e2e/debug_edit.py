"""Debug helper: drive one scenario and print engine responses."""
import os
import sys
import time

sys.path.insert(0, os.path.dirname(__file__))
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "oracle"))
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
import harness as H  # noqa: E402
import oracle as O  # noqa: E402

d = H.Driver()
d.start()
try:
    a = H.App([H.fresh("text.pdf")])
    doc = a.doc_id()
    pt = a.invoke("page_text", {"id": doc, "page": 0})
    blocks = {}
    for l in pt["lines"]:
        blocks.setdefault(l["block"], []).append(l)
    big = max(blocks.values(), key=len)
    quads = [[l["b"][0], l["b"][1], l["b"][2], l["b"][1], l["b"][0], l["b"][3], l["b"][2], l["b"][3]] for l in big]
    rect = [min(l["b"][0] for l in big), min(l["b"][1] for l in big), max(l["b"][2] for l in big), max(l["b"][3] for l in big)]
    l0 = big[0]
    print("block lines", len(big), "quads", len(quads), "rect", rect, "font", l0["font"], l0["size"], l0["color"])
    try:
        r = a.invoke("edit_text", {"id": doc, "page": 0, "edit": {"quads": quads, "rect": rect, "text": "Rewritten EDITMARKER", "style": {"font": l0["font"], "size": l0["size"], "color": l0["color"], "bold": l0["bold"], "italic": l0["italic"], "serif": l0["serif"], "mono": l0["mono"], "align": 0}}})
        print("edit_text ->", r["value"], r["change"]["pages"])
    except Exception as e:
        print("edit_text ERROR", e)
    print("text now:", a.invoke("plain_text", {"id": doc, "from": 0, "to": 1})[:300])
    # insert_file check
    n = a.tab("t.count")
    r = a.invoke("pages_insert_file", {"id": doc, "at": n, "path": os.path.join(H.FIX, "table.pdf"), "password": None})
    print("insert ->", r["value"], "count now", a.invoke("doc_info", {"id": doc})["sizes"].__len__())
    dest = H.out("dbg-insert.pdf")
    a.invoke("save", {"id": doc, "request": {"dest": dest}})
    for i in range(O.page_count(dest)):
        print(i, O.text(dest, i)[:60].replace("\n", " | "))
    # sanitize
    a.open(H.FIX + "/attachments.pdf")
    d2 = a.doc_id()
    print("attachments before", a.invoke("attachments", {"id": d2}))
    dest = H.out("dbg-sanitize.pdf")
    a.invoke("save", {"id": d2, "request": {"dest": dest, "sanitize": True}})
    print("attachments in app after", a.invoke("attachments", {"id": a.doc_id()}))
    print("oracle", O.embedded_files(dest))
    a.close()
finally:
    d.stop()
