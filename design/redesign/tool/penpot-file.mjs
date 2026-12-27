// node penpot-file.mjs: writes ../outatime-redesign.penpot from out/outlined.json (run outline.mjs first). Needs PENPOT_LIB, the
// path of an installed @penpot/library (npm install --ignore-scripts @penpot/library, in any folder).
import { createWriteStream, readFileSync } from 'node:fs';
import { Writable } from 'node:stream';
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const lib = await import(pathToFileURL(path.join(process.env.PENPOT_LIB, 'target/library/penpot.js')));
const boards = JSON.parse(readFileSync(new URL('./out/outlined.json', import.meta.url)));
const FONT = { b: 'barlow', c: 'barlow-condensed', r: 'racing-sans-one' }, NAME = { b: 'Barlow', c: 'Barlow Condensed', r: 'Racing Sans One' };
const c = lib.createBuildContext(); c.addFile({ name: 'OUTATIME redesign definitivo' });
const paint = (o) => ({ fills: o.f ? [{ fillColor: o.f, fillOpacity: 1 }] : [], strokes: o.s ? [{ strokeColor: o.s, strokeOpacity: 1, strokeWidth: o.sw, strokeStyle: 'solid', strokeAlignment: o.t === 'p' ? 'center' : 'inner', ...(o.t === 'p' ? { strokeCapStart: 'round', strokeCapEnd: 'round' } : {}) }] : [], ...(o.op < 1 ? { opacity: o.op } : {}) });
const box = (d) => { const xs = [], ys = []; let i = 0; for (const m of d.match(/[A-Z]|-?\d*\.?\d+/g)) /[A-Z]/.test(m) ? i = 0 : (i++ % 2 ? ys : xs).push(+m); const x = Math.min(...xs), y = Math.min(...ys); return { x, y, width: Math.max(0.01, Math.max(...xs) - x), height: Math.max(0.01, Math.max(...ys) - y) }; };
for (const page of [...new Set(boards.map((b) => b.page))]) {
  c.addPage({ name: page }); let X = 0, Y = 0, H = 0; const wide = 2800;
  for (const d of boards.filter((b) => b.page === page).sort((a, b) => a.name.replace(/ · .*/, '').localeCompare(b.name.replace(/ · .*/, ''), 'en') || (/light$/.test(a.name) ? -1 : 1))) {
    const dark = / dark$/.test(d.name); if (!dark && X > wide - 2 * d.w) { X = 0; Y += H + 100; H = 0; }
    c.addBoard({ name: d.name, x: X, y: Y, width: d.w, height: d.h, fills: d.fill ? [{ fillColor: d.fill, fillOpacity: 1 }] : [], strokes: d.stroke ? [{ strokeColor: d.stroke, strokeOpacity: 1, strokeWidth: d.sw, strokeStyle: 'solid', strokeAlignment: 'inner' }] : [], r1: d.rad, r2: d.rad, r3: d.rad, r4: d.rad });
    let g = ''; const count = {}; d.items.forEach((o, i) => { if (o.g && o.g !== d.items[i - 1]?.g) { let n = 0; while (d.items[i + n]?.g === o.g) n++; count[i] = n; } });
    d.items.forEach((o, i) => {
      if (g && o.g !== g) { c.closeGroup(); g = ''; } if (count[i] > 1) { c.addGroup({ name: o.g }); g = o.g; }
      const at = { x: X + o.x, y: Y + o.y, width: Math.max(0.5, o.w), height: Math.max(0.5, o.h) }, r = Math.min(o.rad ?? 0, o.w / 2 || 0, o.h / 2 || 0);
      if (o.t === 'r') c.addRect({ name: 'box', ...at, r1: r, r2: r, r3: r, r4: r, ...paint(o) });
      else if (o.t === 'c') c.addCircle({ name: 'circle', ...at, ...paint(o) });
      else if (o.t === 'p') { let k = 0; const dd = o.d.trim().replace(/[A-Z]|-?\d*\.?\d+/g, (m) => /[A-Z]/.test(m) ? (k = 0, m) : String(Math.round((+m + (k++ % 2 ? Y : X)) * 100) / 100)); c.addPath({ name: o.n?.slice(0, 40) ?? 'line', content: dd, ...box(dd), ...paint(o) }); }
      else {
        const w = String(o.fam === 'r' ? 400 : o.w), st = { fontId: `gfont-${FONT[o.fam]}`, fontFamily: NAME[o.fam], fontVariantId: w === '400' ? 'regular' : w, fontWeight: w, fontStyle: 'normal', fontSize: String(Math.round(o.size * 100) / 100), lineHeight: '1.2', letterSpacing: '0', textDecoration: 'none', textTransform: 'none', fills: [{ fillColor: o.f, fillOpacity: 1 }] };
        c.addText({ name: o.s.slice(0, 40), x: X + o.x, y: Y + o.y - o.size * 0.65, width: Math.ceil(o.tw) + 6, height: Math.ceil(o.size * 1.2), growType: 'fixed', ...(o.op < 1 ? { opacity: o.op } : {}), content: { type: 'root', verticalAlign: 'top', children: [{ type: 'paragraph-set', children: [{ type: 'paragraph', textAlign: 'left', ...st, children: [{ text: o.s, ...st }] }] }] } });
      }
    });
    if (g) c.closeGroup(); c.closeBoard(); X += d.w + (/ light$/.test(d.name) ? 24 : 90); H = Math.max(H, d.h);
  }
  c.closePage();
}
c.closeFile(); await lib.exportStream(c, Writable.toWeb(createWriteStream(new URL('../outatime-redesign.penpot', import.meta.url)))); console.log('ok');
