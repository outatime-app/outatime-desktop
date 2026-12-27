// node assets.mjs: ready-to-use files in ../assets (logo SVG and PNG, tray PNG, .ico source sizes).
import { mkdirSync, writeFileSync } from 'node:fs';
import { deflateSync, crc32 } from 'node:zlib';
import { Board, mark, wordmark, tw } from './parts.mjs';
import { toSvg } from './kit.mjs';
import { trayGrid, trayText, STATES } from './b-brand.mjs';
import { open } from './browser.mjs';
const dir = new URL('../assets/', import.meta.url); for (const d of ['icon', 'tray', 'svg']) mkdirSync(new URL(d + '/', dir), { recursive: true });
const put = (f, x) => writeFileSync(new URL(f, dir), x);
const chunk = (t, d) => { const h = Buffer.alloc(4); h.writeUInt32BE(d.length); const b = Buffer.concat([Buffer.from(t), d]), c = Buffer.alloc(4); c.writeUInt32BE(crc32(b)); return Buffer.concat([h, b, c]); };
const png = (g) => { const n = g.length, raw = Buffer.alloc(n * (n * 4 + 1)); g.forEach((r, y) => r.forEach((c, x) => { if (c) { const i = y * (n * 4 + 1) + 1 + x * 4; for (let k = 0; k < 3; k++) raw[i + k] = parseInt(c.slice(1 + k * 2, 3 + k * 2), 16); raw[i + 3] = 255; } })); const h = Buffer.alloc(13); h.writeUInt32BE(n, 0); h.writeUInt32BE(n, 4); h[8] = 8; h[9] = 6; return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', h), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]); };
for (const s of STATES) if (s !== 'idle') for (const n of [16, 20, 24, 32]) put(`tray/${s}_${n}.png`, png(trayGrid(s, n)));
// The countdown texts as text pictures (# = filled): what draw_text in src/ui/tray.rs must draw, for its test.
{ const out = ['# Size, text, then the icon, one line for each row. "#" is the text colour, "." the background, " " transparent.'];
  for (const n of [16, 20, 24, 32]) for (const t of ['1d', '2d', '3d', '4d', '5d', '6d', '7d', ...Array.from({ length: 23 }, (_, i) => `${i + 1}h`), ...Array.from({ length: 59 }, (_, i) => `${i + 1}m`), '<1m']) {
    const g = trayGrid('base-normal', n, t), bg = g[1][n >> 1]; if (g.some((r) => r.length !== n)) throw new Error('size'); out.push(`${n} ${t}`, ...g.map((r) => r.map((c) => !c ? ' ' : c === '#FBFAF7' ? '#' : '.').join(''))); }
  put('tray/countdown.txt', out.join('\n') + '\n'); }
const br = await open(), icons = [];
const m = (s, o) => { const b = new Board('', '', s, s, null); mark(b, 0, 0, s, o); return toSvg(b); };
for (const s of [16, 20, 24, 32, 40, 48, 64, 128, 256]) { const x = await br.shot(m(s), s, s); put(`icon/icon-${s}.png`, x); icons.push([s, x]); }
// The tray without a next event is the app icon; the title bar on blue has the dark square.
for (const n of [16, 20, 24, 32]) { put(`tray/idle_${n}.png`, await br.shot(m(n), n, n)); put(`tray/idle-on-blue_${n}.png`, await br.shot(m(n, { bg: '#0F1B2D' }), n, n)); }
const head = Buffer.alloc(6 + 16 * icons.length); head.writeUInt16LE(1, 2); head.writeUInt16LE(icons.length, 4); let off = head.length; icons.forEach(([s, x], i) => { const o = 6 + i * 16; head[o] = s % 256; head[o + 1] = s % 256; head.writeUInt16LE(1, o + 4); head.writeUInt16LE(32, o + 6); head.writeUInt32LE(x.length, o + 8); head.writeUInt32LE(off, o + 12); off += x.length; }); put('icon/outatime.ico', Buffer.concat([head, ...icons.map((i) => i[1])]));
put('svg/mark.svg', m(256)); put('svg/mark-on-blue.svg', m(256, { bg: '#0F1B2D' }));
await br.close(); process.exit(0);
