"""Independent checks on files Paperlight wrote. Uses PyMuPDF (a separate build of MuPDF with its
own Python bindings), pypdf (pure Python, different parser), python-docx, openpyxl, python-pptx
and Pillow, so a bug in Paperlight's engine cannot confirm itself."""
import io
import os
import zlib

import pymupdf
import pypdf
from PIL import Image, ImageChops, ImageStat


def open_pdf(path, password=None):
    d = pymupdf.open(path)
    if d.needs_pass:
        if not password or not d.authenticate(password):
            raise ValueError("needs password")
    return d


def page_count(path, password=None):
    return open_pdf(path, password).page_count


def pypdf_page_count(path):
    r = pypdf.PdfReader(path)
    return len(r.pages)


def text(path, page=None, password=None):
    d = open_pdf(path, password)
    if page is None:
        return "\n".join(p.get_text() for p in d)
    return d[page].get_text()


def annots(path, page=None):
    d = open_pdf(path)
    out = []
    pages = range(d.page_count) if page is None else [page]
    for i in pages:
        for a in d[i].annots() or []:
            out.append({
                "page": i,
                "type": a.type[1],
                "rect": tuple(round(v, 1) for v in a.rect),
                "stroke": a.colors.get("stroke"),
                "fill": a.colors.get("fill"),
                "opacity": a.opacity,
                "contents": a.info.get("content", ""),
                "vertices": a.vertices,
            })
    return out


def pypdf_annot_subtypes(path):
    r = pypdf.PdfReader(path)
    out = []
    for i, p in enumerate(r.pages):
        for a in p.get("/Annots") or []:
            o = a.get_object()
            out.append((i, str(o.get("/Subtype"))))
    return out


def fields(path):
    d = open_pdf(path)
    out = {}
    for p in d:
        for w in p.widgets() or []:
            out.setdefault(w.field_name, []).append(w.field_value)
    return {k: (v[0] if len(v) == 1 else v) for k, v in out.items()}


def pypdf_fields(path):
    r = pypdf.PdfReader(path)
    f = r.get_fields() or {}
    return {k: v.get("/V") for k, v in f.items()}


def widget_count(path):
    d = open_pdf(path)
    return sum(len(list(p.widgets() or [])) for p in d)


def rotations(path):
    return [p.rotation for p in open_pdf(path)]


def cropboxes(path):
    return [tuple(round(v, 1) for v in p.cropbox) for p in open_pdf(path)]


def page_sizes(path):
    return [(round(p.rect.width, 1), round(p.rect.height, 1)) for p in open_pdf(path)]


def raw_content(path):
    """All page content streams, decompressed, concatenated."""
    d = open_pdf(path)
    data = b""
    for p in d:
        for x in p.get_contents():
            data += d.xref_stream(x) or b""
    return data


def links(path, page):
    return open_pdf(path)[page].get_links()


def image_count(path, page=None):
    d = open_pdf(path)
    pages = range(d.page_count) if page is None else [page]
    return sum(len(d[i].get_images(full=True)) for i in pages)


def is_encrypted(path, password=None):
    d = pymupdf.open(path)
    need = bool(d.needs_pass)
    if need and password:
        d.authenticate(password)
    return need, (d.metadata or {}).get("encryption")


def permissions(path, password):
    d = pymupdf.open(path)
    d.authenticate(password)
    return d.permissions


def metadata(path):
    return open_pdf(path).metadata


def embedded_files(path):
    return open_pdf(path).embfile_names()


def has_js(path):
    d = open_pdf(path)
    cat = d.pdf_catalog()
    names = d.xref_get_key(cat, "Names")
    oa = d.xref_get_key(cat, "OpenAction")
    return names, oa


def render(path, page=0, dpi=72):
    d = open_pdf(path)
    pix = d[page].get_pixmap(dpi=dpi)
    return Image.open(io.BytesIO(pix.tobytes("png"))).convert("RGB")


def pixel_diff(a: Image.Image, b: Image.Image):
    """Mean absolute difference 0..255 (images resized to the same size)."""
    if a.size != b.size:
        b = b.resize(a.size)
    diff = ImageChops.difference(a, b)
    return sum(ImageStat.Stat(diff).mean) / 3


def ssim(a: Image.Image, b: Image.Image):
    """Simple global SSIM on greyscale (good enough to compare renders)."""
    if a.size != b.size:
        b = b.resize(a.size)
    import numpy as np

    x = np.asarray(a.convert("L"), dtype=np.float64)
    y = np.asarray(b.convert("L"), dtype=np.float64)
    c1, c2 = (0.01 * 255) ** 2, (0.03 * 255) ** 2
    mx, my = x.mean(), y.mean()
    vx, vy = x.var(), y.var()
    cov = ((x - mx) * (y - my)).mean()
    return ((2 * mx * my + c1) * (2 * cov + c2)) / ((mx**2 + my**2 + c1) * (vx + vy + c2))


def docx_text(path):
    """All text runs in the document body (incl. text boxes and frames), then headers and footers.
    Word's PDF reflow moves a line that sits at the same spot on every page into the header."""
    import re as _re
    import zipfile

    z = zipfile.ZipFile(path)
    parts = ["word/document.xml"] + sorted(n for n in z.namelist() if _re.fullmatch(r"word/(header|footer)\d*\.xml", n))
    out = []
    for name in parts:
        xml = z.read(name).decode("utf-8")
        paras = _re.findall(r"<w:p[ >].*?</w:p>", xml, _re.S)
        out.extend("".join(_re.findall(r"<w:t(?: [^>]*)?>([^<]*)</w:t>", x)) for x in paras)
    return chr(10).join(out)


def xlsx_cells(path):
    import openpyxl

    wb = openpyxl.load_workbook(path, data_only=True)
    vals = []
    for ws in wb.worksheets:
        for row in ws.iter_rows(values_only=True):
            vals.extend(str(v) for v in row if v is not None)
    return vals


def pptx_info(path):
    from pptx import Presentation

    pr = Presentation(path)
    pics = sum(1 for s in pr.slides for sh in s.shapes if sh.shape_type == 13)
    return len(pr.slides), pics


def zone(path):
    try:
        with open(path + ":Zone.Identifier") as f:
            return f.read()
    except OSError:
        return ""


def file_size(path):
    return os.path.getsize(path)


def ends_with_original(original_bytes, path):
    """Incremental update check: the saved file starts with the original bytes."""
    with open(path, "rb") as f:
        return f.read(len(original_bytes)) == original_bytes


_ = zlib
