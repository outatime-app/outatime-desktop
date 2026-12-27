// node outline.mjs: out/outlined.json, the boards with every text turned into one path per text (Penpot
// loads Google font weights unreliably, so live texts fall back to another font there).
// Needs OPENTYPE (folder of an installed opentype.js) and FONTS (Barlow-400.ttf, BarlowCondensed-700.ttf, RacingSansOne-400.ttf…).
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
const ot = createRequire(process.env.OPENTYPE + '/')('opentype.js'), FN = { b: 'Barlow', c: 'BarlowCondensed', r: 'RacingSansOne' }, fonts = {};
const font = (f, w) => { const k = `${FN[f]}-${f === 'r' ? 400 : Math.min(700, w)}`, b = readFileSync(`${process.env.FONTS}/${k}.ttf`); return fonts[k] ??= ot.parse(b.buffer.slice(b.byteOffset, b.byteOffset + b.length)); };
const PAGE = { R1: '1 Popup avviso', R2: '2 Popover calendario', R3: '3 Notifiche', R5: '9 Logo e tray', R6: '10 Componenti' };
const SET = { 0: '4 Impostazioni, Calendari', 2: '5 Impostazioni, Avvisi', 3: '6 Impostazioni, Suoni', 4: '7 Impostazioni, Silenzio e scorciatoie', 5: '7 Impostazioni, Silenzio e scorciatoie', 6: '8 Impostazioni, Generali e Info', 7: '8 Impostazioni, Generali e Info', 8: '8b Impostazioni, Ricerca e finestra' };
const all = JSON.parse(readFileSync(new URL('./out/boards.json', import.meta.url))); let worst = [0], missing = new Set();
for (const b of all) { b.page = b.page.startsWith('R4') ? SET[b.name[0] === '1' ? 0 : b.name[0]] : PAGE[b.page.slice(0, 2)]; b.items = b.items.flatMap((o) => { if (o.t !== 't') return o;
  if (o.s.endsWith('↗')) { // Barlow has no ↗: draw it
    const s = o.s.slice(0, -1), x = o.x + font(o.fam, o.w).getAdvanceWidth(s, o.size), k = o.size, r = (v) => v.toFixed(2), l = r(x + k * 0.05), h = r(x + k * 0.5), t = r(o.y - k * 0.27), z = r(o.y + k * 0.25);
    o = { ...o, s, tw: x - o.x }; b.redo = true; b.extra = [...(b.extra ?? []), { t: 'p', d: `M ${l} ${z} L ${h} ${t} M ${r(x + k * 0.14)} ${t} L ${h} ${t} L ${h} ${r(o.y + k * 0.12)}`, s: o.f, sw: k * 0.12, op: o.op, g: o.g }]; }
  const F = font(o.fam, o.w); for (const ch of o.s) if (!F.charToGlyphIndex(ch)) missing.add(ch);
  const w = F.getAdvanceWidth(o.s, o.size), off = Math.abs(w - o.tw); if (off > worst[0]) worst = [off, o.s, b.name];
  return { t: 'p', d: F.getPath(o.s, o.x, o.y + o.size * 0.35, o.size).toPathData(2), f: o.f, op: o.op, g: o.g, n: o.s }; }).filter((o) => o.t !== 'p' || o.d); if (b.extra) b.items.push(...b.extra); delete b.extra; }
writeFileSync(new URL('./out/outlined.json', import.meta.url), JSON.stringify(all)); console.log('largest width difference', worst, 'missing', [...missing].join(' '));
