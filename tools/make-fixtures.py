"""Generate the test corpus for Paperlight's feature checks.

usage: python -I tools/make-fixtures.py [out_dir]
Writes into tests/fixtures/generated (git-ignored). Deterministic content so checks can assert on it.
"""
import io
import os
import sys

import pymupdf
from PIL import Image, ImageDraw, ImageFont

ARGS = [a for a in sys.argv[1:] if not a.startswith("--")]
OUT = os.path.abspath(ARGS[0] if ARGS else os.path.join(os.path.dirname(__file__), "..", "tests", "fixtures", "generated"))
os.makedirs(OUT, exist_ok=True)


def p(name):
    return os.path.join(OUT, name)


LOREM = (
    "Paperlight renders every page with MuPDF. The quick brown fox jumps over the lazy dog. "
    "Invoice number INV-2026-0042 was issued to Acme Corporation for consulting services. "
    "Confidential: the project codename is BLUEHERON and the budget is 125000 euros. "
)


def text_pdf():
    doc = pymupdf.open()
    for i in range(5):
        page = doc.new_page(width=595, height=842)
        page.insert_text((72, 80), f"Chapter {i + 1}", fontsize=22, fontname="helv")
        page.insert_textbox(pymupdf.Rect(72, 110, 523, 600), (LOREM * 3) + f" PAGEMARK{i + 1:03d}", fontsize=11, fontname="tiro")
        page.insert_text((72, 640), f"Fingerprint page {i + 1}", fontsize=10, fontname="cour")
        page.draw_rect(pymupdf.Rect(72, 660, 300, 720), color=(0.2, 0.4, 0.8), fill=(0.85, 0.9, 1))
    # internal link on page 1 -> page 3, external link on page 2
    r = pymupdf.Rect(72, 730, 250, 750)
    doc[0].insert_text((72, 745), "Go to chapter 3", fontsize=11)
    doc[0].insert_link({"kind": pymupdf.LINK_GOTO, "from": r, "page": 2, "to": pymupdf.Point(72, 80)})
    doc[1].insert_text((72, 745), "Visit example.com", fontsize=11)
    doc[1].insert_link({"kind": pymupdf.LINK_URI, "from": pymupdf.Rect(72, 730, 250, 750), "uri": "https://example.com/"})
    doc.set_toc([[1, "Chapter 1", 1], [1, "Chapter 2", 2], [2, "Section 2.1", 2], [1, "Chapter 3", 3], [1, "Chapter 4", 4], [1, "Chapter 5", 5]])
    doc.set_metadata({"title": "Paperlight test document", "author": "Paperlight Tests", "subject": "Fixtures", "keywords": "pdf,test"})
    doc.save(p("text.pdf"))


def big_pdf(n=1000):
    doc = pymupdf.open()
    for i in range(n):
        page = doc.new_page(width=595, height=842)
        page.insert_text((72, 90), f"Page {i + 1} of {n}", fontsize=18)
        page.insert_textbox(pymupdf.Rect(72, 120, 523, 780), LOREM * 6, fontsize=10)
    doc.save(p("big-1000.pdf"), garbage=1, deflate=True)


def form_pdf():
    doc = pymupdf.open()
    page = doc.new_page(width=595, height=842)
    page.insert_text((72, 70), "Application form", fontsize=18)
    y = 110

    def label(t):
        nonlocal y
        page.insert_text((72, y + 14), t, fontsize=11)

    w = pymupdf.Widget()
    w.field_type = pymupdf.PDF_WIDGET_TYPE_TEXT
    w.field_name = "full_name"
    w.rect = pymupdf.Rect(200, y, 480, y + 22)
    w.text_fontsize = 11
    label("Full name")
    page.add_widget(w)
    y += 40
    w = pymupdf.Widget()
    w.field_type = pymupdf.PDF_WIDGET_TYPE_TEXT
    w.field_name = "notes"
    w.field_flags = pymupdf.PDF_TX_FIELD_IS_MULTILINE
    w.rect = pymupdf.Rect(200, y, 480, y + 60)
    w.text_fontsize = 10
    label("Notes")
    page.add_widget(w)
    y += 80
    w = pymupdf.Widget()
    w.field_type = pymupdf.PDF_WIDGET_TYPE_CHECKBOX
    w.field_name = "agree"
    w.rect = pymupdf.Rect(200, y, 216, y + 16)
    label("I agree")
    page.add_widget(w)
    y += 36
    for k, opt in enumerate(["red", "green", "blue"]):
        w = pymupdf.Widget()
        w.field_type = pymupdf.PDF_WIDGET_TYPE_RADIOBUTTON
        w.field_name = "colour"
        w.button_caption = opt
        w.rect = pymupdf.Rect(200 + k * 60, y, 216 + k * 60, y + 16)
        w.field_value = False
        page.add_widget(w)
        page.insert_text((220 + k * 60, y + 13), opt, fontsize=10)
    label("Colour")
    y += 36
    w = pymupdf.Widget()
    w.field_type = pymupdf.PDF_WIDGET_TYPE_COMBOBOX
    w.field_name = "country"
    w.choice_values = ["India", "Netherlands", "Germany", "Japan"]
    w.field_value = "India"
    w.rect = pymupdf.Rect(200, y, 400, y + 22)
    label("Country")
    page.add_widget(w)
    y += 40
    w = pymupdf.Widget()
    w.field_type = pymupdf.PDF_WIDGET_TYPE_LISTBOX
    w.field_name = "skills"
    w.choice_values = ["Rust", "Svelte", "PDF", "Windows"]
    w.field_flags = pymupdf.PDF_CH_FIELD_IS_MULTI_SELECT
    w.rect = pymupdf.Rect(200, y, 400, y + 70)
    label("Skills")
    page.add_widget(w)
    y += 90
    w = pymupdf.Widget()
    w.field_type = pymupdf.PDF_WIDGET_TYPE_SIGNATURE
    w.field_name = "signature"
    w.rect = pymupdf.Rect(200, y, 420, y + 50)
    label("Signature")
    page.add_widget(w)
    doc.save(p("form.pdf"))


def encrypted_pdf():
    doc = pymupdf.open(p("text.pdf"))
    doc.save(p("encrypted.pdf"), encryption=pymupdf.PDF_ENCRYPT_AES_256, user_pw="secret", owner_pw="owner-secret",
             permissions=pymupdf.PDF_PERM_PRINT | pymupdf.PDF_PERM_ACCESSIBILITY)


SCAN_TEXT = ["Scanned letter for recognition", "The meeting is on Tuesday at ten", "Please bring the signed contract", "Reference number 4471 and invoice 9932"]


def scanned_pdf():
    img = Image.new("RGB", (1654, 2339), "white")  # A4 @ 200 dpi
    d = ImageDraw.Draw(img)
    try:
        f = ImageFont.truetype("arial.ttf", 54)
    except OSError:
        f = ImageFont.load_default()
    for i, line in enumerate(SCAN_TEXT):
        d.text((160, 220 + i * 120), line, fill=(10, 10, 10), font=f)
    buf = io.BytesIO()
    img.save(buf, "PNG")
    doc = pymupdf.open()
    page = doc.new_page(width=595, height=842)
    page.insert_image(page.rect, stream=buf.getvalue())
    doc.save(p("scanned.pdf"))


def images_pdf():
    # a big photo-like image so compression has something to do
    w, h = 2400, 1800
    img = Image.new("RGB", (w, h))
    px = img.load()
    for y in range(h):
        for x in range(0, w, 1):
            px[x, y] = ((x * 7 + y * 3) % 256, (x * 2 + y * 5) % 256, (x + y) % 256)
    buf = io.BytesIO()
    img.save(buf, "PNG")
    doc = pymupdf.open()
    for i in range(2):
        page = doc.new_page(width=595, height=842)
        page.insert_text((72, 60), f"Image page {i + 1}", fontsize=16)
        page.insert_image(pymupdf.Rect(72, 80, 523, 420), stream=buf.getvalue())
        page.insert_textbox(pymupdf.Rect(72, 440, 523, 780), LOREM, fontsize=11)
    doc.save(p("images.pdf"))
    img.resize((800, 600)).save(p("photo.png"))
    img.resize((800, 600)).save(p("photo.jpg"), quality=88)
    img.resize((640, 480)).save(p("photo.webp"))
    frames = [img.resize((600, 450)), Image.new("RGB", (600, 450), (200, 30, 30))]
    frames[0].save(p("multi.tif"), save_all=True, append_images=frames[1:])


def js_pdf():
    doc = pymupdf.open(p("form.pdf"))
    # document-level script that would set a field if scripts ran
    cat = doc.pdf_catalog()
    js = 'this.getField("full_name").value = "SCRIPT_RAN";'
    action = doc.get_new_xref()
    doc.update_object(action, f"<< /S /JavaScript /JS ({js}) >>")
    # document-level script (Names/JavaScript): runs as soon as a viewer enables scripts
    doc.xref_set_key(cat, "Names", f"<< /JavaScript << /Names [(init) {action} 0 R] >> >>")
    doc.xref_set_key(cat, "OpenAction", f"{action} 0 R")
    # a form calculation: field "calc_total" is computed by script (listed in AcroForm /CO)
    w = pymupdf.Widget()
    w.field_name = "calc_total"
    w.field_type = pymupdf.PDF_WIDGET_TYPE_TEXT
    w.rect = pymupdf.Rect(200, 500, 400, 522)
    w.field_value = ""
    w.script_calc = 'event.value = "CALC_RAN";'
    doc[0].add_widget(w)
    af = doc.xref_get_key(cat, "AcroForm")
    af_xref = int(af[1].split()[0]) if af[0] == "xref" else None
    calc_xref = [x.xref for x in doc[0].widgets() if x.field_name == "calc_total"][0]
    key_owner = af_xref if af_xref else cat
    key = "CO" if af_xref else "AcroForm/CO"
    if doc.xref_get_key(key_owner, key)[0] == "null":
        doc.xref_set_key(key_owner, key, f"[{calc_xref} 0 R]")
    doc.save(p("with-js.pdf"))


def launch_pdf():
    doc = pymupdf.open()
    page = doc.new_page(width=595, height=842)
    page.insert_text((72, 100), "Click here to run a program", fontsize=14)
    annot_xref = doc.get_new_xref()
    doc.update_object(annot_xref, "<< /Type /Annot /Subtype /Link /Rect [72 730 300 760] /Border [0 0 0] /A << /S /Launch /F (C:\\\\Windows\\\\System32\\\\calc.exe) >> >>")
    doc.xref_set_key(page.xref, "Annots", f"[{annot_xref} 0 R]")
    doc.save(p("launch.pdf"))


def attach_pdf():
    doc = pymupdf.open(p("text.pdf"))
    doc.embfile_add("readme.txt", b"Hello from an attachment.\r\n", filename="readme.txt")
    doc.embfile_add("tool.exe", b"MZ this is not a real program, just a name test", filename="tool.exe")
    doc.save(p("attachments.pdf"))


def cjk_pdf():
    doc = pymupdf.open()
    page = doc.new_page(width=595, height=842)
    page.insert_text((72, 100), "Hello 你好 世界", fontsize=20, fontname="china-s")
    page.insert_text((72, 140), "日本語のテキスト", fontsize=20, fontname="japan")
    doc.save(p("cjk.pdf"))


def malformed():
    src = open(p("text.pdf"), "rb").read()
    open(p("bad-truncated.pdf"), "wb").write(src[: len(src) // 2])
    open(p("bad-garbage.pdf"), "wb").write(os.urandom(4096))
    open(p("bad-empty.pdf"), "wb").write(b"")
    broken = src.replace(b"startxref", b"startxrfe")
    open(p("bad-xref.pdf"), "wb").write(broken)
    # decompression-bomb-ish: a huge page with a tiny image stretched over it
    doc = pymupdf.open()
    page = doc.new_page(width=14400, height=14400)  # 200 x 200 inches (PDF max)
    page.insert_text((72, 200), "Huge page", fontsize=200)
    doc.save(p("bad-huge-page.pdf"))


def office_files():
    import docx
    import openpyxl
    from pptx import Presentation
    from pptx.util import Inches, Pt

    d = docx.Document()
    d.add_heading("Quarterly report", 0)
    d.add_paragraph("This Word document contains the phrase WORDMARKER for checks.")
    t = d.add_table(rows=3, cols=3)
    for r in range(3):
        for c in range(3):
            t.cell(r, c).text = f"R{r}C{c}"
    d.save(p("report.docx"))

    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "Sales"
    ws.append(["Region", "Q1", "Q2"])
    ws.append(["North", 120, 150])
    ws.append(["South", 90, 110])
    ws["A5"] = "EXCELMARKER"
    wb.save(p("sales.xlsx"))

    pr = Presentation()
    s = pr.slides.add_slide(pr.slide_layouts[1])
    s.shapes.title.text = "Slide one PPTMARKER"
    s.placeholders[1].text = "Bullet point text"
    s2 = pr.slides.add_slide(pr.slide_layouts[5])
    s2.shapes.title.text = "Slide two"
    pr.save(p("deck.pptx"))

    with open(p("notes.txt"), "w", encoding="utf-8") as f:
        f.write("Plain text file TXTMARKER\nSecond line with unicode: café ✓\n")
    with open(p("notes.md"), "w", encoding="utf-8") as f:
        f.write("# Markdown title MDMARKER\n\n- item one\n- item two\n\n**bold** text\n")
    with open(p("page.html"), "w", encoding="utf-8") as f:
        f.write("<!doctype html><html><body><h1>HTMLMARKER</h1><p>Local page.</p><script>document.body.append('SCRIPTRAN')</script></body></html>")


def table_pdf():
    doc = pymupdf.open()
    page = doc.new_page(width=595, height=842)
    page.insert_text((72, 70), "Price list TABLEMARKER", fontsize=16)
    rows = [["Item", "Qty", "Price"], ["Apples", "10", "2.50"], ["Pears", "4", "3.10"], ["Plums", "7", "1.75"]]
    y = 100
    for r in rows:
        x = 72
        for c in r:
            page.draw_rect(pymupdf.Rect(x, y, x + 140, y + 24), color=(0, 0, 0), width=0.7)
            page.insert_text((x + 6, y + 16), c, fontsize=11)
            x += 140
        y += 24
    doc.save(p("table.pdf"))


def cbz_file():
    import zipfile

    with zipfile.ZipFile(p("comic.cbz"), "w") as z:
        for i, col in enumerate([(220, 60, 60), (60, 160, 220), (90, 190, 90)]):
            img = Image.new("RGB", (600, 900), col)
            ImageDraw.Draw(img).text((40, 40), f"Panel {i + 1}", fill="white")
            b = io.BytesIO()
            img.save(b, "PNG")
            z.writestr(f"{i + 1:03d}.png", b.getvalue())


def downloaded_copy():
    import shutil

    dst = p("downloaded.pdf")
    shutil.copyfile(p("text.pdf"), dst)
    with open(dst + ":Zone.Identifier", "w") as f:
        f.write("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://files.example.org/text.pdf\r\n")


def huge_images_pdf(target_mb=200):
    """~200 MB PDF of incompressible photos (worst case for opening speed)."""
    doc = pymupdf.open()
    w, h = 2200, 1300
    pages = max(1, int(target_mb * 1024 * 1024 / (w * h * 3)))
    for i in range(pages):
        img = Image.frombytes("RGB", (w, h), os.urandom(w * h * 3))
        buf = io.BytesIO()
        img.save(buf, "PNG", compress_level=0)
        page = doc.new_page(width=842, height=595)
        page.insert_image(page.rect, stream=buf.getvalue())
        page.insert_text((30, 40), f"Photo page {i + 1}", fontsize=20, color=(1, 1, 1))
    doc.save(p("huge-images.pdf"), deflate=False)


def main():
    text_pdf()
    form_pdf()
    encrypted_pdf()
    scanned_pdf()
    images_pdf()
    js_pdf()
    launch_pdf()
    attach_pdf()
    cjk_pdf()
    table_pdf()
    office_files()
    malformed()
    cbz_file()
    downloaded_copy()
    if "--no-big" not in sys.argv:
        big_pdf()
    if "--huge" in sys.argv:
        huge_images_pdf()
    print("fixtures in", OUT)
    for n in sorted(os.listdir(OUT)):
        print(f"  {n:28} {os.path.getsize(p(n)):>10}")


if __name__ == "__main__":
    main()
