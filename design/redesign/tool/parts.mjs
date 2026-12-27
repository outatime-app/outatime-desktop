// Shared pieces: icons, logo, buttons, the alert, the popover, the toasts.
import { Board, pal, tw, arc, tf, wrap, elide, TONES } from './kit.mjs';
export { Board, pal, tw, arc, tf, wrap, elide, TONES };

Board.prototype.embed = function (sub, x, y, k = 1, o = {}) {
  this.r(x, y, sub.w * k, sub.h * k, sub.fill, { rad: (o.rad ?? sub.rad) * k });
  for (const i of sub.items) {
    const c = { ...i }; if (!c.g && this.grp) c.g = this.grp;
    if (c.t === 'p') { c.d = tf(c.d, k, x, y); c.sw *= k; } else { c.x = x + c.x * k; c.y = y + c.y * k; if (c.w && c.t !== 't') c.w *= k; if (c.h) c.h *= k; if (c.rad) c.rad *= k; if (c.sw) c.sw *= k; if (c.t === 't') { c.size *= k; c.tw *= k; } }
    this.items.push(c);
  }
  if (sub.stroke) this.r(x, y, sub.w * k, sub.h * k, null, { rad: (o.rad ?? sub.rad) * k, s: sub.stroke, sw: 1 });
  return this;
};

const circle = (x, y, r) => arc(x, y, r, 0, 360) + 'Z ';
export const ICONS = {
  calendar: 'M 5 6 L 19 6 L 19 20 L 5 20 Z M 5 10.5 L 19 10.5 M 9 3.5 L 9 7 M 15 3.5 L 15 7',
  bell: 'M 6 16.5 L 18 16.5 L 16.5 14 L 16.5 10 C 16.5 7.5 14.5 5.5 12 5.5 C 9.5 5.5 7.5 7.5 7.5 10 L 7.5 14 Z M 10.5 19.5 L 13.5 19.5 M 12 3.5 L 12 5',
  speaker: 'M 4 9.5 L 7.5 9.5 L 12 5.5 L 12 18.5 L 7.5 14.5 L 4 14.5 Z M 15.5 9 C 17 10.8 17 13.2 15.5 15 M 18 6.5 C 21 9.8 21 14.2 18 17.5',
  mute: 'M 4 9.5 L 7.5 9.5 L 12 5.5 L 12 18.5 L 7.5 14.5 L 4 14.5 Z M 15.5 9.5 L 20.5 14.5 M 20.5 9.5 L 15.5 14.5',
  moon: 'M 19.5 14.5 C 13.5 17 7.5 11 10 4.5 C 6 6 4 9.5 4.5 13 C 5.5 20 15.5 22 19.5 14.5 Z',
  keyboard: 'M 3 6.5 L 21 6.5 L 21 17.5 L 3 17.5 Z M 6.5 10 L 7 10 M 10 10 L 10.5 10 M 13.5 10 L 14 10 M 17 10 L 17.5 10 M 8 14 L 16 14',
  sliders: 'M 4 7 L 20 7 M 4 12 L 20 12 M 4 17 L 20 17 M 9 5 L 9 9 M 15 10 L 15 14 M 7.5 15 L 7.5 19',
  info: circle(12, 12, 9) + 'M 12 11 L 12 16.5 M 12 7.6 L 12 7.7',
  gear: circle(12, 12, 3) + Array.from({ length: 8 }, (_, i) => { const a = i * Math.PI / 4; return `M ${(12 + 6 * Math.cos(a)).toFixed(2)} ${(12 + 6 * Math.sin(a)).toFixed(2)} L ${(12 + 9 * Math.cos(a)).toFixed(2)} ${(12 + 9 * Math.sin(a)).toFixed(2)} `; }).join('') + circle(12, 12, 6),
  sync: arc(12, 12, 7.5, 300, 420) + 'M 18.8 4 L 18.6 8.4 L 14.4 7.8 ' + arc(12, 12, 7.5, 120, 240) + 'M 5.2 20 L 5.4 15.6 L 9.6 16.2',
  eye: 'M 2.5 12 C 6.5 5 17.5 5 21.5 12 C 17.5 19 6.5 19 2.5 12 Z ' + circle(12, 12, 2.8),
  eyeoff: 'M 2.5 12 C 6.5 5 17.5 5 21.5 12 C 17.5 19 6.5 19 2.5 12 Z ' + circle(12, 12, 2.8) + 'M 5 20 L 19 4',
  close: 'M 6 6 L 18 18 M 18 6 L 6 18', check: 'M 5 12.5 L 10 17.5 L 19.5 7', plus: 'M 12 5 L 12 19 M 5 12 L 19 12',
  left: 'M 14.5 6 L 8.5 12 L 14.5 18', right: 'M 9.5 6 L 15.5 12 L 9.5 18', down: 'M 6 9.5 L 12 15.5 L 18 9.5', up: 'M 6 14.5 L 12 8.5 L 18 14.5',
  search: circle(10.5, 10.5, 6) + 'M 15 15 L 20 20', alert: 'M 12 4 L 21 19.5 L 3 19.5 Z M 12 10 L 12 14 M 12 16.8 L 12 16.9',
  reset: arc(12, 12.5, 7.5, 300, 600) + 'M 5 3.5 L 5.4 8.6 L 10.2 8', shrink: 'M 10 4 L 10 10 L 4 10 M 14 20 L 14 14 L 20 14', link: 'M 5 12 L 19 12 M 13.5 6.5 L 19 12 L 13.5 17.5',
  play: 'M 8 5.5 L 19 12 L 8 18.5 Z', pause: 'M 9 6 L 9 18 M 15 6 L 15 18', cup: 'M 5 8 L 16 8 L 16 15 C 16 17 14.5 18.5 12.5 18.5 L 8.5 18.5 C 6.5 18.5 5 17 5 15 Z M 16 9.5 C 21 9 21 15 16 14.5 M 8.5 3.5 L 8.5 5.5 M 12.5 3.5 L 12.5 5.5',
  video: 'M 3 7 L 15 7 L 15 17 L 3 17 Z M 15 11 L 21 7.5 L 21 16.5 L 15 13 Z', monitor: 'M 3 5 L 21 5 L 21 16 L 3 16 Z M 12 16 L 12 20 M 8 20 L 16 20',
};
export const icon = (b, name, x, y, s, color, o = {}) => b.p(tf(ICONS[name], s / 24, x, y), { s: o.solid ? undefined : color, f: o.solid ? color : undefined, sw: o.sw ?? Math.max(1.3, s / 24 * 1.9), op: o.op });

/** Provider logos: the real assets in assets/logos are used by the app; these are stand-ins drawn with the same shape. */
export function prov(b, kind, x, y, s) {
  const k = s / 24;
  if (kind === 'microsoft') { const q = s / 2 - s * 0.04; b.r(x, y, q, q, '#F25022'); b.r(x + s - q, y, q, q, '#7FBA00'); b.r(x, y + s - q, q, q, '#00A4EF'); b.r(x + s - q, y + s - q, q, q, '#FFB900'); }
  else if (kind === 'ics') icon(b, 'calendar', x, y, s, '#B07A1C');
  else { const c = (a0, a1, f) => b.p(tf(arc(12, 12, 9, a0, a1), k, x, y), { s: f, sw: 4.6 * k }); c(-52, 45, '#EA4335'); c(232, 300, '#FBBC05'); c(136, 228, '#34A853'); c(90, 134, '#4285F4'); b.p(tf('M 12.5 12 L 21 12', k, x, y), { s: '#4285F4', sw: 4.2 * k }); }
}

/** The mark: a tick dial (the alert's own dial) with two forward chevrons. Three levels of detail by size. */
/** The logo on a pixel grid (16, 20, 24, 32): the same 12 ticks, first quarter faded, and double chevron, each on whole pixels. */
const PIX = {
  16: { v: [7, 1, 2, 2], t: [[10, 1], [11, 1], [10, 2], [11, 2]], c: [4, 5, 3, 2, 4] },
  20: { v: [9, 1, 2, 3], t: [[13, 2], [14, 2], [13, 3], [14, 3]], c: [5, 6, 4, 2, 4] },
  24: { v: [11, 2, 2, 3], t: [[16, 3], [17, 3], [16, 4], [17, 4], [15, 5], [16, 5]], c: [7, 8, 4, 2, 5] },
  32: { v: [15, 3, 2, 4], t: [[21, 4], [22, 4], [21, 5], [22, 5], [20, 6], [21, 6], [20, 7], [21, 7]], c: [9, 11, 5, 3, 6] },
}; // v: tick at 12 (x, y, w, h). t: tick at 1. c: chevrons (x, y, half height, width, distance)
export function pixMark(n) {
  const { v, t, c } = PIX[n], m = n - 1, top = []; for (let j = 0; j < v[3]; j++) for (let i = 0; i < v[2]; i++) top.push([v[0] + i, v[1] + j]);
  const right = (a) => a.map(([x, y]) => [m - y, x]), flipX = (a) => a.map(([x, y]) => [m - x, y]), flipY = (a) => a.map(([x, y]) => [x, m - y]), diag = (a) => a.map(([x, y]) => [m - y, m - x]);
  const one = t, two = diag(t), chev = []; for (let j = 0; j < 2 * c[2]; j++) { const o = Math.min(j, 2 * c[2] - 1 - j); for (const g of [0, c[4]]) for (let i = 0; i < c[3]; i++) chev.push([c[0] + o + g + i, c[1] + j]); }
  return { off: [...top, ...one, ...two], lit: [...right(top), ...flipY(two), ...flipY(one), ...flipY(top), ...flipX(flipY(one)), ...flipX(flipY(two)), ...flipX(right(top)), ...flipX(two), ...flipX(one)], chev };
}
const runs = (px) => { const s = new Set(px.map(([x, y]) => `${x},${y}`)), out = []; for (const [x, y] of px) if (!s.has(`${x - 1},${y}`)) { let w = 1; while (s.has(`${x + w},${y}`)) w++; out.push([x, y, w]); } return out; };
export function mark(b, x, y, s, o = {}) {
  const k = s / 64, bg = o.bg ?? '#3D4FC4', tick = o.tick ?? '#FFC233', chev = o.chev ?? '#FFFFFF';
  if (bg !== 'none') b.r(x, y, s, s, bg, { rad: 14 * k });
  if (o.level === 'small' || (!o.level && s <= 24)) {
    const n = o.grid ?? (s <= 17 ? 16 : s <= 21 ? 20 : 24), q = s / n;
    for (const [c, op, px] of [[chev, 0.45, 'off'], [tick, 1, 'lit'], [chev, 1, 'chev']]) { const d = runs(pixMark(n)[px]).map(([u, v, w]) => `M ${x + u * q} ${y + v * q} L ${x + (u + w) * q} ${y + v * q} L ${x + (u + w) * q} ${y + (v + 1) * q} L ${x + u * q} ${y + (v + 1) * q} Z`).join(' '); b.p(d, { f: c, op }); }
    return;
  }
  const n = (s >= 96 && o.level !== 'mid') || o.level === 'full' ? 24 : 12, lit = [], off = [];
  for (let i = 0; i < n; i++) { const a = i * 360 / n * Math.PI / 180, r0 = 17.5, r1 = 24.5, seg = `M ${32 + r0 * Math.sin(a)} ${32 - r0 * Math.cos(a)} L ${32 + r1 * Math.sin(a)} ${32 - r1 * Math.cos(a)} `; (i / n < 0.25 ? off : lit).push(seg); }
  const sw = (n === 24 ? 2.6 : 4.2) * k;
  b.p(tf(off.join(''), k, x, y), { s: chev, sw, op: 0.38 }); b.p(tf(lit.join(''), k, x, y), { s: tick, sw });
  b.p(tf('M 23.5 24.5 L 31 32 L 23.5 39.5 M 32.5 24.5 L 40 32 L 32.5 39.5', k, x, y), { s: chev, sw: 4 * k });
}
export const wordmark = (b, x, y, size, color, al = 'l') => b.t('OUTATIME', x, y, size, color, { f: 'r', al });

/** Tick dial. value 0..1 is what is left. */
export function dial(b, cx, cy, r, value, lit, big, small, o = {}) {
  const on = [], off = [], N = 60, gone = Math.round((1 - value) * N);
  for (let i = 0; i < N; i++) { const a = i * 6 * Math.PI / 180, r0 = r * 0.835, s = `M ${(cx + r0 * Math.sin(a)).toFixed(2)} ${(cy - r0 * Math.cos(a)).toFixed(2)} L ${(cx + r * Math.sin(a)).toFixed(2)} ${(cy - r * Math.cos(a)).toFixed(2)} `; (i < gone ? off : on).push(s); }
  if (off.length) b.p(off.join(''), { s: '#FFFFFF', sw: r / 27, op: 0.32 });
  if (on.length) b.p(on.join(''), { s: lit, sw: r / 27 });
  const lines = Array.isArray(big) ? big : [big], size = o.size ?? r / 2, y0 = cy - (small ? r * 0.08 : 0) - (lines.length - 1) * size * 0.5;
  lines.forEach((l, i) => b.t(l, cx, y0 + i * size, size, o.color ?? '#FFFFFF', { f: 'c', w: 600, al: 'c', fit: r * 1.55 }));
  if (small) b.t(small, cx, y0 + (lines.length - 1) * size + size * (o.sub ?? 0.72), r * 0.165, '#FFFFFF', { al: 'c', fit: r * 1.45 });
}

export const keycap = (b, s, xr, yc, P, o = {}) => { const w = Math.max(18, tw(s, 11, 600) + 10); b.r(xr - w, yc - 9, w, 18, o.f ?? P.bg, { rad: 5, s: o.s ?? P.off }); b.t(s, xr - w / 2, yc, 11, o.c ?? P.ink, { w: 600, al: 'c' }); return w; };

/** Row of buttons that share the width: each one its text plus the same slack, so long translations fit. */
export function share(labels, width, gap, size, pad = 12) {
  const nat = labels.map((l) => tw(l, size, 600) + pad * 2), slack = (width - gap * (labels.length - 1) - nat.reduce((a, c) => a + c, 0)) / labels.length;
  // Equal widths when the longest label allows it.
  const eq = (width - gap * (labels.length - 1)) / labels.length;
  return Math.max(...nat) <= eq ? { ws: labels.map(() => eq), slack } : { ws: nat.map((n) => n + slack), slack };
}

export const EN = { snooze: 'Snooze 1 min', postpone: 'Postpone', close: 'Close', dismiss: 'Dismiss', confirm: 'Confirm', join: 'Join Google Meet', tostart: 'to start', until: 'until', now: 'Starting now', started: 'Started', hint: 'Hold Alt and press the key shown on a button', again: 'Remind me again in', min: 'min', ago: ['3 min', 'ago'], waiting: '+2 waiting' };

/** The alert, 470x392. */
export function popup(d, o = {}) {
  const P = pal(d), L = { ...EN, ...o.L }, fin = !!o.final, m = !!o.masked;
  const b = new Board('', '', 470, 392, P.card, { rad: 12, stroke: d ? P.line : '#C9D0DC' });
  const head = fin ? P.fin : P.blue, tone = o.tone ?? TONES.work;
  b.g('header', () => {
    b.r(0, 0, 470, 226, head);
    if (!m) { b.r(0, 0, 8, 226, tone); b.r(8, 0, 2, 226, '#FFFFFF', { op: 0.85 }); }
    const x0 = 26, top = 30, right = 278;
    if (fin) { b.c(x0 + 9, top, 10, '#FFFFFF'); b.t('!', x0 + 9, top, 14, P.fin, { w: 700, al: 'c' }); const w = b.t(o.started ? L.started : L.now, x0 + 28, top, 16, '#FFFFFF', { w: 600 }); b.t(m ? 'Details hidden' : `${o.cal ?? 'Work'}, ${o.acc ?? 'matteo@example.com'}`, x0 + 38 + w, top, 13, '#FFFFFF', { w: 400, op: 0.9, max: right - (x0 + 38 + w) }); }
    else if (m) b.t('Details hidden', x0, top, 15, '#FFFFFF');
    else { prov2(b, o.prov ?? 'google', x0 - 1, top - 10); const nm = elide(o.cal ?? 'Work', 110, 15, 600); const w = b.t(nm, x0 + 28, top, 15, '#FFFFFF', { w: 600 }); if (o.acc !== '') b.t(o.acc ?? 'matteo@example.com', x0 + 28 + w + 10, top, 13, '#FFFFFF', { w: 400, op: 0.86, max: right - (x0 + 38 + w) }); }
    if (m) { b.t('Meeting', x0, 112, 44, '#FFFFFF', { f: 'c', w: 700 }); }
    else {
      const w = b.t(o.time ?? '2:45', x0 - 2, 90, 84, '#FFFFFF', { f: 'c', w: 700 });
      if (o.pm !== '') b.t(o.pm ?? 'PM', x0 + w + 6, 111, 22, '#FFFFFF', { f: 'c', w: 600 });
      const title = o.title ?? 'Product sync', sz = 26;
      b.t(title, x0, 158, sz, '#FFFFFF', { w: 700, max: 252 });
      b.t(o.sub ?? `${L.until} 4:30 PM, 1h 45m`, x0, 190, 14, '#FFFFFF', { w: 400, op: 0.92, max: 252 });
    }
    const lit = o.far ? '#FFFFFF' : P.yel;
    if (o.started) dial(b, 368, 108, 80, 0, lit, L.ago, null, { size: L.ago.some((s) => s.length > 9) ? 24 : 32 });
    else if (fin) dial(b, 368, 108, 80, o.left ?? 0.8, lit, o.clock ?? '24 s', L.tostart, { size: 48, sub: 0.62 });
    else dial(b, 368, 108, 80, o.left ?? 0.966, lit, o.clock ?? '1:56', L.tostart, { size: 40, color: o.far ? '#FFFFFF' : '#FFFFFF' });
    if (o.privacy) icon(b, m ? 'eyeoff' : 'eye', 436, 10, 22, '#FFFFFF');
    if (o.waiting) { const w = tw(L.waiting, 13, 700) + 22; b.r(446 - w, 197, w, 24, '#FFFFFF', { rad: 12 }); b.t(L.waiting, 446 - w / 2, 209, 13, fin ? P.fin : P.blue, { w: 700, al: 'c' }); }
  });
  const link = o.link !== false;
  const y1 = 238, W = 422, X = 24;
  if (link) b.g('join', () => {
    const jf = fin ? P.fin : P.join, jc = fin ? '#FFFFFF' : P.onjoin, label = m ? 'Join meeting' : L.join;
    b.r(X, y1, W, 48, jf, { rad: 8 });
    const w = tw(label, 17, 600), ic = m ? 0 : 30; const sx = 235 - (w + ic) / 2;
    if (ic) icon(b, 'video', sx, y1 + 13, 22, fin ? '#FFFFFF' : (d ? P.blue : P.yel), { solid: true });
    b.t(label, sx + ic, y1 + 24, 17, jc, { w: 600 });
    if (o.keys !== false) keycap(b, o.kj ?? 'Enter', X + W - 14, y1 + 24, P, { f: jf, s: jc, c: jc });
  });
  const defs = [];
  if (!fin && o.snooze !== false) defs.push(['snooze', L.snooze, o.keys === false ? null : 'S']);
  if (o.postpone !== false) defs.push(['postpone', L.postpone]);
  defs.push(['close', L.close, o.keys === false ? null : 'C'], ['dismiss', o.confirm ? L.confirm : L.dismiss]);
  const size = 14, y2 = link ? 298 : 238, rows = link ? [defs] : defs.length > 2 ? [defs.slice(0, defs.length - 2), defs.slice(-2)] : [defs], bh = link ? 40 : 48;
  let postX = X;
  b.g('buttons', () => rows.forEach((row, ri) => {
    const gap = 8, { ws, slack } = share(row.map((r) => r[1]), W, gap, size); if (slack < 0) (b.warn ??= []).push('buttons overflow ' + slack.toFixed(0) + ' ' + row.map((r) => r[1]));
    let x = X; const y = y2 + ri * (bh + 12);
    row.forEach(([id, label, key], i) => {
      const conf = id === 'dismiss' && o.confirm, hot = id === 'postpone' && o.menu;
      b.r(x, y, ws[i], bh, conf ? P.redbg : hot ? P.soft : null, { rad: 8, s: conf ? P.redbg : P.off });
      if (conf) { b.r(x + 8, y + bh - 7, (ws[i] - 16) * 0.62, 3, '#FFFFFF', { rad: 1.5 }); }
      b.t(label, x + ws[i] / 2, y + bh / 2 - (conf ? 2 : 0), size, conf ? '#FFFFFF' : id === 'dismiss' ? P.red : P.ink, { w: 600, al: 'c' });
      if (key) keycap(b, key, x + ws[i] - 6, y, P);
      if (id === 'postpone') postX = x;
      x += ws[i] + gap;
    });
  }));
  const hint = o.hint ?? L.hint; if (o.keys !== false && hint) { const ls = wrap(hint, 422, 12, 400); ls.forEach((l, i) => b.t(l, 235, 365 + (i - (ls.length - 1) / 2) * 15, 12, P.mute, { w: 400, al: 'c', fit: 430 })); }
  if (o.menu) b.g('postpone menu', () => {
    const ch = o.choices ?? [[10, '2:55 PM'], [5, '2:50 PM'], [2, '2:47 PM']], w = Math.max(210, tw(L.again, 13, 500) + 32), h = 34 + ch.length * 36 + 8, y = y2 - 8 - h;
    b.r(postX, y + 3, w, h, '#000000', { rad: 10, op: 0.18 }); b.r(postX, y, w, h, P.card, { rad: 10, s: P.off });
    b.t(L.again, postX + 16, y + 20, 13, P.mute);
    ch.forEach(([mm, t], i) => { const yy = y + 34 + i * 36; if (i === 1) b.r(postX + 6, yy, w - 12, 36, P.soft, { rad: 6 }); b.t(`${mm} ${L.min}`, postX + 16, yy + 18, 15, P.ink, { w: 600 }); b.t(t, postX + w - 16, yy + 18, 14, P.mute, { al: 'r' }); });
  });
  return b;
}
/** Provider logo on a white chip, so it reads on the blue and orange bands. */
export function prov2(b, kind, x, y) { b.r(x, y, 20, 20, '#FFFFFF', { rad: 5 }); prov(b, kind, x + 3.5, y + 3.5, 13); }
