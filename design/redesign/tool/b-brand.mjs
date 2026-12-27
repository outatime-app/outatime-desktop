import { pixMark, Board, pal, tw, icon, mark, wordmark, tf } from './parts.mjs';
export const BASE = { normal: '#3D4FC4', soon: '#FFC233', urgent: '#C24E00', joined: '#1E7A4C', grey: '#566275' };
const CREAM = '#FBFAF7', INK = '#0F1B2D';
export const STATES = ['base-normal', 'base-soon', 'base-urgent', 'now', 'joined', 'quiet', 'muted', 'privacy-normal', 'privacy-urgent', 'idle'];
/** Strokes of each character, like a calculator: a top, b/c right, d bottom, e/f left, g middle. */
export const SEG = { 0: 'abcdef', 1: 'bc', 2: 'abged', 3: 'abgcd', 4: 'fgbc', 5: 'afgcd', 6: 'afgedc', 7: 'abc', 8: 'abcdefg', 9: 'abcdfg', h: 'fegc', d: 'bcdeg' };
/** Character size by icon size and number of characters: width, height, stroke, gap. */
export const TRAY_FONT = { 16: { 2: [6, 10, 2, 1], 3: [4, 10, 1, 1] }, 20: { 2: [7, 12, 2, 2], 3: [5, 12, 2, 1] }, 24: { 2: [9, 14, 3, 2], 3: [6, 14, 2, 1] }, 32: { 2: [12, 20, 4, 2], 3: [8, 18, 3, 2] } };
/** What the icon says: minutes are a bare number, hours and days have their letter. */
export const trayText = (t) => t.replace(/m$/, '');
function glyph(c, w, h, s, o = {}) { // list of filled cells
  const px = new Set(), bar = (x, y, a, z) => { for (let j = 0; j < z; j++) for (let i = 0; i < a; i++) px.add(`${x + i},${y + j}`); }, sh = o.sh ?? s, m = Math.floor((h - sh) / 2);
  if (c === '<') { const n = Math.floor(h * 0.36); for (let k = -n; k <= n; k++) bar(Math.round(Math.abs(k) * (w - s) / n), Math.floor(h / 2) + k - (h % 2 ? 0 : 0), s, 1); return { px, w }; }
  if (c === '1') { const f = o.plain1 ? 0 : s === 1 ? 1 : 2; bar(f, 0, s, h); bar(0, s === 1 ? 1 : Math.ceil(s / 2), f, s); return { px, w: s + f }; }
  for (const q of SEG[c]) ({ a: () => bar(0, 0, w, sh), b: () => bar(w - s, 0, s, m + s), c: () => bar(w - s, m, s, h - m), d: () => bar(0, h - sh, w, sh), e: () => bar(0, m, s, h - m), f: () => bar(0, 0, s, m + s), g: () => bar(0, m, w, sh) })[q]();
  // Corners softened where two strokes meet, so 0, 8 and d do not look like boxes.
  if (s > 1) for (const [x, y, k] of [[0, 0, 'af'], [w - 1, 0, 'ab'], [0, h - 1, 'de'], [w - 1, h - 1, 'cd']]) if ([...k].every((z) => SEG[c].includes(z))) px.delete(`${x},${y}`);
  return { px, w };
}
/** Pixel-exact tray drawing: returns a size x size grid of colours (null = transparent). */
export function trayGrid(state, n, text) {
  const g = Array.from({ length: n }, () => Array(n).fill(null)), base = { 'base-normal': 'normal', 'base-soon': 'soon', 'base-urgent': 'urgent', now: 'urgent', joined: 'joined', quiet: 'grey', muted: 'grey', 'privacy-normal': 'normal', 'privacy-urgent': 'urgent', idle: 'normal' }[state], bg = BASE[base], fg = base === 'soon' ? INK : CREAM;
  const cut = { 16: [2, 1], 20: [3, 1, 1], 24: [2, 1], 32: [4, 2, 1, 1] }[n];
  for (let y = 0; y < n; y++) { const e = cut[Math.min(y, n - 1 - y)] ?? 0; for (let x = e; x < n - e; x++) g[y][x] = bg; }
  const set = (x, y, c) => { x = Math.round(x); y = Math.round(y); if (g[y]?.[x]) g[y][x] = c; }, rect = (x, y, w, h, c) => { for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) set(x + i, y + j, c); };
  const mix = (a, b2, t) => '#' + [1, 3, 5].map((i) => Math.round(parseInt(a.slice(i, i + 2), 16) * (1 - t) + parseInt(b2.slice(i, i + 2), 16) * t).toString(16).padStart(2, '0')).join('');
  const box = [1, 1, n - 2, n - 2], bw = box[2] - box[0] + 1, bh = box[3] - box[1] + 1, cx = (box[0] + box[2]) / 2, cy = (box[1] + box[3]) / 2;
  if (text) { const T = [...trayText(text)], tiny = n === 16 && T.length > 2, bold = tiny && T[0] === '1', [w, h, s, gap] = bold ? [5, 10, 2, 1] : TRAY_FONT[n][T.length > 2 ? 3 : 2], gs = T.map((c, i) => glyph(c, w, h, s, bold ? { plain1: i === 0 } : tiny ? { sh: 2 } : {})), W = gs.reduce((a, q) => a + q.w, 0) + gap * (gs.length - 1); let x = Math.round((n - W) / 2); const y = Math.round((n - h) / 2); for (const q of gs) { for (const p of q.px) { const [i, j] = p.split(',').map(Number); set(x + i, y + j, fg); } x += q.w + gap; } }
  if (state === 'now') { const [w, h, gap, dot] = { 16: [4, 6, 1, 3], 20: [4, 8, 2, 4], 24: [4, 10, 2, 4], 32: [6, 13, 3, 6] }[n], x = (n - w) / 2, y = Math.floor((n - h - gap - dot) / 2); rect(x, y, w, h, fg); rect(x, y + h + gap, w, dot, fg); }
  const disc = (px, py, r, c) => { for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) if ((x - px) ** 2 + (y - py) ** 2 <= r * r) set(x, y, c); };
  if (state === 'joined') { const s = n / 13, pts = [[-3.2, 0.2], [-1, 2.4], [3.4, -2.2]]; for (let k = 0; k < 2; k++) for (let t = 0; t <= 1; t += 0.02) { const x = cx + s * (pts[k][0] + (pts[k + 1][0] - pts[k][0]) * t), y = cy + s * (pts[k][1] + (pts[k + 1][1] - pts[k][1]) * t); const w = n >= 24 ? (n === 32 ? 4 : 3) : 2; rect(Math.round(x - w / 2 + 0.25), Math.round(y - w / 2 + 0.25), w, w, fg); } }
  if (state === 'quiet') { const q = n * 0.38, mx = n / 2 - 0.5 + n * 0.03, my = n / 2 - 0.5; disc(mx, my, q, fg); disc(mx + q * 0.55, my - q * 0.4, q * 0.82, bg); }
  if (state === 'muted') { const w = Math.max(2, Math.round(n / 8)), h = Math.round(bh * 0.72), t = Math.round(cy - h / 2 + 0.5), gap = Math.max(2, Math.round(n / 8)); const x = Math.floor((n - 2 * w - gap) / 2); rect(x, t, w, h, fg); rect(x + w + gap, t, w, h, fg); }
  if (state.startsWith('privacy')) { const rx = bw * 0.46, ry = bh * 0.3; for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) { const dx = Math.abs(x - cx) / rx, dy = Math.abs(y - cy) / ry; if (dy + dx * dx <= 1) set(x, y, fg); } disc(cx, cy, Math.max(1.1, bh * 0.15), bg); const w = n >= 32 ? 2 : 1; for (let t = -1; t <= 1; t += 0.01) { const x = cx + t * bh * 0.43, y = cy - t * bh * 0.43; rect(Math.round(x) - w, Math.round(y), w, 1, bg); rect(Math.round(x), Math.round(y), w, 1, fg); rect(Math.round(x) + w, Math.round(y), w, 1, bg); } }
  if (state === 'idle') { const q = pixMark(n); q.off.forEach(([x, y]) => set(x, y, mix(bg, '#FFFFFF', 0.45))); q.lit.forEach(([x, y]) => set(x, y, '#FFC233')); q.chev.forEach(([x, y]) => set(x, y, CREAM)); }
  return g;
}
export function trayIcon(b, state, n, x, y, k = 1, text) { const g = trayGrid(state, n, text); const old = b.grp; b.grp = `tray ${state} ${n}${text ? ' ' + text : ''}`; const by = {}; for (let j = 0; j < n; j++) for (let i = 0; i < n;) { const c = g[j][i]; let e = i + 1; while (e < n && g[j][e] === c) e++; if (c) (by[c] ??= []).push([i, j, e - i]); i = e; } for (const [c, rs] of Object.entries(by)) b.p(rs.map(([i, j, w]) => `M ${x + i * k} ${y + j * k} L ${x + (i + w) * k} ${y + j * k} L ${x + (i + w) * k} ${y + (j + 1) * k} L ${x + i * k} ${y + (j + 1) * k} Z`).join(' '), { f: c }); b.grp = old; }
/** A Windows light taskbar needs no other set: every icon has its own solid background. */
/** Menu of the tray icon, drawn by the app. */
export function trayMenu(b, P, d, x, y, o = {}) {
  const w = 296; b.g('tray menu', () => { b.r(x, y, w, 308, P.card, { rad: 12, s: d ? P.off : P.line }); b.r(x, y, w, 50, '#3D4FC4', { rad: 12 }); b.r(x, y + 30, w, 20, '#3D4FC4'); mark(b, x + 14, y + 13, 24, { level: 'small', bg: '#0F1B2D' }); wordmark(b, x + 48, y + 25, 19, '#FFFFFF'); });
  let yy = y + 58; const rows = [['calendar', 'Show schedule', { k: 'Ctrl + Alt + O' }], ['gear', 'Settings', { k: 'Ctrl + Alt + Shift + O' }], null, ['mute', 'Mute alerts for 1 hour', { sw: !!o.mute, sub: o.mute ? 'until 3:45 PM' : '' }], ['eyeoff', 'Privacy mode', { sw: !!o.priv }], null, ['close', 'Quit OUTATIME', {}]]; let i = 0;
  for (const r of rows) { if (!r) { b.r(x + 14, yy + 5, w - 28, 1, P.line); yy += 11; continue; } const [ic, t, q] = r, h = 44, cy = yy + h / 2;
    b.g(t, () => { if (o.hot === i) b.r(x + 6, yy, w - 12, h, P.soft, { rad: 8 }); if (o.focus === i) b.r(x + 6, yy, w - 12, h, P.soft, { rad: 8, s: P.link, sw: 2 });
      icon(b, ic, x + 16, cy - 9, 18, P.mute); b.t(t, x + 46, q.sub ? cy - 8 : cy, 15, P.ink, { w: 600 }); if (q.sub) b.t(q.sub, x + 46, cy + 10, 12.5, P.mute, { w: 400 });
      if (q.k) b.t(q.k, x + w - 16, cy, 12, P.mute, { w: 400, al: 'r' });
      if (q.sw != null) { b.r(x + w - 54, cy - 11, 38, 22, q.sw ? P.blue : P.off, { rad: 11 }); b.c(x + w - (q.sw ? 27 : 43), cy, 8, '#FFFFFF'); } }); yy += h; i++; }
}
/** Card shown when the pointer rests on the tray icon. */
export function trayCard(b, P, d, x, y, o) {
  const st = o.st ?? [], w = 296, h = 64 + (st.length ? 16 + st.length * 22 : 0), bg = BASE[{ soon: 'soon', urgent: 'urgent', joined: 'joined', grey: 'grey' }[o.tone] ?? 'normal'], fg = o.tone === 'soon' ? INK : '#FFFFFF';
  b.g('hover card', () => { b.r(x, y, w, h, P.card, { rad: 10, s: d ? P.off : P.line }); b.r(x + 8, y + 8, 48, 48, bg, { rad: 8 });
    if (o.logo) mark(b, x + 8, y + 8, 48); else if (o.ic) icon(b, o.ic, x + 20, y + 20, 24, fg, { sw: 2.4 }); else b.t(o.cd, x + 32, y + 32, 25, fg, { f: 'c', w: 700, al: 'c' });
    if (o.logo) wordmark(b, x + 68, y + 23, 18, P.ink); else b.t(o.title, x + 68, y + 23, 16, P.ink, { w: 700, max: w - 82 }); b.t(o.when, x + 68, y + 43, 14, o.tone === 'urgent' ? P.orange : P.mute, { w: o.tone === 'urgent' ? 600 : 400 });
    if (st.length) b.r(x + 10, y + 64, w - 20, 1, P.line); st.forEach(([ic, t, bad], i) => { icon(b, ic, x + 24, y + 74 + i * 22, 16, bad ? P.orange : P.mute); b.t(t, x + 68, y + 82 + i * 22, 13, bad ? P.orange : P.ink, { w: bad ? 600 : 400 }); }); });
}
export function brandBoards() {
  const out = [], L = pal(false), mk = (n, w, h, f = '#FFFFFF') => { const b = new Board('R5 Brand', n, w, h, f); out.push(b); return b; };
  let b = mk('01 Logo', 1100, 560); mark(b, 60, 60, 256); wordmark(b, 60, 390, 84, L.ink); b.t('The dial of the alert, one quarter already gone, and two chevrons that point ahead.', 60, 470, 17, L.mute, { w: 400 });
  let x = 480; for (const s of [128, 64, 48, 32, 24, 16]) { mark(b, x, 60, s); b.t(s, x + s / 2, 60 + s + 18, 13, L.mute, { w: 400, al: 'c' }); x += s + 28; }
  b.r(480, 250, 270, 110, '#0C111D', { rad: 12 }); mark(b, 500, 273, 64); wordmark(b, 580, 305, 34, '#FFFFFF'); b.r(770, 250, 270, 110, '#3D4FC4', { rad: 12 }); mark(b, 790, 273, 64, { bg: '#0F1B2D' }); wordmark(b, 870, 305, 34, '#FFFFFF');
  b = mk('02 Logo, small sizes', 1100, 420); b.t('Every size keeps the dial with its missing quarter and the two chevrons. Up to 24 px the drawing sits on whole pixels.', 40, 40, 16, L.mute, { w: 400 });
  { let q = 40; for (const [n, k] of [[16, 11], [20, 9], [24, 8], [32, 6], [48, 4]]) { mark(b, q, 80, n * k, n < 32 ? { level: 'small', grid: n } : { level: 'mid' }); b.t(`${n} px`, q, 300, 17, L.ink, { w: 700 }); mark(b, q, 330, n); b.r(q + 60, 322, 64, 64, '#1F2430', { rad: 8 }); mark(b, q + 60 + (64 - n) / 2, 322 + (64 - n) / 2, n); q += 212; } }
  b = mk('03 Tray icons', 1330, 890, '#1F2430'); STATES.forEach((s, i) => { b.t(s, 80 + i * 124 + 48, 30, 13, '#C6CCDA', { al: 'c' }); [16, 20, 24, 32].forEach((n, j) => { const k = 3, y = 60 + [0, 64, 140, 228][j]; if (!i) b.t(n + ' px', 20, y + n * 1.5, 13, '#C6CCDA'); trayIcon(b, s, n, 80 + i * 124, y, k); }); });
  b.t('With the time left', 20, 412, 15, '#FFFFFF', { w: 600 }); [['base-normal', '3d'], ['base-normal', '23h'], ['base-normal', '12h'], ['base-normal', '2h'], ['base-normal', '45m'], ['base-normal', '11m'], ['base-soon', '9m'], ['base-soon', '6m'], ['base-urgent', '2m'], ['base-urgent', '<1m']].forEach(([s, t], i) => { b.t(t, 80 + i * 124 + 48, 440, 13, '#C6CCDA', { al: 'c' }); [16, 20, 24, 32].forEach((n, j) => trayIcon(b, s, n, 80 + i * 124, 460 + [0, 64, 140, 228][j], 3, t)); });
  b.r(0, 820, 665, 70, '#101318'); b.r(665, 820, 665, 70, '#EEF1F6'); STATES.forEach((s, i) => { const t = { 'base-normal': '45m', 'base-soon': '9m', 'base-urgent': '1m' }[s]; trayIcon(b, s, 16, 60 + i * 56, 847, 1, t); trayIcon(b, s, 16, 725 + i * 56, 847, 1, t); });
  for (const d of [false, true]) { const P = pal(d), n = d ? 'dark' : 'light';
    b = mk(`04 Tray menu · ${n}`, 1010, 400, P.bg);
    [['Open', {}], ['Pointer on a row, both switches on', { hot: 1, mute: true, priv: true }], ['With the keyboard', { focus: 2 }]].forEach(([t, o], i) => { const x = 30 + i * 326; b.t(t, x, 26, 14, P.mute, { w: 600 }); trayMenu(b, P, d, x, 48, o); });
    b = mk(`06 Tray hover card · ${n}`, 1010, 640, P.bg);
    const S = [['Later', { cd: '2h', title: 'Product sync', when: 'in 2h 10m' }], ['Within 10 minutes', { cd: '9m', tone: 'soon', title: 'Product sync', when: 'in 9m' }], ['Within 2 minutes', { cd: '<1m', tone: 'urgent', title: 'Product sync', when: 'in 45 s' }],
      ['Started, no answer yet', { cd: '!', tone: 'urgent', title: 'Product sync', when: 'started 3m ago' }], ['Joined', { ic: 'check', tone: 'joined', title: 'Product sync', when: 'in progress' }], ['Nothing coming up', { logo: true, title: 'OUTATIME', when: 'Nothing scheduled.' }],
      ['Alerts muted', { ic: 'pause', tone: 'grey', title: 'Product sync', when: 'in 45m', st: [['pause', 'Alerts muted']] }], ['Quiet hours', { ic: 'moon', tone: 'grey', title: 'Product sync', when: 'in 14h', st: [['moon', 'Quiet hours until 08:00']] }], ['Sync problem', { cd: '45m', title: 'Product sync', when: 'in 45m', st: [['alert', 'Last sync 2h ago', true]] }],
      ['Privacy mode', { ic: 'eyeoff', title: 'Next event', when: 'in 45m' }], ['Muted and sign-in needed', { ic: 'pause', tone: 'grey', title: 'Product sync', when: 'in 45m', st: [['pause', 'Alerts muted'], ['alert', 'Sign-in needed: open Settings', true]] }], ['Long title', { cd: '3d', title: 'Quarterly planning with the whole product and design team', when: 'in 3d 2h' }]];
    S.forEach(([t, o], i) => { const x = 30 + (i % 3) * 326, y = 26 + Math.floor(i / 3) * 154; b.t(t, x, y, 14, P.mute, { w: 600 }); trayCard(b, P, d, x, y + 18, o); }); }
  for (const d of [false, true]) { const P = pal(d); b = mk(`05 Title bar and sign-in page · ${d ? 'dark' : 'light'}`, 880, 420, P.bg); b.r(0, 0, 880, 32, d ? '#0C111D' : '#3D4FC4'); mark(b, 10, 8, 16, { level: 'small', bg: d ? undefined : '#0F1B2D' }); b.t('OUTATIME - Never late again', 34, 16, 12.5, '#FFFFFF', { w: 400 }); icon(b, 'close', 848, 8, 16, '#FFFFFF');
    b.r(250, 90, 380, 270, P.card, { rad: 14, s: P.line }); mark(b, 408, 118, 64); b.t('Signed in to OUTATIME', 440, 214, 24, P.ink, { w: 700, al: 'c' }); b.t('You can close this tab.', 440, 248, 16, P.mute, { w: 400, al: 'c' }); icon(b, 'check', 424, 282, 32, P.green, { sw: 3 }); }
  return out;
}
export function componentBoards() {
  const out = []; for (const d of [false, true]) {
    const P = pal(d), b = new Board('R6 Components', `01 Components · ${d ? 'dark' : 'light'}`, 1180, 900, P.card); out.push(b); let y = 40; const H = (t) => { b.t(t, 40, y, 18, P.ink, { w: 700 }); y += 28; }, cap = (t, x, yy) => b.t(t, x, yy, 12, P.mute, { w: 400 });
    H('Colors'); [['bg', P.bg], ['side / card', P.card], ['soft', P.soft], ['line', P.line], ['off', P.off], ['ink', P.ink], ['mute', P.mute], ['blue', P.blue], ['link', P.link], ['yellow', P.yel], ['final', P.fin], ['danger text', P.red], ['danger fill', P.redbg], ['success', P.green], ['live', P.orange]].forEach(([n, c], i) => { const x = 40 + i * 74; b.r(x, y, 62, 48, c, { rad: 8, s: P.off }); cap(n, x, y + 62); cap(c.toLowerCase(), x, y + 77); }); y += 112;
    H('Type'); b.t('2:45', 40, y + 24, 84, P.ink, { f: 'c', w: 700 }); cap('Barlow Condensed 700, 84: start time', 40, y + 76); b.t('Product sync', 240, y + 20, 26, P.ink, { w: 700 }); cap('Barlow 700, 26: event', 240, y + 76); b.t('Section title', 440, y + 20, 19, P.ink, { w: 700 }); cap('Barlow 700, 19', 440, y + 76); b.t('Setting name', 600, y + 20, 15, P.ink, { w: 600 }); cap('Barlow 600, 15', 600, y + 76); b.t('Explanation under a setting', 740, y + 20, 13, P.mute, { w: 400 }); cap('Barlow 400, 13', 740, y + 76); wordmark(b, 940, y + 20, 34, P.ink); cap('Racing Sans One: only the wordmark', 940, y + 76); y += 116;
    H('Buttons: normal, hover, pressed, focus, disabled'); const kinds = [['Primary', P.blue, '#FFFFFF'], ['Join', P.join, P.onjoin], ['Outline', null, P.ink], ['Danger', null, P.red], ['Support', P.yel, '#0F1B2D']];
    kinds.forEach(([n, f, c], r) => { cap(n, 40, y + 20 + r * 52); [0, 1, 2, 3, 4].forEach((s, i) => { const x = 140 + i * 160, yy = y + r * 52; if (s === 3) b.r(x - 4, yy - 4, 148, 48, null, { rad: 11, s: P.link, sw: 2 }); b.r(x, yy, 140, 40, f ?? (s === 1 ? P.soft : s === 2 ? P.line : null), { rad: 8, s: f ? undefined : P.off, op: s === 4 ? 0.4 : 1 }); if (f && (s === 1 || s === 2)) b.r(x, yy, 140, 40, f === '#EEF1F7' || f === P.yel ? '#000000' : '#FFFFFF', { rad: 8, op: s === 1 ? 0.12 : 0.22 }); b.t(n, x + 70, yy + 20, 14, c, { w: 600, al: 'c', op: s === 4 ? 0.4 : 1 }); }); }); y += 280;
    H('Controls'); const tog = (x, on, foc, op = 1) => { if (foc) b.r(x - 4, y - 4, 52, 32, null, { rad: 16, s: P.link, sw: 2 }); b.r(x, y, 44, 24, on ? P.blue : P.off, { rad: 12, op }); b.c(on ? x + 32 : x + 12, y + 12, 9, '#FFFFFF', { op }); }; tog(40, true); tog(100, false); tog(160, true, true); tog(220, true, false, 0.45); b.r(300, y - 6, 270, 36, P.soft, { rad: 8 }); b.r(303, y - 3, 88, 30, P.blue, { rad: 6 }); b.r(394, y - 3, 86, 30, P.line, { rad: 6 }); ['Selected', 'Hover', 'Normal'].forEach((t, i) => b.t(t, 347 + i * 90, y + 12, 14, i ? P.ink : '#FFFFFF', { w: 600, al: 'c' })); b.r(600, y - 7, 200, 38, P.soft, { rad: 8, s: P.link, sw: 2 }); b.t('Field with focus', 612, y + 12, 14, P.ink); b.r(820, y - 7, 200, 38, P.soft, { rad: 8, s: P.red, sw: 2 }); b.t('Field with an error', 832, y + 12, 14, P.ink); y += 66;
    H('Icons, 24 px grid, 1.9 px line'); ['calendar', 'bell', 'speaker', 'mute', 'moon', 'keyboard', 'sliders', 'info', 'gear', 'sync', 'eye', 'eyeoff', 'close', 'check', 'plus', 'left', 'right', 'down', 'up', 'search', 'alert', 'reset', 'shrink', 'cup', 'video', 'monitor', 'play'].forEach((n, i) => icon(b, n, 40 + i * 41, y, 24, P.ink));
  } return out;
}
