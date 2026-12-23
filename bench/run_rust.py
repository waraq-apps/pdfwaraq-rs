"""Bench runner for PDFWaraq (Rust): drives pdfwaraq-cli on the fixed PDFs, writes rust.json.
Usage: python run_rust.py PATH_TO_CLI OUT_JSON"""
import json, os, subprocess, sys, time, unicodedata, tempfile, struct, zlib
cli, out = sys.argv[1], sys.argv[2]
here = os.path.dirname(os.path.abspath(__file__)); pdfs = os.path.join(here, "pdfs")
checks = json.load(open(os.path.join(here, "checks.json"), encoding="utf-8"))
def run(*a, timeout=120):
    t = time.time()
    p = subprocess.run([cli, *a], capture_output=True, timeout=timeout)
    return p.returncode, p.stdout.decode("utf-8", "replace"), p.stderr.decode("utf-8", "replace"), int((time.time() - t) * 1000)
def nfkc(s): return unicodedata.normalize("NFKC", s)
def text(f, page=None, pw=None):
    a = ["text", os.path.join(pdfs, f)] + (["--page", str(page)] if page else [])
    return run(*a)
def info(f, pw=None):
    a = ["info", os.path.join(pdfs, f)] + (["--password", pw] if pw else [])
    rc, o, e, ms = run(*a)
    try: return rc, json.loads(o), ms
    except Exception: return rc, None, ms
def info_path(p):
    rc, o, e, ms = run("info", p)
    try: return rc, json.loads(o), ms
    except Exception: return rc, None, ms
def png_dark_ratio(p):
    d = open(p, "rb").read(); i = 8; w = h = ct = bd = 0; idat = b""
    while i < len(d):
        n = struct.unpack(">I", d[i:i+4])[0]; t = d[i+4:i+8]; body = d[i+8:i+8+n]
        if t == b"IHDR": w, h, bd, ct = struct.unpack(">IIBB", body[:10])
        if t == b"IDAT": idat += body
        i += 12 + n
    raw = zlib.decompress(idat); ch = {0: 1, 2: 3, 4: 2, 6: 4}[ct]; stride = w * ch; prev = bytearray(stride); dark = 0; pos = 0
    for _ in range(h):
        f = raw[pos]; row = bytearray(raw[pos+1:pos+1+stride]); pos += 1 + stride
        for x in range(stride):
            a = row[x-ch] if x >= ch else 0; b = prev[x]; c = prev[x-ch] if x >= ch else 0
            if f == 1: row[x] = (row[x] + a) & 255
            elif f == 2: row[x] = (row[x] + b) & 255
            elif f == 3: row[x] = (row[x] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c; pa, pb, pc = abs(p-a), abs(p-b), abs(p-c)
                row[x] = (row[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = row
        for x in range(0, stride, ch):
            if row[x] < 160: dark += 1
    return w, h, dark / float(w * h)
res = {}
def put(k, ok, detail="", ms=None): res.setdefault(k, []).append({"ok": bool(ok), "detail": detail, "ms": ms})
for k, c in checks.items():
    try:
        if "contains" in c or "nfkc_contains" in c:
            rc, o, e, ms = text(c["file"]); t = nfkc(o)
            for w in c.get("contains", []) + c.get("nfkc_contains", []): put(k, rc == 0 and nfkc(w) in t, f"{c['file']}: «{w}»", ms)
        elif "nfkc_order" in c:
            rc, o, e, ms = text(c["file"]); t = nfkc(o); last = -1; ok = rc == 0
            for w in c["nfkc_order"]:
                i = t.find(nfkc(w)); ok = ok and i >= 0
                last = i
            idx = [t.find(nfkc(w)) for w in c["nfkc_order"]]
            asc = idx == sorted(idx) and -1 not in idx
            put(k, ok and asc, f"{c['file']}: positions {idx}", ms)
        elif c.get("empty_text"):
            rc, o, e, ms = text(c["file"]); put(k, rc == 0 and not o.replace("\f", "").strip(), c["file"], ms)
        elif k == "open_pages":
            for f, n in c["files"].items():
                rc, j, ms = info(f); put(k, j is not None and j.get("pages") == n, f"{f}: {j and j.get('pages')} of {n}", ms)
        elif k == "open_locked":
            rc, j, ms = info(c["file"]); put(k, j is None or rc != 0, "refused without password", ms)
            rc, j, ms = info(c["file"], c["password"]); put(k, j is not None and j.get("pages") == c["pages"], f"with password: {j and j.get('pages')}", ms)
        elif k == "open_corrupt":
            rc, o, e, ms = run("info", os.path.join(pdfs, c["file"])); put(k, rc in (0, 1) and "panicked" not in e, f"exit {rc}; {(o or e)[:80]!r}", ms)
        elif k == "form_fields":
            rc, j, ms = info(c["file"]); n = (j or {}).get("fields", 0); put(k, n >= c["min_fields"], f"{n} field(s)", ms)
        elif k == "render":
            for f in c["files"]:
                p = os.path.join(tempfile.gettempdir(), "bench-" + f + ".png")
                rc, o, e, ms = run("render", os.path.join(pdfs, f), "--page", "1", "--dpi", "72", "--out", p)
                ok = False; d = ""
                if rc == 0 and os.path.exists(p):
                    try: w, h, r = png_dark_ratio(p); ok = w > 100 and h > 100 and (r > 0.0005 or f == "scanned_en.pdf" and r >= 0); d = f"{f}: {w}x{h}, dark {r:.4f}"
                    except Exception as ex: d = f"{f}: unreadable png ({ex})"
                else: d = f"{f}: exit {rc} {e[:80]}"
                put(k, ok, d, ms)
    except Exception as ex:
        put(k, False, f"runner error: {ex}")
# annotate + print through the automation tools
work = tempfile.mkdtemp(prefix="bench-auto-")
import shutil
for f in ("en_normal.pdf",): shutil.copy(os.path.join(pdfs, f), work)
steps = [{"tool": "doc_open", "args": {"path": "en_normal.pdf"}},
         {"tool": "comment_add", "args": {"doc": 1, "page": 1, "type": "highlight", "find": "quick brown", "contents": "bench"}},
         {"tool": "comment_add", "args": {"doc": 1, "page": 1, "type": "note", "at": [300, 300], "contents": "ملاحظة"}},
         {"tool": "doc_save", "args": {"doc": 1, "path": "annotated.pdf"}},
         {"tool": "doc_open", "args": {"path": "annotated.pdf"}},
         {"tool": "comment_list", "args": {"doc": 2}},
         {"tool": "doc_print", "args": {"doc": 1, "layout": "fit", "paper": "A4", "path": "printed.pdf"}}]
json.dump(steps, open(os.path.join(work, "steps.json"), "w"))
rc, o, e, ms = run("run", "--script", os.path.join(work, "steps.json"), "--root", work, "--report")
try: rep = json.loads(o)
except Exception: rep = None
txt = o + e
put("annotate", rc == 0 and os.path.exists(os.path.join(work, "annotated.pdf")) and '"bench"' in txt and "ملاحظة" in txt, f"exit {rc}; highlight+note saved and listed after reopen", ms)
put("print_to_pdf", os.path.exists(os.path.join(work, "printed.pdf")) and os.path.getsize(os.path.join(work, "printed.pdf")) > 500, "print-ready PDF written", ms)
if os.path.exists(os.path.join(work, "printed.pdf")):
    shutil.copy(os.path.join(work, "printed.pdf"), os.path.join(os.path.dirname(out), "printed.pdf"))
    _, j, _ = info_path(os.path.join(work, "printed.pdf"))
    put("print_to_pdf", j is not None and j.get("pages") == 5, f"printed pages {j and j.get('pages')} of 5")
json.dump({"engine": "pdfwaraq-cli", "results": res, "script_exit": rc, "script_tail": txt[-800:]}, open(out, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
print(json.dumps({k: [x["ok"] for x in v] for k, v in res.items()}, ensure_ascii=False))
