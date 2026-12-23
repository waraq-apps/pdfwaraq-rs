// Baseline for the bench: pdf.js (the engine the previous program embeds) in headless Chromium, on CI only.
// Usage: node run_pdfjs.js OUT_JSON   (needs pdfjs-dist and playwright installed next to it)
const fs = require('fs'), path = require('path'), http = require('http');
const { chromium } = require('playwright');
const checks = JSON.parse(fs.readFileSync(path.join(__dirname, 'checks.json'), 'utf8'));
const pdfs = path.join(__dirname, 'pdfs');
const out = process.argv[2];
const nfkc = s => s.normalize('NFKC');
const root = path.join(__dirname, 'node_modules', 'pdfjs-dist');
const srv = http.createServer((req, res) => {
  const u = decodeURIComponent(req.url.split('?')[0]);
  const f = u === '/' ? null : u.startsWith('/pdfs/') ? path.join(pdfs, u.slice(6)) : path.join(root, u);
  if (!f || !fs.existsSync(f)) { res.writeHead(u === '/' ? 200 : 404, { 'content-type': 'text/html' }); return res.end('<html><body></body></html>'); }
  res.writeHead(200, { 'content-type': f.endsWith('.mjs') || f.endsWith('.js') ? 'text/javascript' : 'application/octet-stream' }); res.end(fs.readFileSync(f));
});
const res = {};
const put = (k, ok, detail, ms) => (res[k] = res[k] || []).push({ ok: !!ok, detail, ms });
(async () => {
  await new Promise(r => srv.listen(0, r)); const base = 'http://127.0.0.1:' + srv.address().port;
  const b = await chromium.launch(); const page = await b.newPage();
  await page.goto(base + '/');
  await page.evaluate(async base => { const m = await import(base + '/build/pdf.min.mjs'); m.GlobalWorkerOptions.workerSrc = base + '/build/pdf.worker.min.mjs'; window.pdfjsLib = m; }, base);
  const open = (f, pw) => page.evaluate(async ([base, f, pw]) => {
    const t = performance.now();
    try { const d = await pdfjsLib.getDocument({ url: base + '/pdfs/' + f, password: pw }).promise; window.__d = d; return { ok: true, pages: d.numPages, ms: Math.round(performance.now() - t) }; }
    catch (e) { return { ok: false, err: String(e.name || e) + ':' + String(e.message || '').slice(0, 60), ms: Math.round(performance.now() - t) }; }
  }, [base, f, pw]);
  const text = async f => { const o = await open(f); if (!o.ok) return null; return page.evaluate(async () => { const g = await window.__d.getPage(1); const tc = await g.getTextContent(); return tc.items.map(i => i.str + (i.hasEOL ? '\n' : '')).join(''); }); };
  for (const [k, c] of Object.entries(checks)) {
    try {
      if (c.contains || c.nfkc_contains) { const t = await text(c.file); for (const w of [...(c.contains || []), ...(c.nfkc_contains || [])]) put(k, t !== null && nfkc(t).includes(nfkc(w)), `${c.file}: «${w}»`); }
      else if (c.nfkc_order) { const t = nfkc(await text(c.file) || ''); const idx = c.nfkc_order.map(w => t.indexOf(nfkc(w))); put(k, !idx.includes(-1) && idx.every((v, i) => i === 0 || v >= idx[i - 1]), `${c.file}: positions ${JSON.stringify(idx)}`); }
      else if (c.empty_text) { const t = await text(c.file); put(k, t !== null && !t.trim(), c.file); }
      else if (k === 'open_pages') { for (const [f, n] of Object.entries(c.files)) { const o = await open(f); put(k, o.ok && o.pages === n, `${f}: ${o.pages} of ${n}`, o.ms); } }
      else if (k === 'open_locked') { const a = await open(c.file); put(k, !a.ok, 'refused without password: ' + (a.err || 'opened')); const w = await open(c.file, c.password); put(k, w.ok && w.pages === c.pages, `with password: ${w.pages}`, w.ms); }
      else if (k === 'open_corrupt') { const o = await open(c.file); put(k, true, o.ok ? `opened (${o.pages} pages)` : 'refused: ' + o.err, o.ms); }
      else if (k === 'form_fields') { await open(c.file); const n = await page.evaluate(async () => { const g = await window.__d.getPage(1); return (await g.getAnnotations()).filter(a => a.subtype === 'Widget').length; }); put(k, n >= c.min_fields, `${n} field(s)`); }
      else if (k === 'render') { for (const f of c.files) { const o = await open(f); if (!o.ok) { put(k, false, `${f}: ${o.err}`); continue; }
        const r = await page.evaluate(async () => { const g = await window.__d.getPage(1); const v = g.getViewport({ scale: 1 }); const cv = document.createElement('canvas'); cv.width = Math.ceil(v.width); cv.height = Math.ceil(v.height); const x = cv.getContext('2d'); x.fillStyle = '#fff'; x.fillRect(0, 0, cv.width, cv.height); const t = performance.now(); await g.render({ canvasContext: x, viewport: v }).promise; const d = x.getImageData(0, 0, cv.width, cv.height).data; let dark = 0; for (let i = 0; i < d.length; i += 4) if (d[i] < 160) dark++; return { w: cv.width, h: cv.height, dark: dark / (cv.width * cv.height), ms: Math.round(performance.now() - t) }; });
        put(k, r.w > 100 && r.h > 100 && (r.dark > 0.0005 || f === 'scanned_en.pdf'), `${f}: ${r.w}x${r.h}, dark ${r.dark.toFixed(4)}`, r.ms); } }
    } catch (e) { put(k, false, 'runner error: ' + e); }
  }
  put('annotate', null, 'not measurable here: the previous program edits and saves in its own page code, not in pdf.js'); res.annotate[0].ok = null;
  put('print_to_pdf', null, 'not measurable here: the previous program prints through the browser host'); res.print_to_pdf[0].ok = null;
  fs.writeFileSync(out, JSON.stringify({ engine: 'pdf.js ' + (await page.evaluate(() => pdfjsLib.version)) + ' in headless Chromium', results: res }, null, 1));
  console.log(JSON.stringify(Object.fromEntries(Object.entries(res).map(([k, v]) => [k, v.map(x => x.ok)]))));
  await b.close(); srv.close();
})().catch(e => { console.error(e); process.exit(1); });
