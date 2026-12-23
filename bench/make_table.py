"""Joins rust.json and pdfjs.json into the bench table. Usage: python make_table.py rust.json pdfjs.json out.md"""
import json, sys
r = json.load(open(sys.argv[1], encoding="utf-8")); c = json.load(open(sys.argv[2], encoding="utf-8")); checks = json.load(open(__import__("os").path.join(__import__("os").path.dirname(__import__("os").path.abspath(__file__)), "checks.json"), encoding="utf-8"))
labels = {k: v["label"] for k, v in checks.items()}; labels.update({"annotate": "Annotate: highlight + Arabic note, save, reopen, list", "print_to_pdf": "Print output: A4 fit, print-ready PDF, page count"})
def cell(items):
    if not items: return "—"
    oks = [x["ok"] for x in items]
    if all(o is None for o in oks): return "not measured"
    p = sum(1 for o in oks if o); return f"{p}/{len(oks)} pass"
lines = ["| Feature | Previous program (pdf.js engine) | New program (Rust) | Verdict |", "|---|---|---|---|"]
tot = {"ok": 0, "all": 0}
for k in labels:
    rr, cc = r["results"].get(k), c["results"].get(k)
    rp = sum(1 for x in rr or [] if x["ok"]); rn = len(rr or []); cp = sum(1 for x in cc or [] if x["ok"]); cn = len(cc or []); cmeas = cc and any(x["ok"] is not None for x in cc)
    if not rr: v = "not run"
    elif rp < rn: v = "BEHIND" if (not cmeas or cp >= rp) else "behind"
    elif not cmeas: v = "new program passes; no baseline"
    elif rp >= cp: v = "equal or better"
    else: v = "?"
    tot["all"] += 1; tot["ok"] += v in ("equal or better", "new program passes; no baseline")
    lines.append(f"| {labels[k]} | {cell(cc)} | {cell(rr)} | {v} |")
lines += ["", f"Features equal or better (or passing with no measurable baseline): {tot['ok']} of {tot['all']}.", "", "Failing detail:"]
for k in labels:
    for name, d in (("new", r["results"].get(k)), ("previous", c["results"].get(k))):
        for x in d or []:
            if x["ok"] is False: lines.append(f"- {labels[k]} [{name}]: {x['detail']}")
open(sys.argv[3], "w", encoding="utf-8").write("\n".join(lines) + "\n"); print("\n".join(lines))
