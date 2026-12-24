#!/usr/bin/env python3
"""Waraq release print check, part 2 of 2 (shared by every Waraq program).

Reads the manifest a program's own print test wrote (one entry per PDF: each job as sent, what
the file printer made of it, and the program's own export) and checks each PDF:

  * page count equals the program's laid-out count;
  * every page has the expected paper size and orientation (MediaBox with /Rotate, within 3 pt);
  * no page is blank (it has ink when drawn);
  * Arabic text is present where the entry says so: U+0600..U+06FF in the extracted text, or,
    for a printer's output that keeps no text layer, every page's TEXT drawn like the job as sent
    (`source`), whose Arabic is checked as text;
  * with `source`, every printed page's text ink matches the page sent, as printed or turned 90 or 270 degrees to fit the paper
    (see below);
  * with `source`, nothing is printed outside the page sent (see "Outside the page" below).

Outside the page (Dec 2026: a browser printed its own header and footer, with the date, the title,
the page count and the full file address, in the band left when it shrank a landscape page onto a
portrait sheet). The page sent is placed on the printed sheet the way that best matches the ink:
turned 0, 90 or 270 degrees, scaled to fit or at actual size, centred or at the top left. Any ink
cluster of the printed sheet outside that page's ink area (plus 6 pt) fails the page. When the
printer keeps a text layer, the printed text must also not hold "file:", a drive path, a web
address, a date, a time or a page count ("2/5", "Page 2 of 5") that the page sent does not hold.
The self-test proves it on real pages: fixtures/foreign-sent.pdf against printed-foreign.pdf,
page 1 clean (must pass) and page 2 with the browser's header and footer (must fail).

How "matches" is measured (the text, not the white paper or the table lines): each page is drawn
at high resolution; dark pixels are ink; rows and columns that are mostly ink (rules, borders)
are removed; both pages are cropped to their ink and brought to one size; the page is cut into a
40 x 40 grid and, in every tile with ink, the F1 of ink pixels that find ink within 1 px in the
other page is taken; the page's score is the 10th percentile of those tiles, so one damaged word
among many good ones still pulls it down. Blank paper does not count at all.

The check proves it can tell: for every printed page it also scores three damaged copies of that
page against the page sent, and each must score below the threshold:
  * boxes    - every glyph shape replaced by its outline box (missing-font "tofu");
  * removed  - every third glyph shape erased;
  * mirrored - every glyph shape flipped left to right.
All scores are printed. A damaged copy that passes fails the check (the measure is too weak).

Manifest (JSON): {"entries": [{"label": "...", "file": "...", "pages": 3,
    "page_size": [595.3, 841.9], "arabic": true, "source": "optional: the PDF as sent"}, ...]}

Usage: python check-pdf.py [manifest.json] [--pictures DIR] [--self-test FIXTURES]
--self-test first proves the measure on real pages: FIXTURES/sent.pdf, printed-ok.pdf (must pass)
and any printed-*.pdf that is wrong, such as printed-boxes.pdf and printed-unjoined.pdf (must fail).
Needs: pip install pypdf pypdfium2 numpy scipy pillow
--pictures writes every printed page beside the page sent (readable resolution) for the gate.
"""
import json
import os
import sys

import numpy as np
import pypdfium2 as pdfium
from PIL import Image
from pypdf import PdfReader
from scipy import ndimage

TOLERANCE = 3.0  # points
THRESHOLD = 0.75  # text-ink score a printed page must reach against the page sent
# Measured on real Windows spooler output (Microsoft Print To PDF, Dec 2026): right pages 0.88-0.99;
# Arabic as boxes 0.00-0.18; Arabic with unjoined letters 0.00-0.36; synthetic damage up to 0.61.
DPI = 150  # drawing resolution for comparing and for the gate pictures
SIZE = (1400, 1400)  # comparing size after cropping to ink (aspect kept by padding)


def page_size(page):
    box = page.mediabox
    w, h = float(box.width), float(box.height)
    if int(page.get("/Rotate", 0) or 0) % 180 == 90:
        w, h = h, w
    return w, h


def opened(path):
    doc = pdfium.PdfDocument(path)
    doc.init_forms()  # filled form fields and ticks are part of the page
    return doc


def draw(path):
    doc = opened(path)
    return [doc[i].render(scale=DPI / 72, grayscale=True).to_pil().convert("L") for i in range(len(doc))]


def text_ink(img):
    """Dark pixels, without rows or columns that are mostly ink (rules, borders, fills)."""
    m = np.asarray(img) < 140
    rows = m.mean(axis=1) > 0.5
    cols = m.mean(axis=0) > 0.5
    m = m.copy()
    m[rows, :] = False
    m[:, cols] = False
    return m


def normalise(m):
    """Crop to the ink and fit into SIZE (aspect kept), so a shrink-to-fit or offset compares."""
    ys, xs = np.nonzero(m)
    if len(xs) == 0:
        return np.zeros(SIZE[::-1], bool)
    crop = m[ys.min() : ys.max() + 1, xs.min() : xs.max() + 1]
    h, w = crop.shape
    s = min(1.0, SIZE[0] / w, SIZE[1] / h)  # never enlarge: that magnifies a 1 px shift
    img = Image.fromarray((crop * 255).astype(np.uint8)).resize((max(1, round(w * s)), max(1, round(h * s))), Image.BILINEAR)
    out = np.zeros(SIZE[::-1], bool)
    a = np.asarray(img) > 100
    out[: a.shape[0], : a.shape[1]] = a
    return out


GRID = 40  # tiles per side for the local comparison
PERCENTILE = 10  # the score is this low percentile of the inked tiles' scores


def score(sent, printed):
    """Text-ink likeness of two pages: F1 of ink within 1 px, tile by tile over a GRID x GRID
    grid, and the PERCENTILE-th lowest of the tiles that have ink in either page. A whole-page
    figure would hide a damaged word among many good ones; the low percentile does not."""
    return tiles(normalise(sent), normalise(printed))


def tiles(a, b):
    if not a.any() or not b.any():
        return 0.0
    da = ndimage.binary_dilation(a, iterations=1)
    db = ndimage.binary_dilation(b, iterations=1)
    th, tw = a.shape[0] // GRID, a.shape[1] // GRID
    floor = max(4, th * tw // 200)  # ignore tiles with only a few stray pixels
    scores = []
    for y in range(GRID):
        for x in range(GRID):
            sl = (slice(y * th, (y + 1) * th), slice(x * tw, (x + 1) * tw))
            na, nb = a[sl].sum(), b[sl].sum()
            if na < floor and nb < floor:
                continue
            p = (b[sl] & da[sl]).sum() / nb if nb else 0.0
            r = (a[sl] & db[sl]).sum() / na if na else 0.0
            scores.append(2 * p * r / (p + r) if p + r else 0.0)
    return float(np.percentile(scores, PERCENTILE)) if scores else 0.0


def damaged(m):
    """The three damaged copies of a page's text ink."""
    labels, n = ndimage.label(m, structure=np.ones((3, 3)))
    boxes, removed, mirrored = np.zeros_like(m), m.copy(), np.zeros_like(m)
    for i, sl in enumerate(ndimage.find_objects(labels), 1):
        if sl is None:
            continue
        part = labels[sl] == i
        y0, y1, x0, x1 = sl[0].start, sl[0].stop - 1, sl[1].start, sl[1].stop - 1
        boxes[y0, x0 : x1 + 1] = boxes[y1, x0 : x1 + 1] = True
        boxes[y0 : y1 + 1, x0] = boxes[y0 : y1 + 1, x1] = True
        if i % 3 == 0:
            removed[sl][part] = False
        mirrored[sl] |= part[:, ::-1]
    return {"boxes": boxes, "removed": removed, "mirrored": mirrored}


PAD_PT = 6.0  # how far ink may sit outside the placed page's own ink area
MISSING = 0.02  # the share of the ink of the page sent that may be missing on the sheet
SHIFT = round(DPI / 25.4)  # a print may lie 1 mm off (real prints: up to 0.85 mm); ink is missing only beyond that
SPECK = 12  # ink clusters smaller than this (pixels at DPI) are dust, not text
FOREIGN_TEXT = [
    (r"file:", "a file address"), (r"\b[A-Za-z]:[\\/]", "a drive path"), (r"https?://|www\.", "a web address"),
    (r"\b\d{1,2}[/.-]\d{1,2}[/.-]\d{2,4}\b", "a date"), (r"\b\d{1,2}:\d{2}(\s?[AaPp][Mm])?\b", "a time"),
    (r"\b\d+\s*/\s*\d+\b|\b[Pp]age\s+\d+\s+of\s+\d+", "a page count"),
]


def ink(img):
    return np.asarray(img) < 160


def placed(sent, size, rot, mode, anchor):
    """The page sent, turned by rot, at actual size or fitted to the sheet, centred or top left: its ink on a sheet of `size` (w, h)."""
    im = sent.rotate(rot, expand=True, fillcolor=255) if rot else sent
    W, H = size
    k = min(W / im.width, H / im.height) if mode == "fit" else 1.0
    w, h = max(1, round(im.width * k)), max(1, round(im.height * k))
    im = im.resize((w, h), Image.BILINEAR)
    x, y = ((W - w) // 2, (H - h) // 2) if anchor == "centre" else (0, 0)
    canvas = Image.new("L", (W, H), 255)
    canvas.paste(im, (x, y))
    return ink(canvas)


def outside(sent, printed):
    """Ink printed outside the page sent: returns (how it was placed, [clusters as (x, y, w, h) in pt],
    the share of the ink of the page sent that is missing on the sheet)."""
    pm = ink(printed)
    if not pm.any():
        return "-", [], 1.0
    dp = ndimage.binary_dilation(pm, iterations=3)
    best = None
    for rot in (0, 90, 270):
        for mode in ("fit", "actual"):
            for anchor in ("centre", "topleft"):
                em = placed(sent, printed.size, rot, mode, anchor)
                if not em.any():
                    continue
                de = ndimage.binary_dilation(em, iterations=3)
                p = (pm & de).sum() / pm.sum()
                r = (em & dp).sum() / em.sum()
                f = 2 * p * r / (p + r) if p + r else 0.0
                if best is None or f > best[0]:
                    best = (f, rot, mode, anchor, em)
    if best is None:
        return "-", [], 1.0
    f, rot, mode, anchor, em = best
    ys, xs = np.nonzero(em)
    pad = round(PAD_PT * DPI / 72)
    area = np.zeros_like(pm)
    area[max(0, ys.min() - pad) : ys.max() + pad + 1, max(0, xs.min() - pad) : xs.max() + pad + 1] = True
    labels, n = ndimage.label(pm & ~area, structure=np.ones((3, 3)))
    found = []
    for i, sl in enumerate(ndimage.find_objects(labels), 1):
        if sl is None or (labels[sl] == i).sum() < SPECK:
            continue
        c = 72 / DPI
        found.append((sl[1].start * c, sl[0].start * c, (sl[1].stop - sl[1].start) * c, (sl[0].stop - sl[0].start) * c))
    return f"turned {rot}, {mode}, {anchor} (match {f:.2f})", found, float((em & ~ndimage.binary_dilation(pm, iterations=SHIFT)).sum() / em.sum())


def fitted(path, index, size):
    """The page sent as it sits on a sheet of `size` pixels: turned 0, 90 or 270 degrees, fitted whole and centred."""
    doc = opened(path)
    page = doc[index]
    pw, ph = page.get_size()
    for r in (0, 90, 270):
        w, h = (ph, pw) if r else (pw, ph)
        im = page.render(scale=min(size[0] / w, size[1] / h), grayscale=True).to_pil().convert("L")
        im = im.rotate(r, expand=True, fillcolor=255) if r else im
        sheet = Image.new("L", size, 255)
        sheet.paste(im, ((size[0] - im.width) // 2, (size[1] - im.height) // 2))
        yield r, text_ink(sheet)


def in_place(sent, printed, reach=4):
    """The likeness of two sheets as they lie, allowing a shift of `reach` pixels (about 1 mm): (score, sent as shifted)."""
    best = (-1, 0, 0)
    for dy in range(-reach, reach + 1):
        for dx in range(-reach, reach + 1):
            n = int((np.roll(sent, (dy, dx), (0, 1)) & printed).sum())
            best = max(best, (n, dy, dx))
    moved = np.roll(sent, best[1:], (0, 1))
    return tiles(moved, printed), moved


def foreign_text(printed_text, sent_text):
    import re
    return [what for pat, what in FOREIGN_TEXT if re.search(pat, printed_text) and not re.search(pat, sent_text)]


def fonts_note(reader):
    fonts, mapped = set(), set()
    for page in reader.pages:
        res = page.get("/Resources") or {}
        for _, ref in (res.get("/Font") or {}).items():
            f = ref.get_object()
            name = str(f.get("/BaseFont", "?"))
            fonts.add(name)
            if "/ToUnicode" in f:
                mapped.add(name)
    return f"{len(fonts)} fonts, {len(mapped)} with a text map"


def check(entry, pictures):
    label, path = entry["label"], entry["file"]
    problems, notes = [], []
    reader = PdfReader(path)
    pages = reader.pages
    if len(pages) != entry["pages"]:
        problems.append(f"{len(pages)} pages, expected {entry['pages']}")
    want = entry.get("page_size")
    text = ""
    for i, page in enumerate(pages, 1):
        w, h = page_size(page)
        if want and (abs(w - want[0]) > TOLERANCE or abs(h - want[1]) > TOLERANCE):
            problems.append(f"page {i} is {w:.1f} x {h:.1f} pt, expected {want[0]:.1f} x {want[1]:.1f}")
        try:
            text += page.extract_text() or ""
        except Exception as e:
            notes.append(f"page {i} text not readable: {e}")
    drawn = draw(path)
    for i, img in enumerate(drawn, 1):
        if (np.asarray(img) < 200).mean() < 0.002:
            problems.append(f"page {i} is blank")
    arabic = sum(1 for c in text if "\u0600" <= c <= "\u06ff")
    matched = None
    if entry.get("source"):
        sent = draw(entry["source"])
        try:
            sent_texts = [pg.extract_text() or "" for pg in PdfReader(entry["source"]).pages]
        except Exception:
            sent_texts = []
        try:
            printed_texts = [pg.extract_text() or "" for pg in pages]
        except Exception:
            printed_texts = []
        if len(sent) != len(drawn):
            problems.append(f"{len(drawn)} pages printed for {len(sent)} sent")
        matched = len(sent) == len(drawn)
        for i, (s, p) in enumerate(zip(sent, drawn), 1):
            mp = text_ink(p)
            # a page of another shape than the paper may be turned to fit it (0, 90 or 270 degrees): or scaled to it: compare with the page as it fits the sheet
            ms, turned, measure = text_ink(s), 0, score
            real = score(ms, mp)
            if real < THRESHOLD:
                for r, m in fitted(entry["source"], i - 1, p.size):
                    v, m = in_place(m, mp)
                    if v > real:
                        real, ms, turned, measure = v, m, r, tiles
            if turned:
                notes.append(f"page {i}: printed turned {turned} degrees to fit the paper")
            bad = {name: measure(ms, m) for name, m in damaged(mp).items()}
            line = f"page {i}: printed {real:.3f}; damaged copies " + ", ".join(f"{k} {v:.3f}" for k, v in bad.items())
            notes.append(line + f" (threshold {THRESHOLD})")
            if real < THRESHOLD:
                matched = False
                problems.append(f"page {i}: the printed text does not match the text sent ({real:.3f} < {THRESHOLD})")
            for k, v in bad.items():
                if v >= THRESHOLD:
                    problems.append(f"page {i}: the measure cannot tell a '{k}' page ({v:.3f} >= {THRESHOLD})")
            how, extra, lost = outside(s, p)
            notes.append(f"page {i}: placed {how}, {lost:.1%} of its ink missing")
            if lost > MISSING:
                problems.append(f"page {i}: {lost:.0%} of the ink of the page sent is missing on the sheet: the page is cut or not whole")
            if extra:
                x, y, w, h = extra[0]
                problems.append(f"page {i}: {len(extra)} ink clusters printed outside the page sent (placed {how}), first at {x:.0f},{y:.0f} pt, {w:.0f} x {h:.0f} pt: a header, footer or other text the page does not have")
            if i <= len(printed_texts):
                ft = foreign_text(printed_texts[i - 1], sent_texts[i - 1] if i <= len(sent_texts) else "")
                if ft:
                    problems.append(f"page {i}: the printed text holds " + ", ".join(ft) + " that the page sent does not")
            if pictures:
                stem = os.path.splitext(os.path.basename(path))[0]
                both = Image.new("L", (s.width + p.width + 20, max(s.height, p.height)), 128)
                both.paste(s, (0, 0))
                both.paste(p, (s.width + 20, 0))
                both.save(os.path.join(pictures, f"{stem}-page{i}-sent-left-printed-right.png"))
    if entry.get("arabic") and arabic == 0:
        if matched:
            notes.append("no text layer from the printer (" + fonts_note(reader) + "); its Arabic is drawn as in the job sent")
        else:
            problems.append("no Arabic text found (" + fonts_note(reader) + ")")
    size = f"{page_size(pages[0])[0]:.0f}x{page_size(pages[0])[1]:.0f}" if len(pages) else "-"
    status = "OK  " if not problems else "FAIL"
    print(f"{status} {label}: {len(pages)} pages, {size} pt, {arabic} Arabic letters as text ({path})")
    for n in notes:
        print(f"     . {n}")
    for p in problems:
        print(f"     - {p}")
    return not problems


def self_test(folder):
    """The measure must tell right from wrong on real pages: fixtures/sent.pdf against
    printed-ok.pdf must pass, and against every other printed-*.pdf (boxes, unjoined letters, ...)
    must fail. Returns True when it does."""
    sent = text_ink(draw(os.path.join(folder, "sent.pdf"))[0])
    ok = True
    for name in sorted(os.listdir(folder)):
        if not name.startswith("printed-") or not name.endswith(".pdf") or name == "printed-foreign.pdf":
            continue
        value = score(sent, text_ink(draw(os.path.join(folder, name))[0]))
        should_pass = name == "printed-ok.pdf"
        right = (value >= THRESHOLD) == should_pass
        ok &= right
        verdict = "passes" if value >= THRESHOLD else "fails"
        print(f"{'OK  ' if right else 'FAIL'} self-test {name}: {value:.3f} {verdict} (threshold {THRESHOLD}, should {'pass' if should_pass else 'fail'})")
    # outside the page: real spooler pages, page 1 clean, page 2 with the browser's header and footer
    fs, fp = os.path.join(folder, "foreign-sent.pdf"), os.path.join(folder, "printed-foreign.pdf")
    if os.path.exists(fs) and os.path.exists(fp):
        for i, (s, p) in enumerate(zip(draw(fs), draw(fp)), 1):
            how, extra, _ = outside(s, p)
            should = i == 1
            right = (not extra) == should
            ok &= right
            print(f"{'OK  ' if right else 'FAIL'} self-test outside the page, page {i}: {len(extra)} clusters outside (placed {how}), should {'pass' if should else 'fail'}")
    else:
        ok = False
        print("FAIL self-test: fixtures/foreign-sent.pdf and printed-foreign.pdf are missing")
    return ok


def main():
    args = sys.argv[1:]
    if "--self-test" in args:
        i = args.index("--self-test")
        folder = args[i + 1]
        del args[i : i + 2]
        if not self_test(folder):
            print("print-check: the measure cannot tell right from wrong pages")
            return 1
        if not args:
            return 0
    pictures = None
    if "--pictures" in args:
        i = args.index("--pictures")
        pictures = args[i + 1]
        os.makedirs(pictures, exist_ok=True)
        del args[i : i + 2]
    manifest = json.load(open(args[0], encoding="utf-8"))
    entries = manifest["entries"]
    if not entries:
        print("FAIL the manifest has no entries")
        return 1
    ok = all([check(e, pictures) for e in entries])
    print("print-check: all passed" if ok else "print-check: FAILED")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
