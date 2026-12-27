// Drawing kit. Every board is a list of simple shapes with absolute coordinates, so the same source
// gives the SVG/PNG references (render.mjs) and the native Penpot shapes (penpot.js).
import { readFileSync, existsSync } from 'node:fs';
const W = existsSync(new URL('./widths.json', import.meta.url)) ? JSON.parse(readFileSync(new URL('./widths.json', import.meta.url))) : {};
export const FONTS = { b: 'Barlow', c: 'Barlow Condensed', r: 'Racing Sans One' };

/** Width of a text in px, from the measured advance widths of the real fonts. */
export function tw(s, size, w = 500, f = 'b') {
  const t = W[f + (f === 'r' ? 400 : w)] || {};
  let n = 0; for (const ch of String(s)) n += t[ch] ?? 0.55;
  return n * size;
}
/** Shorten with an ellipsis to fit `max`. */
export function elide(s, max, size, w, f) {
  if (tw(s, size, w, f) <= max) return s;
  while (s && tw(s + '…', size, w, f) > max) s = s.slice(0, -1);
  return s.trimEnd() + '…';
}
export function wrap(s, max, size, w = 400, f = 'b') {
  const out = []; let line = '';
  for (const word of s.split(' ')) {
    const next = line ? line + ' ' + word : word;
    if (tw(next, size, w, f) > max && line) { out.push(line); line = word; } else line = next;
  }
  out.push(line); return out;
}

export const pal = (d) => d
  ? { d, bg: '#131A29', side: '#0C111D', card: '#1B2437', ink: '#EEF1F7', mute: '#9AA5B8', line: '#2E384C', soft: '#232E46', off: '#46526B', blue: '#3D4FC4', link: '#AEB8FF', yel: '#FFC233', fin: '#C24E00', orange: '#FF9A52', red: '#FF8A7E', redbg: '#C6352B', green: '#5CC58B', inv: '#0F1B2D', join: '#EEF1F7', onjoin: '#0F1B2D', rail: '#0C111D' }
  : { d, bg: '#F3F5F9', side: '#FFFFFF', card: '#FFFFFF', ink: '#0F1B2D', mute: '#566275', line: '#D9DEE6', soft: '#E9ECF5', off: '#B9C1CF', blue: '#3D4FC4', link: '#3D4FC4', yel: '#FFC233', fin: '#C24E00', orange: '#B34700', red: '#B42318', redbg: '#B42318', green: '#1E7A4C', inv: '#FFFFFF', join: '#0F1B2D', onjoin: '#FFFFFF', rail: '#3D4FC4' };
export const TONES = { work: '#7A5CD6', team: '#2F7F7F', personal: '#B07A1C', office: '#B5527A' };

const n2 = (v) => Math.round(v * 100) / 100;
/** Polyline / arc helpers: only M L C Z come out. */
export const arc = (cx, cy, r, a0, a1, move = true) => {
  const rad = (a) => (a - 90) * Math.PI / 180, steps = Math.max(1, Math.ceil(Math.abs(a1 - a0) / 60)), d = (a1 - a0) / steps;
  const k = 4 / 3 * Math.tan(d * Math.PI / 720); let s = '';
  for (let i = 0; i < steps; i++) {
    const a = rad(a0 + d * i), b = rad(a0 + d * (i + 1));
    const [x0, y0, x3, y3] = [cx + r * Math.cos(a), cy + r * Math.sin(a), cx + r * Math.cos(b), cy + r * Math.sin(b)];
    if (!i && move) s += `M ${n2(x0)} ${n2(y0)} `;
    s += `C ${n2(x0 - k * r * Math.sin(a))} ${n2(y0 + k * r * Math.cos(a))} ${n2(x3 + k * r * Math.sin(b))} ${n2(y3 - k * r * Math.cos(b))} ${n2(x3)} ${n2(y3)} `;
  }
  return s;
};
/** Scale and move a path made of absolute M L C Z. */
export const tf = (d, k, x, y) => { let i = 0; return d.replace(/[A-Z]|-?\d*\.?\d+/g, (m) => /[A-Z]/.test(m) ? (i = 0, m) : String(n2(m * k + (i++ % 2 ? y : x)))); };

export class Board {
  constructor(page, name, w, h, fill, o = {}) { Object.assign(this, { page, name, w, h, fill, rad: o.rad ?? 0, stroke: o.stroke, sw: o.sw ?? 1 }); this.items = []; this.grp = ''; }
  g(name, fn) { const old = this.grp; this.grp = name; fn(); this.grp = old; return this; }
  add(o) { if (this.grp) o.g = this.grp; this.items.push(o); return this; }
  r(x, y, w, h, f, o = {}) { return this.add({ t: 'r', x: n2(x), y: n2(y), w: n2(w), h: n2(h), f, rad: o.rad ?? 0, s: o.s, sw: o.sw ?? 1, op: o.op ?? 1 }); }
  c(cx, cy, rad, f, o = {}) { return this.add({ t: 'c', x: n2(cx - rad), y: n2(cy - rad), w: n2(rad * 2), h: n2(rad * 2), f, s: o.s, sw: o.sw ?? 1, op: o.op ?? 1 }); }
  p(d, o) { return this.add({ t: 'p', d, f: o.f, s: o.s, sw: o.sw ?? 2, op: o.op ?? 1 }); }
  /** Text; y is the vertical centre of the capitals. al: l, c, r relative to x. */
  t(s, x, y, size, f, o = {}) {
    const fam = o.f ?? 'b', w = fam === 'r' ? 400 : o.w ?? 500; s = String(s);
    if (o.max) s = elide(s, o.max, size, w, fam);
    const width = tw(s, size, w, fam), al = o.al ?? 'l';
    if (o.fit && width > o.fit) (this.warn ??= []).push(`"${s}" ${Math.round(width)}>${Math.round(o.fit)}`);
    this.add({ t: 't', s, x: n2(al === 'c' ? x - width / 2 : al === 'r' ? x - width : x), y: n2(y), size, f, fam, w, tw: n2(width), op: o.op ?? 1 });
    return width;
  }
  /** Wrapped paragraph; returns the y after the last line. */
  para(s, x, y, size, f, max, o = {}) { const lh = o.lh ?? size * 1.35; for (const l of wrap(s, max, size, o.w ?? 400, o.f)) { this.t(l, o.al === 'c' ? x + max / 2 : x, y, size, f, { ...o, w: o.w ?? 400 }); y += lh; } return y; }
}

export function toSvg(b, k = 1) {
  const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;');
  const st = (o) => `${o.f ? ` fill="${o.f}"` : ' fill="none"'}${o.s ? ` stroke="${o.s}" stroke-width="${o.sw}" stroke-linecap="round" stroke-linejoin="round"` : ''}${o.op < 1 ? ` opacity="${o.op}"` : ''}`;
  const body = []; let g = '';
  for (const o of b.items) {
    if ((o.g ?? '') !== g) { if (g) body.push('</g>'); g = o.g ?? ''; if (g) body.push(`<g id="${esc(g)}">`); }
    // A stroke is drawn inside the shape, as Slint does with border-width.
    const i = o.s ? o.sw / 2 : 0;
    if (o.t === 'r') body.push(`<rect x="${n2(o.x + i)}" y="${n2(o.y + i)}" width="${n2(Math.max(0, o.w - 2 * i))}" height="${n2(Math.max(0, o.h - 2 * i))}" rx="${n2(Math.max(0, Math.min(o.rad, o.w / 2, o.h / 2) - i))}"${st(o)}/>`);
    if (o.t === 'c') body.push(`<ellipse cx="${n2(o.x + o.w / 2)}" cy="${n2(o.y + o.h / 2)}" rx="${n2(o.w / 2 - i)}" ry="${n2(o.h / 2 - i)}"${st(o)}/>`);
    if (o.t === 'p') body.push(`<path d="${o.d.trim()}"${st(o)}/>`);
    if (o.t === 't') body.push(`<text x="${o.x}" y="${n2(o.y + o.size * 0.35)}" font-family="${FONTS[o.fam]}" font-size="${o.size}" font-weight="${o.w}"${o.op < 1 ? ` opacity="${o.op}"` : ''} fill="${o.f}" xml:space="preserve">${esc(o.s)}</text>`);
  }
  if (g) body.push('</g>');
  const bi = b.stroke ? b.sw / 2 : 0;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${b.w * k}" height="${b.h * k}" viewBox="0 0 ${b.w} ${b.h}"><clipPath id="clip"><rect width="${b.w}" height="${b.h}" rx="${b.rad}"/></clipPath><g clip-path="url(#clip)">${b.fill ? `<rect width="${b.w}" height="${b.h}" fill="${b.fill}"/>` : ''}
${body.join('\n')}
${b.stroke ? `<rect x="${bi}" y="${bi}" width="${b.w - b.sw}" height="${b.h - b.sw}" rx="${Math.max(0, b.rad - bi)}" fill="none" stroke="${b.stroke}" stroke-width="${b.sw}"/>` : ''}</g></svg>`;
}
