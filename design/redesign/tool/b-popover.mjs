import { Board, pal, tw, icon, prov, elide, wrap, TONES } from './parts.mjs';
const E1 = { start: '5:00', pm: 'PM', end: '5:45', title: 'Weekly planning', cal: 'Team calendar', dur: '45m', prov: 'microsoft', tone: TONES.team, link: 'Teams' };
const E2 = { start: '6:15', pm: 'PM', end: '7:00', title: 'Dentist', cal: 'Personal', dur: '45m', prov: 'google', tone: TONES.personal };
const E3 = { start: 'All day', title: 'Office party', cal: 'Office', prov: 'ics', tone: TONES.office };
const NEXT = { start: '2:45', pm: 'PM', end: '4:30 PM', dur: '1h 45m', title: 'Product sync', cal: 'Work', prov: 'google', tone: TONES.work, link: 'Google Meet', in: 'in 1h 12m' };

function details(b, P, x, y, w, o) { // returns the new y
  const cap = (s) => { b.t(s, x, y + 7, 12, o.on ? '#FFFFFF' : P.mute, { op: o.on ? 0.8 : 1 }); y += 20; }, ink = o.on ? '#FFFFFF' : P.ink, lk = o.on ? '#FFFFFF' : P.link;
  cap('Where'); b.t('Room 4, second floor', x, y + 7, 14, ink, { w: 400 }); y += 26;
  cap('Organizer'); b.t('Anna Rossi', x, y + 7, 14, ink, { w: 400 }); y += 26;
  cap('Notes'); y = b.para('Agenda: numbers of the month, open points, next steps. Bring the updated list.', x, y + 7, 14, ink, w, { lh: 19 }) + 1;
  cap('Guests');
  const gs = [['Luca Bianchi', 'yes', o.on ? '#8FE3B4' : P.green], ['Sara Conti', 'maybe', P.yel], ['Marco Neri', 'no', o.on ? '#FFB3AB' : P.red], ['Giulia Costa', '', o.on ? '#A9B2E6' : P.off]];
  gs.forEach(([n, s, c], i) => { const cx = x + (i % 2) * (w / 2), cy = y + 8 + Math.floor(i / 2) * 22; b.c(cx + 4, cy, 4, c); const nw = b.t(n, cx + 14, cy, 13, ink, { w: 400 }); if (s) b.t(s, cx + 20 + nw, cy, 12, o.on ? '#FFFFFF' : P.mute, { w: 400, op: o.on ? 0.8 : 1 }); });
  y += 46; b.t('+3 more', x, y + 6, 12, o.on ? '#FFFFFF' : P.mute); y += 24;
  b.t('Open in calendar ↗', x, y + 6, 13, lk, { w: 600 });
  if (o.join) b.t(o.join, x + w, y + 6, 13, lk, { w: 600, al: 'r' });
  return y + 24;
}
const iconBtn = (b, P, x, y, s, name, o = {}) => { b.r(x, y, s, s, o.hot ? P.soft : null, { rad: 8, s: o.flat ? undefined : P.off, op: o.op }); icon(b, name, x + (s - 18) / 2, y + (s - 18) / 2, 18, o.c ?? P.ink, { op: o.op }); };

export function popover(d, o = {}) {
  const P = pal(d), W = o.w ?? 410, H = o.h ?? 600, b = new Board('', '', W, H, P.card, { rad: 12, stroke: d ? P.line : '#C9D0DC' });
  const m = !!o.masked, X = 20, R = W - 20;
  b.g('day', () => {
    if (o.titleHot) b.r(12, 10, 180, 64, P.soft, { rad: 8 });
    const w = b.t(o.day ?? 'Today', X, 33, 30, P.ink, { f: 'b', w: 700 }); icon(b, o.picker ? 'up' : 'down', X + w + 6, 25, 18, P.mute);
    b.t(o.sub ?? 'Thu 10 Dec', X, 60, 14, P.mute, { w: 400 });
    iconBtn(b, P, R - 36, 24, 36, 'right'); let x = R - 76; iconBtn(b, P, x, 24, 36, 'left');
    if (o.today) { const t = tw('Today', 14, 600) + 42; x -= t + 8; b.r(x, 24, t, 36, null, { rad: 8, s: P.off }); b.t('Today', x + 12, 42, 14, P.ink, { w: 600 }); b.r(x + t - 26, 33, 18, 18, P.bg, { rad: 5, s: P.off }); b.t('T', x + t - 17, 42, 11, P.ink, { w: 600, al: 'c' }); }
  });
  let y = 84; const foot = H - 58 - (o.update ? 42 : 0);
  if (o.picker) y = picker(b, P, X, y, R - X);
  if (!o.picker && o.next !== false) b.g('next', () => {
    const n = { ...NEXT, ...o.nx }, live = o.live, y0 = y, exp = o.exp; const h = exp ? 190 + 278 : n.link === '' ? 144 : 190;
    b.r(0, y0, W, h, P.blue); if (!m) { b.r(0, y0, 6, h, n.tone); b.r(6, y0, 2, h, '#FFFFFF', { op: 0.85 }); }
    if (m) b.t('Next event', X, y0 + 50, 26, '#FFFFFF', { w: 700 });
    else {
      const w = b.t(n.start, X - 1, y0 + 42, 58, '#FFFFFF', { f: 'c', w: 700 }); b.t(`– ${n.end}`, X + w + 8, y0 + 55, 18, '#FFFFFF', { f: 'c', w: 600 });
      b.t(n.title, X, y0 + 88, 22, '#FFFFFF', { w: 700, max: R - X });
      b.r(X, y0 + 107, 18, 18, '#FFFFFF', { rad: 4 }); prov(b, n.prov, X + 3, y0 + 110, 12); b.t(`${n.cal}, ${n.dur}`, X + 26, y0 + 116, 13, '#FFFFFF', { w: 400 });
      const dt = exp ? 'Hide details' : 'Details', dw = tw(dt, 13, 600); b.t(dt, R - 20, y0 + 116, 13, '#FFFFFF', { w: 600, al: 'r' }); icon(b, exp ? 'up' : 'down', R - 16, y0 + 108, 16, '#FFFFFF');
    }
    b.t(live ? 'started 25m ago' : n.in, R, y0 + 42, 17, live ? P.yel : '#FFFFFF', { w: 600, al: 'r' });
    let yy = y0 + 138; if (exp) yy = details(b, P, X, yy + 4, R - X, { on: true });
    if (n.link !== '') { b.r(X, yy, R - X, 38, '#FFFFFF', { rad: 8 }); const s = m ? 'Join meeting' : `Join ${n.link}`, tws = tw(s, 15, 600), ic = m ? 0 : 26, sx = W / 2 - (tws + ic) / 2; if (ic) icon(b, 'video', sx, yy + 9, 20, P.blue, { solid: true }); b.t(s, sx + ic, yy + 19, 15, '#0F1B2D', { w: 600 }); }
    if (live) { b.r(0, y0 + h - 4, W, 4, '#FFFFFF', { op: 0.25 }); b.r(0, y0 + h - 4, W * 0.24, 4, P.yel); }
    y += h;
  });
  const evs = o.events ?? [E1, E2];
  if (!o.picker && evs.length) b.g('events', () => {
    b.t(o.next === false ? 'Schedule' : 'Later today', X, y + 22, 13, P.mute, { w: 600 }); y += 38;
    evs.forEach((e, i) => {
      if (y + 64 > foot + 60) return; const open = o.open === i, live = e.live;
      if (o.hover === i || open) b.r(8, y, W - 16, 64, P.soft, { rad: 8 });
      b.r(0, y + 8, 6, 48, e.tone, { rad: 0 });
      if (e.start === 'All day') b.t('All day', X, y + 32, 15, P.ink, { w: 600 });
      else { const w = b.t(e.start, X, y + 24, 28, P.ink, { f: 'c', w: 700 }); if (e.pm) b.t(e.pm, X + w + 4, y + 29, 13, P.mute, { f: 'c', w: 600 }); b.t(`to ${e.end}`, X, y + 48, 12, P.mute, { w: 400 }); }
      const tx = 104; b.t(m ? 'Meeting' : e.title, tx, y + (m ? 32 : 22), 16, P.ink, { w: 600, max: R - tx - (e.link ? 86 : 26) });
      if (!m) { prov(b, e.prov, tx, y + 38, 13); b.t(e.dur ? `${e.cal}, ${e.dur}` : e.cal, tx + 20, y + 45, 13, P.mute, { w: 400 }); icon(b, open ? 'up' : 'down', R - 18, y + 23, 18, P.mute); if (e.link) { const w = tw(e.link, 12, 600) + 16; b.r(R - 26 - w, y + 21, w, 22, P.soft, { rad: 6, s: open ? P.off : undefined }); b.t(e.link, R - 26 - w / 2, y + 32, 12, P.ink, { w: 600, al: 'c' }); } }
      if (live) { b.r(tx, y + 58, R - tx, 3, P.line, { rad: 1.5 }); b.r(tx, y + 58, (R - tx) * 0.6, 3, P.orange, { rad: 1.5 }); }
      y += 64; if (open) { y = details(b, P, tx, y + 8, R - tx, { join: 'Join Teams' }); }
      if (i < evs.length - 1 && !open) b.r(X, y, R - X, 1, P.line); y += 1;
    });
  });
  if (!o.picker && !evs.length && o.next === false) b.g('empty', () => {
    b.c(W / 2, 230, 30, P.soft); icon(b, 'check', W / 2 - 16, 214, 32, P.green, { sw: 3 }); b.t('Nothing scheduled.', W / 2, 286, 18, P.ink, { w: 600, al: 'c' });
    if (o.later) { const s = 'Next: Mon 14 Dec', w = tw(s, 14, 600) + 48; b.r(W / 2 - w / 2, 312, w, 40, null, { rad: 8, s: P.off }); b.t(s, W / 2 - w / 2 + 14, 332, 14, P.ink, { w: 600 }); icon(b, 'right', W / 2 + w / 2 - 28, 323, 18, P.ink); }
  });
  if (o.scroll) b.r(W - 6, 300, 4, 120, P.off, { rad: 2 });
  b.g('footer', () => {
    b.r(1, foot, W - 2, H - foot - 1, P.card); b.r(0, foot, W, 1, P.line);
    if (o.update) { b.r(12, foot + 8, W - 24, 34, P.yel, { rad: 8 }); b.t('Version 0.2.0 is available', 24, foot + 25, 13, '#0F1B2D', { w: 600 }); b.t('Update', R - 4, foot + 25, 13, '#0F1B2D', { w: 700, al: 'r' }); }
    const y0 = H - 58, bad = o.problem, q = o.quiet !== ''; if (q) b.t(o.quiet ?? 'Quiet hours  19:00 – 08:00', X, y0 + 20, 13, P.mute, { w: 400 });
    icon(b, 'sync', X - 1, y0 + (q ? 31 : 22), 14, bad ? P.red : P.mute); b.t(bad ? 'Sync problem, click to retry' : 'Updated 2m ago', X + 18, y0 + (q ? 38 : 29), 12, bad ? P.red : P.mute, { w: bad ? 600 : 400 });
    let x = R - 34; const put = (n, c) => { iconBtn(b, P, x, y0 + 12, 34, n, { flat: true, c, hot: o.tip === n }); if (o.tip === n) { const s = { shrink: 'Reset size', gear: 'Settings', eye: 'Hide event details', eyeoff: 'Show event details' }[n], w = tw(s, 12, 500) + 18, tx = Math.min(R - w + 8, x + 17 - w / 2); b.r(tx, y0 - 20, w, 26, P.d ? '#EEF1F7' : '#0F1B2D', { rad: 6 }); b.t(s, tx + w / 2, y0 - 7, 12, P.d ? '#0F1B2D' : '#FFFFFF', { al: 'c' }); } x -= 38; };
    put('gear'); if (o.privacy) put(m ? 'eyeoff' : 'eye'); if (o.w) put('shrink');
  });
  return b;
}
function picker(b, P, X, y, w) {
  b.g('month', () => {
    b.r(0, y, b.w, 1, P.line); y += 14;
    iconBtn(b, P, X, y, 32, 'left', { op: 0.3 }); b.t('December 2026', X + w / 2, y + 16, 17, P.ink, { w: 700, al: 'c' }); iconBtn(b, P, X + w - 32, y, 32, 'right'); y += 48;
    const cw = (w - 26) / 7; ['M', 'T', 'W', 'T', 'F', 'S', 'S'].forEach((s, i) => b.t(s, X + 26 + cw * (i + 0.5), y, 12, P.mute, { w: 600, al: 'c' })); y += 16;
    const marks = { 10: ['#7A5CD6', '#2F7F7F', '#B07A1C'], 11: ['#7A5CD6'], 14: ['#7A5CD6', '#B5527A'], 15: ['#2F7F7F'], 16: ['#7A5CD6'], 18: ['#B07A1C'], 21: ['#7A5CD6', '#2F7F7F'], 23: ['#B5527A'] };
    for (let r = 0; r < 6; r++) {
      if (r < 5) b.t(49 + r, X, y + 22, 12, P.mute, { w: 400 });
      for (let c = 0; c < 7; c++) { const day = r * 7 + c; if (day < 1 || day > 31) continue; const cx = X + 26 + cw * (c + 0.5), past = day < 10, sel = day === 14, tod = day === 10;
        if (sel) b.r(cx - 20, y + 2, 40, 42, P.blue, { rad: 8 }); else if (day === 16) b.r(cx - 20, y + 2, 40, 42, P.soft, { rad: 8 }); if (tod) b.r(cx - 20, y + 2, 40, 42, null, { rad: 8, s: P.blue === '#3D4FC4' && P.d ? P.link : P.blue, sw: 2 });
        b.t(day, cx, y + 19, 16, sel ? '#FFFFFF' : past ? P.off : P.ink, { f: 'b', w: 600, al: 'c' });
        (marks[day] ?? []).forEach((t, i, a) => b.c(cx + (i - (a.length - 1) / 2) * 8, y + 36, 2.6, sel ? '#FFFFFF' : t)); }
      y += 48;
    }
  }); return y;
}
export const STATES = [
  ['01 Today', {}], ['02 Meeting in progress', { live: true }], ['03 Next event, details open', { exp: true, h: 740, w: 0 }],
  ['04 Event details open', { open: 0, h: 760, events: [E1, E2, E3] }], ['05 All-day and live rows', { next: false, events: [E3, { ...E1, live: true }, E2], hover: 2 }],
  ['06 Another day', { day: 'Mon 14 Dec', sub: 'in 4 days', today: true, next: false, events: [{ ...E1, start: '9:30', pm: 'AM', end: '10:15', title: 'Stand-up' }, E2, E3], titleHot: true }],
  ['07 Month picker', { picker: true, today: true, day: 'Mon 14 Dec', sub: 'in 4 days' }],
  ['08 Empty day, next one offered', { next: false, events: [], later: true, today: true, day: 'Sat 12 Dec', sub: 'in 2 days' }], ['09 Empty day', { next: false, events: [] }],
  ['10 Privacy, details hidden', { privacy: true, masked: true, tip: 'eyeoff' }], ['11 Privacy, details shown', { privacy: true, tip: 'eye' }],
  ['12 Sync problem', { problem: true }], ['13 Update available', { update: true }], ['14 Quiet hours off', { quiet: '' }],
  ['15 Resized by the user', { w: 540, h: 700, events: [E1, E2, E3], tip: 'shrink', scroll: true }], ['16 Next without a link', { nx: { link: '' }, tip: 'gear' }],
  ['17 Smallest size', { w: 370, h: 460, scroll: true, events: [E1] }],
];
export function popoverBoards() { const out = []; for (const [n, o] of STATES) for (const d of [false, true]) { const p = { ...o }; if (p.w === 0) delete p.w; const b = popover(d, p); b.page = 'R2 Popover'; b.name = `${n} · ${d ? 'dark' : 'light'}`; out.push(b); } return out; }
