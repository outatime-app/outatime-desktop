import { Board, pal, tw, icon, prov, mark, wordmark, popup, wrap, elide, keycap, TONES } from './parts.mjs';
import { popover } from './b-popover.mjs';
import { trayIcon } from './b-brand.mjs';
const X = 120, CW = 364, V = 532, VW = 324;
const NAV = [['calendar', 'Calendars'], ['bell', 'Alerts'], ['speaker', 'Sound & voice'], ['moon', 'Quiet hours'], ['keyboard', 'Shortcuts'], ['sliders', 'General'], ['info', 'Info']];

export class Page {
  constructor(d, name, page, h = 700, o = {}) {
    const P = this.P = pal(d); this.d = d; this.o = o; const w = this.W = o.w ?? 880; this.cw = o.cw ?? CW; this.vx = o.vx ?? V; this.vw = o.vw ?? VW;
    const b = this.b = new Board('R4 Settings', `${name} · ${d ? 'dark' : 'light'}`, w, h, P.bg);
    b.g('column', () => b.r(96, 0, this.vx - 24 - 96, h, P.side));
    b.g('rail', () => {
      b.r(0, 0, 96, h, P.rail); mark(b, 28, 14, 40, d ? {} : { bg: '#0F1B2D' }); wordmark(b, 48, 70, 16, '#FFFFFF', 'c');
      NAV.forEach(([ic, l], i) => {
        const y = i === 6 ? h - 66 : 90 + i * 62, on = i === page, c = on ? (d ? '#FFFFFF' : P.blue) : '#FFFFFF';
        if (on) b.r(8, y, 80, 56, d ? P.blue : '#FFFFFF', { rad: 8 }); else if (o.hover === i) b.r(8, y, 80, 56, '#FFFFFF', { rad: 8, op: 0.12 });
        const nm = o.nav?.[i] ?? l, ls = wrap(nm, 78, 12, 600); icon(b, ic, 37, y + (ls.length > 1 ? 4 : 8), 22, c); ls.forEach((s, k) => b.t(s, 48, y + (ls.length > 1 ? 33 : 41) + k * 13, 12, c, { w: 600, al: 'c', fit: 80 }));
        if (i === 6 && o.updateDot) b.c(64, y + 10, 5, P.yel);
      });
    });
    b.g('title', () => { b.t(o.title ?? NAV[page][1], X, 42, 34, P.ink, { f: 'b', w: 700 }); if (o.saved) { const t = tw('Saved', 13, 600) + 38; b.r(X + this.cw - t, 28, t, 28, P.d ? '#16382A' : '#DDF1E5', { rad: 14 }); icon(b, 'check', X + this.cw - t + 9, 34, 16, P.green); b.t('Saved', X + this.cw - 12, 42, 13, P.green, { w: 600, al: 'r' }); } });
    this.search(o.query); this.y = 128;
  }
  search(q) { const { b, P } = this; b.g('search', () => { b.r(X, 70, this.cw, 36, P.soft, { rad: 8, s: q !== undefined ? P.link : undefined, sw: 2 }); icon(b, 'search', X + 10, 79, 18, P.mute); if (q) { const w = b.t(q, X + 36, 88, 14, P.ink); b.r(X + 38 + w, 79, 1.5, 18, P.ink); icon(b, 'close', X + this.cw - 28, 80, 16, P.mute); } else { b.t('Search settings', X + 36, 88, 14, P.mute, { w: 400 }); b.t('Ctrl+F', X + this.cw - 12, 88, 12, P.mute, { w: 400, al: 'r' }); } }); }
  sec(t, restore = true) { const { b, P } = this; this.y += this.first ? 14 : 0; this.first = true; b.t(t, X, this.y + 10, 19, P.ink, { w: 700 }); if (restore) b.t('Restore defaults', X + this.cw, this.y + 11, 12.5, P.link, { w: 600, al: 'r' }); b.r(X, this.y + 27, this.cw, 2, P.ink); this.y += 44; return this; }
  lab(t, hint, o = {}) { const { b, P } = this; if (t) { b.t(t, X, this.y + 7, 15, P.ink, { w: 600, op: o.op }); this.y += 20; } if (hint) { this.y = b.para(hint, X, this.y + 7, 13, P.mute, this.cw, { lh: 17, op: o.op }) - 7 + 2; } this.y += 6; return this; }
  segAt(x, y, w, items, sel, o = {}) { const { b, P } = this, s = [].concat(sel), n = o.cols ?? items.length, h = o.h ?? 36, op = o.op ?? 1;
    const rows = Math.ceil(items.length / n); b.r(x, y, w, rows * (h - 6) + (rows - 1) * 3 + 6, P.soft, { rad: 8, op }); const iw = (w - 6 - (n - 1) * 3) / n;
    items.forEach((it, i) => { const ix = x + 3 + (i % n) * (iw + 3), iy = y + 3 + Math.floor(i / n) * (h - 3), on = s.includes(i); if (on) b.r(ix, iy, iw, h - 6, P.blue, { rad: 6, op }); b.t(it, ix + iw / 2, iy + (h - 6) / 2, 14, on ? '#FFFFFF' : P.ink, { w: on ? 600 : 500, al: 'c', op, fit: iw - 6 }); });
    return rows * (h - 6) + (rows - 1) * 3 + 6; }
  seg(items, sel, o = {}) { this.y += this.segAt(X, this.y, this.cw, items, sel, o) + 16; return this; }
  tog(x, y, on, op = 1) { const { b, P } = this; b.r(x, y, 44, 24, on ? P.blue : P.off, { rad: 12, op }); b.c(on ? x + 32 : x + 12, y + 12, 9, '#FFFFFF', { op }); }
  row(t, hint, on, o = {}) { const { b, P } = this, y0 = this.y; b.t(t, X, y0 + 9, 15, P.ink, { w: 600, op: o.op }); let y = y0 + 20; if (hint) y = b.para(hint, X, y0 + 28, 13, P.mute, this.cw - 64, { lh: 17, op: o.op }) - 7; this.tog(X + this.cw - 44, y0 + (hint ? 6 : -2), on, o.op); this.y = Math.max(y, y0 + 24) + 14; return this; }
  btn(x, y, w, t, o = {}) { const { b, P } = this, h = o.h ?? 40, k = o.kind ?? 'line'; const f = { fill: P.blue, line: null, yel: P.yel, red: P.redbg }[k]; b.r(x, y, w, h, f, { rad: 8, s: k === 'line' ? P.off : undefined, op: o.op }); const tw0 = tw(t, 14, 600), ic = o.icon ? 24 : 0, sx = x + (w - tw0 - ic) / 2, c = k === 'fill' || k === 'red' ? '#FFFFFF' : k === 'yel' ? '#0F1B2D' : o.c ?? P.ink; if (ic) icon(b, o.icon, sx - 2, y + h / 2 - 9, 18, c, { op: o.op, solid: o.solid }); b.t(t, sx + ic, y + h / 2, 14, c, { w: 600, op: o.op }); return w; }
  field(x, y, w, v, o = {}) { const { b, P } = this; b.r(x, y, w, 38, P.soft, { rad: 8, s: o.focus ? P.link : o.err ? P.red : undefined, sw: 2 }); b.t(v, x + 12, y + 19, 14, o.ph ? P.mute : P.ink, { w: o.ph ? 400 : 500, max: w - 24 }); }
  note(t, tone, ic) { const { b, P } = this; const ls = wrap(t, this.cw - 48, 13, 500), h = ls.length * 17 + 18; b.r(X, this.y, this.cw, h, P.soft, { rad: 8 }); b.r(X, this.y, 4, h, tone ?? P.blue, { rad: 0 }); icon(b, ic ?? 'info', X + 12, this.y + h / 2 - 9, 18, tone ?? P.link); ls.forEach((l, i) => b.t(l, X + 38, this.y + 17 + i * 17, 13, P.ink)); this.y += h + 14; return this; }
  head(t, s) { const { b, P } = this; b.t(t, this.vx, 42, 20, P.ink, { w: 700 }); b.t(s, this.vx, 66, 14, P.mute, { w: 400, max: this.vw }); }
  line(op) { this.b.r(X, this.y, this.cw, 1, this.P.line, { op }); this.y += 1; return this; }
}
const spinner = (b, x, y, s, c) => { for (let i = 0; i < 8; i++) { const a = i * Math.PI / 4; b.c(x + s / 2 + Math.cos(a) * s * 0.38, y + s / 2 + Math.sin(a) * s * 0.38, s * 0.085, c, { op: 0.2 + i * 0.11 }); } };

// ---------- Calendars ----------
const ACC = [
  { p: 'google', n: 'matteo@example.com', st: '2 of 3 calendars on', sub: 'Google  ·  synced 2m ago', cals: [['Work', TONES.work, true, 'Reminders: as set in Alerts'], ['Personal', TONES.personal, true, 'Reminders: 30, 10 min'], ['Holidays', '#8A94A6', false, 'Reminders: as set in Alerts']] },
  { p: 'microsoft', n: 'team@example.org', st: '1 of 1 calendars on', sub: 'Microsoft (Outlook)  ·  synced 2m ago', cals: [['Team calendar', TONES.team, true, 'Reminders: as set in Alerts']] },
  { p: 'ics', n: 'Team Rome', st: '1 of 1 calendars on', sub: 'ICS  ·  synced 1h ago', cals: [['Office', TONES.office, true, 'Reminders: as set in Alerts']] },
];
function account(s, a, o = {}) {
  const { b, P } = s, y = s.y, R = X + s.cw, dot = { ok: P.green, fail: P.red, reauth: P.yel }[o.status ?? 'ok'];
  prov(b, a.p, X, y + 9, 22); b.t(a.n, X + 34, y + 12, 15, P.ink, { w: 700, max: 200 }); b.c(X + 38, y + 31, 4, dot);
  b.t(o.st ?? `Connected  ·  ${a.st}`, X + 48, y + 31, 13, o.status === 'fail' ? P.red : o.status === 'reauth' ? P.orange : P.mute, { w: 400, max: o.status === 'reauth' ? 130 : 212 - (o.sync || o.hover ? 60 : 0) });
  icon(b, o.open ? 'up' : 'down', R - 20, y + 11, 20, P.mute);
  if (o.status === 'reauth') s.btn(R - 28 - 92, y + 5, 92, 'Reconnect', { h: 32, kind: 'fill' });
  else if (o.sync === 'run') { spinner(b, R - 52, y + 11, 20, P.link); b.t('Syncing…', R - 58, y + 21, 13, P.mute, { al: 'r' }); }
  else if (o.sync === 'ok') { icon(b, 'check', R - 52, y + 11, 20, P.green); b.t('Updated', R - 58, y + 21, 13, P.green, { w: 600, al: 'r' }); }
  else if (o.sync === 'bad') { icon(b, 'alert', R - 52, y + 11, 20, P.red); b.t('Failed', R - 58, y + 21, 13, P.red, { w: 600, al: 'r' }); }
  else { if (o.hover) { b.r(R - 58, y + 5, 32, 32, P.soft, { rad: 8 }); b.t('Sync now', R - 64, y + 21, 13, P.mute, { al: 'r' }); } icon(b, 'sync', R - 52, y + 11, 20, P.ink); }
  s.y += 48;
  if (o.open) {
    b.t(a.sub, X + 34, s.y + 4, 12.5, P.mute, { w: 400 }); s.y += 18;
    a.cals.forEach(([n, tone, on, rem], i) => {
      const yy = s.y; b.r(X + 34, yy + 9, 6, 28, tone, { rad: 3 }); b.t(n, X + 50, yy + 14, 14, P.ink, { w: 600, op: on ? 1 : 0.6 }); b.t(rem, X + 50, yy + 32, 12, P.mute, { w: 400 });
      b.t('Edit', R - 58, yy + 22, 13, P.link, { w: 600, al: 'r' }); s.tog(R - 44, yy + 10, on); s.y += 46;
      if (o.edit === i) editor(s, tone, o);
    });
    if (o.remove) { b.r(X + 34, s.y + 4, s.cw - 34, 76, P.soft, { rad: 8 }); b.t('Remove this account and its calendars?', X + 46, s.y + 22, 13.5, P.ink, { w: 600, fit: s.cw - 50 }); s.btn(X + 46, s.y + 38, 110, 'Yes, remove', { h: 32, kind: 'red' }); s.btn(X + 164, s.y + 38, 80, 'Cancel', { h: 32 }); s.y += 90; }
    else { b.t('Remove', X + 34, s.y + 14, 13, P.red, { w: 600 }); s.y += 30; }
  }
  s.y += 4; s.line(); s.y += 6;
}
const PAL12 = ['#3D4FC4', '#7A5CD6', '#B5527A', '#C62F25', '#D95F06', '#B07A1C', '#7D8B2A', '#1E7A4C', '#2F7F7F', '#2C86B8', '#566275', '#8A5A44'];
function editor(s, tone, o) {
  const { b, P } = s, x = X + 34, w = s.cw - 34, h = o.custom ? 252 : 246, y = s.y + 2; b.r(x, y, w, h, P.soft, { rad: 10 }); let yy = y + 20; const ix = x + 14, iw = w - 28;
  b.t('Color', ix, yy, 14, P.ink, { w: 600 }); b.t('Reset color', ix + iw, yy, 12.5, P.link, { w: 600, al: 'r' }); yy += 16;
  PAL12.forEach((c, i) => { const cx = ix + (i % 6) * 34, cy = yy + Math.floor(i / 6) * 34; b.r(cx, cy, 28, 28, c, { rad: 7 }); if (c === tone) icon(b, 'check', cx + 5, cy + 5, 18, '#FFFFFF', { sw: 2.4 }); });
  const hx = ix + 214; b.r(hx, yy, iw - 214, 28, P.card, { rad: 6, s: P.off }); b.t(tone.toLowerCase(), hx + 8, yy + 14, 13, P.ink); s.btn(hx, yy + 34, iw - 214, 'Custom', { h: 28 }); yy += 84;
  b.t('Reminders for this calendar', ix, yy, 14, P.ink, { w: 600 }); yy += 12;
  yy = b.para(o.custom ? 'Custom times, only for this calendar.' : 'Using the global times from Alerts. Pick other times to override them for this calendar.', ix, yy + 6, 12.5, P.mute, iw, { lh: 16 });
  const kids = ['1m', '2m', '5m', '10m', '30m']; b.r(ix, yy, iw, 34, P.card, { rad: 8 }); const cw = (iw - 6) / 5, sel = o.custom ? [3, 4] : [1, 3]; kids.forEach((k, i) => { const on = sel.includes(i); if (on) b.r(ix + 3 + i * cw, yy + 3, cw - 2, 28, P.blue, { rad: 6, op: o.custom ? 1 : 0.45 }); b.t(k, ix + 3 + (i + 0.5) * cw - 1, yy + 17, 13, on ? '#FFFFFF' : P.ink, { w: 600, al: 'c' }); }); yy += 46;
  if (o.custom) { b.t('Use global times', ix, yy + 4, 12.5, P.link, { w: 600 }); yy += 22; }
  b.t('Changes are saved as you make them.', ix, yy + 12, 12.5, P.mute, { w: 400 }); s.btn(ix + iw - 74, yy - 2, 74, 'Close', { h: 30 }); s.y += h + 10;
}
function dayPreview(s, empty) { const { b, P } = s; s.head('Your day', 'With the calendars you turned on'); if (empty) { b.r(s.vx, 96, s.vw, 474, P.card, { rad: 12, s: P.line }); b.c(s.vx + s.vw / 2, 300, 30, P.soft); icon(b, 'calendar', s.vx + s.vw / 2 - 16, 284, 32, P.mute); b.t('No calendar connected yet', s.vx + s.vw / 2, 352, 15, P.mute, { al: 'c' }); return; } const p = popover(s.d, {}); b.embed(p, s.vx, 96, s.vw / 410); }
function calendars(d, name, h, f, o) { const s = new Page(d, name, 0, h, o); f(s); return s.b; }
const addBtn = (s, y = s.b.h - 60) => s.btn(X, y, s.cw, 'Add calendar', { kind: 'fill', icon: 'plus' });
function icsForm(s, o = {}) {
  const { b, P } = s; s.sec('Add an ICS calendar', false); s.lab(null, 'Paste the address of a calendar published as an .ics file (https:// or webcal://). Most calendar services can publish one. The address is kept in the Windows Credential Manager.');
  b.t('Calendar address', X, s.y + 7, 14, P.ink, { w: 600 }); s.y += 20; s.field(X, s.y, s.cw, o.url ?? 'https://', { focus: !o.url, ph: !o.url, err: o.err }); s.y += 50;
  b.t('Name', X, s.y + 7, 14, P.ink, { w: 600 }); s.y += 20; s.field(X, s.y, s.cw, o.url ? 'Team Rome' : 'Team Rome', { ph: !o.url }); s.y += 52;
  if (o.err) { s.note(o.err, P.red, 'alert'); }
  if (o.busy) { spinner(b, X, s.y + 11, 18, P.link); b.t('Checking the calendar…', X + 26, s.y + 20, 14, P.mute); } s.btn(X + s.cw - 176, s.y, 84, 'Cancel'); s.btn(X + s.cw - 84, s.y, 84, 'Add', { kind: 'fill', op: o.url && !o.busy ? 1 : 0.45 }); s.y += 56;
  b.t('Where do I find the address? Official guides:', X, s.y + 7, 13, P.mute, { w: 400 }); s.y += 20; let x = X; for (const l of ['Google', 'Outlook', 'iCloud', 'Fastmail', 'Proton']) x += b.t(l, x, s.y + 8, 13.5, P.link, { w: 600 }) + 18; s.y += 32;
  s.lab('Good to know', 'Calendar services refresh these addresses slowly, sometimes only every few hours, so a new or moved event can reach OUTATIME late. The address does not say how you replied, so declined events are not skipped. Each calendar needs its own address. Signing in to the account (where available) is faster and complete.');
}
const cal = [
  ['01 Calendars', 700, (s) => { ACC.forEach((a, i) => account(s, a, { open: i === 0, hover: i === 2 })); addBtn(s); dayPreview(s); }],
  ['02 Calendars, edit a calendar', 860, (s) => { account(s, ACC[0], { open: true, edit: 0 }); addBtn(s); dayPreview(s); }],
  ['03 Calendars, own reminders', 860, (s) => { account(s, ACC[0], { open: true, edit: 1, custom: true }); addBtn(s); dayPreview(s); }],
  ['04 Calendars, custom color', 860, (s) => { account(s, ACC[0], { open: true, edit: 0 }); addBtn(s); dayPreview(s); colorPop(s, 380, 330); }],
  ['05 Calendars, add menu', 700, (s) => { ACC.forEach((a) => account(s, a)); addBtn(s); dayPreview(s); const { b, P } = s, y = 700 - 68 - 144; b.r(X, y + 3, s.cw, 140, '#000', { rad: 10, op: 0.16 }); b.r(X, y, s.cw, 140, P.card, { rad: 10, s: P.off }); [['google', 'Google'], ['microsoft', 'Microsoft (Outlook)'], ['ics', 'ICS calendar (web address)']].forEach(([k, l], i) => { const yy = y + 7 + i * 42; if (i === 0) b.r(X + 6, yy, s.cw - 12, 42, P.soft, { rad: 6 }); prov(b, k, X + 18, yy + 11, 20); b.t(l, X + 50, yy + 21, 15, P.ink, { w: 600 }); }); }],
  ['06 Calendars, waiting for the sign-in', 700, (s) => { ACC.slice(0, 1).forEach((a) => account(s, a)); s.y += 6; const { b, P } = s; b.r(X, s.y, s.cw, 96, P.soft, { rad: 10 }); spinner(b, X + 14, s.y + 16, 22, P.link); b.para('Waiting for the browser to finish signing in…', X + 46, s.y + 27, 14, P.ink, s.cw - 60, { w: 500 }); s.btn(X + 46, s.y + 52, 84, 'Cancel', { h: 32 }); dayPreview(s); }],
  ['07 Calendars, ICS form', 760, (s) => { icsForm(s); dayPreview(s); }],
  ['08 Calendars, ICS checking', 760, (s) => { icsForm(s, { url: 'https://calendar.example.org/team-rome.ics', busy: true }); dayPreview(s); }],
  ['09 Calendars, ICS error', 800, (s) => { icsForm(s, { url: 'https://example.org/page.html', err: 'The address does not point to a calendar file (.ics).' }); dayPreview(s); }],
  ['10 Calendars, empty', 700, (s) => { const { b, P } = s; b.r(X, 150, s.cw, 240, P.soft, { rad: 12 }); mark(b, X + s.cw / 2 - 32, 178, 64); b.t('No calendar connected yet', X + s.cw / 2, 272, 18, P.ink, { w: 700, al: 'c' }); b.para('Add a calendar to get an alert before every event, with a Join button when there is a link.', X + 40, 302, 14, P.mute, s.cw - 80, { al: 'c', lh: 20 }); addBtn(s, 410); dayPreview(s, true); }],
  ['11 Calendars, account problems', 700, (s) => { account(s, ACC[0], { status: 'reauth', st: 'Sign-in expired' }); account(s, ACC[1], { status: 'fail', st: 'Sync error  ·  last sync 3h ago' }); account(s, ACC[2]); s.note('Sign-in failed: Access was denied', s.P.red, 'alert'); addBtn(s); dayPreview(s); }],
  ['12 Calendars, sync feedback', 700, (s) => { account(s, ACC[0], { sync: 'run' }); account(s, ACC[1], { sync: 'ok' }); account(s, ACC[2], { sync: 'bad', status: 'fail', st: 'Sync error  ·  last sync 1h ago' }); addBtn(s, 560); dayPreview(s); bottomToast(s, 'team@example.org is up to date', 'check'); }],
  ['13 Calendars, remove an account', 700, (s) => { account(s, ACC[0], { open: true, remove: true }); account(s, ACC[1]); account(s, ACC[2]); addBtn(s); dayPreview(s); }],
];
function bottomToast(s, t, ic) { const { b } = s, w = tw(t, 14, 600) + 54, x = (s.W + 96) / 2 - w / 2, y = b.h - 62, bg = s.d ? '#EEF1F7' : '#0F1B2D', c = s.d ? '#0F1B2D' : '#FFFFFF'; b.r(x, y, w, 42, bg, { rad: 21 }); icon(b, ic, x + 14, y + 11, 20, s.d ? '#1E7A4C' : '#5CC58B', { sw: 2.4 }); b.t(t, x + 40, y + 21, 14, c, { w: 600 }); }
function colorPop(s, x, y) {
  const { b, P } = s, w = 262, h = 276; b.r(x, y + 4, w, h, '#000', { rad: 12, op: 0.2 }); b.r(x, y, w, h, P.card, { rad: 12, s: P.off }); b.t('Pick a color', x + 16, y + 22, 14, P.ink, { w: 600 });
  const hsv = (hh, sa, v) => { const f = (n) => { const k = (n + hh / 60) % 6; return Math.round(255 * (v - v * sa * Math.max(0, Math.min(k, 4 - k, 1)))).toString(16).padStart(2, '0'); }; return '#' + f(5) + f(3) + f(1); };
  const n = 14, m = 8, cw = 230 / n, ch = 144 / m; for (let i = 0; i < n; i++) for (let j = 0; j < m; j++) b.r(x + 16 + i * cw, y + 40 + j * ch, cw + 0.4, ch + 0.4, hsv(252, i / (n - 1), 1 - j / m));
  b.c(x + 16 + 230 * 0.57, y + 40 + 144 * 0.16, 8, null, { s: '#FFFFFF', sw: 3 }); for (let i = 0; i < 23; i++) b.r(x + 16 + i * 10, y + 194, 10.4, 16, hsv(i * 360 / 23, 1, 1)); b.r(x + 16 + 230 * 0.7 - 4, y + 190, 8, 24, null, { rad: 4, s: P.ink, sw: 2.5 });
  b.r(x + 16, y + 226, 34, 34, '#7A5CD6', { rad: 8 }); b.t('#7a5cd6', x + 60, y + 243, 14, P.ink); s.btn(x + w - 16 - 84, y + 226, 84, 'Apply', { h: 34, kind: 'fill' });
}

// ---------- Alerts ----------
function screenPreview(s, o = {}) {
  const { b, P } = s, x = s.vx, w = s.vw, y = 84, h = o.h ?? 330; s.segAt(x, 26, w, ['Reminder', 'Final alert'], o.final ? 1 : 0);
  b.r(x, y, w, h, P.d ? '#0C111D' : '#1F2A40', { rad: 12 }); b.r(x, y + h - 20, w, 20, P.d ? '#070A12' : '#0C111D', { rad: 0 }); b.r(x + w - 60, y + h - 15, 10, 10, P.blue, { rad: 2 });
  const size = o.size ?? 0, k = [0.42, 0.5, 0.6][size], pw = 470 * k, ph = 392 * k, m = 14, pos = o.pos ?? 0;
  const spots = [[x + w / 2 - 14, y + (h - 20) / 2 - 14], [x + m, y + m], [x + w - m - 28, y + m], [x + m, y + h - 20 - m - 28], [x + w - m - 28, y + h - 20 - m - 28]];
  spots.forEach(([sx, sy], i) => { if (i !== pos) b.r(sx, sy, 28, 28, '#FFFFFF', { rad: 6, op: o.hoverSpot === i ? 0.4 : 0.16 }); });
  const px = pos === 0 ? x + (w - pw) / 2 : pos % 2 ? x + m : x + w - m - pw, py = pos === 0 ? y + (h - 20 - ph) / 2 : pos < 3 ? y + m : y + h - 20 - m - ph;
  b.g('live alert', () => b.embed(popup(s.d, { final: o.final, masked: o.masked, privacy: o.masked, keys: false }), px, py, k));
  let yy = y + h + 18; b.t('Click a spot to place the alert.', x + w / 2, yy, 13, P.mute, { w: 400, al: 'c' }); yy += 24;
  b.t('Popup size', x, yy + 7, 15, P.ink, { w: 600 }); yy += 22; s.segAt(x, yy, w, ['Normal', 'Large', 'Huge'], size); yy += 52;
  s.btn(x, yy, w, 'Show it on my screen', { kind: 'fill', icon: 'monitor', op: o.testOff ? 0.4 : 1 }); if (o.testOff) b.t('The final alert is off.', x + w / 2, yy + 58, 13, P.mute, { w: 400, al: 'c' });
}
function alerts(s, o = {}) {
  s.sec('Timing').lab('Remind me before', 'Pick several to get more than one reminder.').seg(['1m', '2m', '5m', '10m', '30m'], [1, 3]).lab('Snooze for', 'Never goes past the final alert.').seg(['1 min', '2 min', '5 min', '10 min'], 1)
    .lab('Final alert', 'Reopens before the start unless you dismiss the event.').seg(['Off', '15 s', '30 s', '60 s'], o.finalOff ? 0 : 2).lab('Postpone choices', 'Minutes from the click. Choices that end after the event disappear.').seg(['2m', '5m', '10m', '15m', '30m'], [0, 1, 2]);
  s.sec('Which events').row('Only events with a meeting link', 'Meet, Zoom, Teams and Webex links are detected.', false).row('Skip all-day events', null, true).row('Skip declined events', null, true);
  s.sec('Where it appears').lab('Show alert on').seg(['Primary', 'All screens', 'Choose'], o.choose ? 2 : 0);
  if (o.choose) { s.lab('Screen', 'Primary first, then left to right.'); s.seg(['1: DELL U2723QE, 2560×1440', '2: Laptop, 1920×1200'], 1, { cols: 1 }); }
  s.row('Privacy mode', 'Hides event titles and details in popups until you click the eye.', !!o.masked);
}
const al = [
  ['20 Alerts, whole page', 990, (s) => { alerts(s); screenPreview(s); }],
  ['21 Alerts, window size', 700, (s) => { alerts(s); screenPreview(s); s.b.r(496, 128, 5, 380, s.P.off, { rad: 2.5 }); }],
  ['22 Alerts, final alert preview', 700, (s) => { alerts(s); screenPreview(s, { final: true, pos: 4, size: 1, hoverSpot: 2 }); }],
  ['23 Alerts, final alert off', 700, (s) => { alerts(s, { finalOff: true }); screenPreview(s, { final: true, testOff: true }); }],
  ['24 Alerts, chosen screen and privacy', 1110, (s) => { alerts(s, { choose: true, masked: true }); screenPreview(s, { masked: true, pos: 2 }); }],
];
// ---------- Sound ----------
const SND = ['Chirp', 'Chime', 'Pulse', 'Bell', 'Marimba', 'Harp', 'Alarm', 'Sonar', 'Soft'];
function slider(s, v, op = 1) { const { b, P } = s, y = s.y, w = s.cw - 60; b.r(X, y + 9, w, 5, P.off, { rad: 2.5, op }); b.r(X, y + 9, w * (v - 10) / 90, 5, P.blue, { rad: 2.5, op }); b.c(X + w * (v - 10) / 90, y + 11.5, 10, '#FFFFFF', { op, s: P.blue, sw: 5 }); b.t(v + '%', X + s.cw, y + 12, 15, P.ink, { w: 600, al: 'r', op }); s.y += 38; }
function volume(s, o = {}) { s.lab('Volume'); slider(s, o.v ?? 70); s.row('Fade in', 'The sound rises over the first 5 seconds.', o.fade ?? true); s.row('Louder if ignored', o.max ? 'Volume is already at maximum.' : 'Repeats get louder after 30 seconds without a reaction.', o.max ? false : true, o.max ? { op: 0.5 } : {}); if (!o.max) { s.y -= 4; s.seg(['+10%', '+20%', '+30%'], 1); if (o.head) { s.y -= 8; s.lab(null, o.head); } } }
function sound(s, o = {}) {
  const { b, P } = s; s.sec('Sound'); s.lab(null, 'Click a sound to hear it.');
  b.g('sounds', () => SND.forEach((n, i) => { const w = (s.cw - 16) / 3, x = X + (i % 3) * (w + 8), y = s.y + Math.floor(i / 3) * 48, on = !o.silent && i === 0; b.r(x, y, w, 40, on ? P.blue : P.soft, { rad: 8 }); b.t(n, x + w / 2, y + 20, 14.5, on ? '#FFFFFF' : P.ink, { w: 600, al: 'c' }); }));
  s.y += 148; b.r(X, s.y, s.cw, 1, P.line); s.y += 13;
  b.g('silent', () => { b.r(X, s.y, s.cw, 44, o.silent ? P.ink : null, { rad: 8, s: o.silent ? undefined : P.off }); const c = o.silent ? P.inv : P.ink; const w = tw('Silent', 14.5, 600); icon(b, 'mute', X + s.cw / 2 - w / 2 - 16, s.y + 12, 20, c); b.t('Silent', X + s.cw / 2 - w / 2 + 12, s.y + 22, 14.5, c, { w: 600 }); }); s.y += 62;
  if (!o.silent) volume(s, o.vol);
  s.row('Play sounds when the PC is locked', 'Sound and voice. When off, alerts still appear, silently.', false);
  if (!o.silent) { s.row('Final alert, same as reminders', 'Use the same volume settings for the final alert.', !o.split); if (o.split) { s.y += 4; b.t('Final alert', X, s.y + 8, 17, P.ink, { w: 700 }); s.y += 28; volume(s, { v: 100, fade: false, max: true }); } }
  s.sec('Voice'); const off = o.noFinal; s.row('Announce by voice', off ? 'Needs the final alert, which is off. Turn it on in Alerts.' : 'Says how many seconds are left, once, after the sound.', !off && !o.voiceOff, off ? { op: 0.5 } : {});
  if (!off && !o.voiceOff) { s.lab('Voice', 'Click a voice to hear it.').seg(['Female', 'Male'], 0).lab('Announcement', 'The sound plays between announcements.').seg(['Voice only', 'Voice and sound'], 1); }
}
function wave(b, x, y, w, h, f, color, n = 34) { const g = w / n; for (let i = 0; i < n; i++) { const a = Math.max(0.08, f(i / n)); b.r(x + i * g, y - a * h / 2, g * 0.55, a * h, color, { rad: 2 }); } }
function hearing(s, o = {}) {
  const { b, P } = s, x = s.vx, w = s.vw; s.head('What you will hear', 'Before a meeting');
  const card = (y, h, t, sub, color, f, play, extra) => { b.r(x, y, w, h, P.card, { rad: 12, s: P.line }); b.t(t, x + 18, y + 26, 17, P.ink, { w: 700 }); b.para(sub, x + 18, y + 48, 13, P.mute, w - 90, { lh: 17 }); if (play) { b.c(x + w - 38, y + 36, 21, color); icon(b, 'play', x + w - 49, y + 25, 22, '#FFFFFF', { solid: true }); } wave(b, x + 18, y + h - 50, w - 36, 58, f, color); extra?.(y); };
  if (o.silent) { const e = (y, t, c) => { b.r(x, y, w, 96, P.card, { rad: 12, s: P.line }); icon(b, 'mute', x + 18, y + 32, 32, P.mute); b.t(t, x + 66, y + 38, 17, P.ink, { w: 700 }); b.t(c, x + 66, y + 60, 13, P.mute, { w: 400 }); }; e(96, 'Reminder', 'Silent'); e(208, 'Final alert', 'Voice only'); return; }
  const beat = (t, k) => Math.abs(Math.sin(t * Math.PI * 5)) * k * (0.6 + 0.4 * Math.abs(Math.sin(t * 40)));
  card(96, 186, 'Reminder', 'Chirp, 70%. Gets louder if you ignore it.', P.d ? '#7C8CF0' : P.blue, (t) => t < 0.55 ? beat(t, 0.2 + t * 0.9) : beat(t, 1), true, (y) => { b.p(`M ${x + 18 + (w - 36) * 0.55} ${y + 98} L ${x + 18 + (w - 36) * 0.55} ${y + 172}`, { s: P.off, sw: 1.5 }); b.t('After 30 s, +20%', x + 26 + (w - 36) * 0.55, y + 96, 12, P.mute, { w: 600 }); });
  card(298, 172, 'Final alert', o.noFinal ? 'Off' : 'Chirp, then the voice: “thirty seconds”', P.d ? '#E8702A' : P.fin, (t) => o.noFinal ? 0 : t < 0.4 ? beat(t, 0.9) : 0.12 + 0.5 * Math.abs(Math.sin(t * 60)) * Math.abs(Math.sin(t * 9)), !o.noFinal);
}
const so = [
  ['30 Sound, whole page', 1210, (s) => { sound(s); hearing(s); }],
  ['31 Sound, window size', 700, (s) => { sound(s); hearing(s); s.b.r(496, 128, 5, 310, s.P.off, { rad: 2.5 }); }],
  ['32 Sound, silent', 860, (s) => { sound(s, { silent: true }); hearing(s, { silent: true }); }],
  ['33 Sound, final alert on its own', 1420, (s) => { sound(s, { split: true, vol: { v: 85, head: 'At 85% the most it can add is +15.' } }); hearing(s); }],
  ['34 Sound, final alert off', 1010, (s) => { sound(s, { noFinal: true }); hearing(s, { noFinal: true }); }],
];
// ---------- Quiet ----------
function quiet(s, o = {}) {
  const { b, P } = s, off = o.off; s.sec('When to stay quiet').row('Mute overnight', 'Applies every day, across midnight.', !off);
  const w = (s.cw - 12) / 2; if (!off) { ['From', 'Until'].forEach((l, i) => { const x = X + i * (w + 12); b.t(l, x, s.y + 7, 13, P.mute); b.r(x, s.y + 18, w, 38, P.soft, { rad: 8, s: o.pick && !i ? P.link : undefined, sw: 2 }); b.t(['19:00', '08:00'][i], x + 12, s.y + 37, 15, P.ink, { w: 600 }); icon(b, 'down', x + w - 30, s.y + 28, 18, P.mute); }); s.ty = s.y + 60; s.y += 72; }
  s.lab('Quiet days', 'No notifications at all on the selected days.'); const cw = (s.cw - 36) / 7; ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'].forEach((t, i) => { const x = X + i * (cw + 6), on = i > 4 && !off; b.r(x, s.y, cw, 38, on ? P.blue : P.soft, { rad: 8 }); b.t(t, x + cw / 2, s.y + 19, 13.5, on ? '#FFFFFF' : P.ink, { w: 600, al: 'c', fit: cw }); }); s.y += 50;
  if (!off) s.lab(null, 'Together with the overnight quiet hours, Saturday and Sunday make one continuous silence: from Friday evening to Monday morning.'); s.y += 6; s.row('Hold reminders in full screen', 'While a full-screen app or presentation is active. The final alert still shows.', false);
  s.head('Your quiet week', off ? 'Alerts are always on' : 'Blue means no alerts'); const x = s.vx, y = 96, h = 440; b.r(x, y, s.vw, h, P.card, { rad: 12, s: P.line }); const gx = x + 42, gw = (s.vw - 56) / 7, gy = y + 40, gh = h - 60;
  [0, 6, 12, 18, 24].forEach((t) => { b.t(String(t).padStart(2, '0'), x + 14, gy + gh * t / 24, 12, P.mute, { w: 400 }); });
  ['M', 'T', 'W', 'T', 'F', 'S', 'S'].forEach((t, i) => { const cx = gx + i * gw; b.t(t, cx + gw / 2, y + 20, 13, P.ink, { w: 600, al: 'c' }); b.r(cx + 3, gy, gw - 6, gh, P.soft, { rad: 5 }); if (off) return; if (i > 4) b.r(cx + 3, gy, gw - 6, gh, P.blue, { rad: 5 }); else { b.r(cx + 3, gy, gw - 6, gh * 8 / 24, P.blue, { rad: 5 }); b.r(cx + 3, gy + gh * 19 / 24, gw - 6, gh * 5 / 24, P.blue, { rad: 5 }); } });
  if (o.pick) { const px = X, py = s.ty, pw = 176; b.r(px, py + 4, pw, 232, '#000', { rad: 10, op: 0.18 }); b.r(px, py, pw, 232, P.card, { rad: 10, s: P.off }); [['16', '17', '18', '19', '20', '21', '22'], ['45', '50', '55', '00', '05', '10', '15']].forEach((c, i) => c.forEach((v, k) => { const cx = px + 8 + i * 82, cy = py + 8 + k * 31; if (k === 3) b.r(cx, cy, 78, 30, P.blue, { rad: 6 }); else if (k === 4 && !i) b.r(cx, cy, 78, 30, P.soft, { rad: 6 }); b.t(v, cx + 39, cy + 15, 15, k === 3 ? '#FFFFFF' : P.ink, { w: 600, al: 'c' }); })); }
}
const qu = [['40 Quiet hours', 700, (s) => quiet(s)], ['41 Quiet hours, time picker', 700, (s) => quiet(s, { pick: true })], ['42 Quiet hours, off', 700, (s) => quiet(s, { off: true })]];
// ---------- Shortcuts ----------
function shortcuts(s, o = {}) {
  const { b, P } = s; const f = (t, hint, v, st, i) => { const y = s.y, x = X + 172, w = s.cw - 172; const ls = wrap(t, 164, 14.5, 600); ls.forEach((l, k) => b.t(l, X, y + 19 - (ls.length - 1) * 8 + k * 17, 14.5, P.ink, { w: 600 })); const cap = st === 'cap' || st === 'live'; b.r(x, y, w, 38, P.soft, { rad: 8, s: cap ? P.link : st ? P.red : undefined, sw: 2 }); b.t(st === 'cap' ? 'Press keys…' : v, x + 12, y + 19, 14, st === 'cap' ? P.mute : P.ink, { w: 600, max: w - 44 }); if (!cap) icon(b, 'reset', x + w - 30, y + 10, 18, P.mute); s.y += 38; if (st && !cap) { b.t(st, x, s.y + 10, 12.5, P.red, { w: 600, fit: w }); s.y += 20; } s.y += 10; };
  s.sec('During an alert', false).lab(null, 'Shortcuts that work from any window while an alert is on screen.');
  f('Join the meeting', '', 'Alt + Enter', o.j); f('Snooze', '', o.s === 'live' ? 'Ctrl + Alt + …' : 'Alt + S', o.s); f('Close', '', 'Alt + C', o.c);
  s.sec('At any time', false); f('Join the next meeting', '', 'Ctrl + Alt + J', o.n); f('Open Outatime', '', 'Ctrl + Alt + O'); f('Open settings', '', 'Ctrl + Alt + Shift + O');
  s.y += 4; s.lab(null, 'Click a field, then press the keys. Esc cancels, Backspace restores the default.'); b.t('Restore defaults', X, s.y + 8, 13, P.link, { w: 600 });
  s.head('On the alert', 'Hold Alt and press the key shown on a button'); b.g('live alert', () => b.embed(popup(s.d, { hint: '' }), s.vx, 96, s.vw / 470));
  const k = s.vw / 470, Y = { ...P, ink: '#0F1B2D' }; const cap = (t, xr, yc) => { const w = Math.max(20, tw(t, 13, 700) + 12); b.r(xr - w, yc - 11, w, 22, P.yel, { rad: 6 }); b.t(t, xr - w / 2, yc, 13, Y.ink, { w: 700, al: 'c' }); };
  cap('Enter', s.vx + 440 * k, 96 + 262 * k); cap('S', s.vx + 154 * k, 96 + 296 * k); cap('C', s.vx + 353 * k, 96 + 296 * k);
}
const sh = [['50 Shortcuts', 700, (s) => shortcuts(s)], ['51 Shortcuts, listening', 700, (s) => shortcuts(s, { s: 'cap' })], ['52 Shortcuts, keys held', 700, (s) => shortcuts(s, { s: 'live' })], ['53 Shortcuts, problems', 740, (s) => shortcuts(s, { j: 'Taken by another app', c: 'Already used for Snooze', n: 'Needs Ctrl or Alt' })]];
// ---------- General ----------
function general(s, o = {}) {
  const { b, P } = s; s.sec('Appearance and startup').lab('Theme', 'System follows the Windows light or dark setting.').seg(['System', 'Light', 'Dark'], s.d ? 2 : 1);
  s.row('Reduce animations', 'Fewer fades and transitions, for a calmer, more responsive interface.', false).row('Start with Windows', null, true).row('Show time remaining on tray icon', 'Hours when far away, minutes when close.', true).row('Warn me about sync problems', 'A note near the tray when an account keeps failing to sync.', true);
  s.lab('Language').seg(['System', 'English', 'Italiano', 'Español', 'Français', 'Deutsch'], 1, { cols: 3 });
  s.sec('Advanced').row('Low-memory graphics', 'Significant RAM savings, but the CPU does more of the drawing and animations can be less smooth, especially on very large screens. Takes effect after a restart.', !!o.restart);
  if (o.restart) { b.r(X, s.y, s.cw, 54, P.yel, { rad: 8 }); b.para('Restart OUTATIME to apply the change.', X + 14, s.y + 19, 13.5, '#0F1B2D', 190, { w: 600, lh: 17 }); b.r(X + s.cw - 122, s.y + 10, 110, 34, '#0F1B2D', { rad: 8 }); b.t('Restart now', X + s.cw - 67, s.y + 27, 14, '#FFFFFF', { w: 600, al: 'c' }); s.y += 70; }
  s.head('Look', 'Theme, as you will see it'); [false, true].forEach((dk, i) => { const Q = pal(dk), w = (s.vw - 12) / 2, x = s.vx + i * (w + 12), on = dk === s.d; b.embed(popup(dk, { keys: false }), x, 96, w / 470); if (on) b.r(x - 4, 92, w + 8, 392 * w / 470 + 8, null, { rad: 9, s: P.link, sw: 2.5 }); b.t(dk ? 'Dark' : 'Light', x + w / 2, 96 + 392 * w / 470 + 24, 14, P.ink, { w: 600, al: 'c' }); });
  b.t('In the tray', s.vx, 296, 18, P.ink, { w: 700 }); b.r(s.vx, 314, s.vw, 64, P.d ? '#070A12' : '#1F2A40', { rad: 10 }); [['base-normal', '2h'], ['base-normal', '45m'], ['base-soon', '9m'], ['base-urgent', '<1m'], ['now']].forEach(([st, t], i) => trayIcon(b, st, 32, s.vx + 20 + i * 62, 330, 1, t));
  b.para('A number alone is minutes. Blue when there is time, yellow in the last 10 minutes, orange in the last 2.', s.vx, 400, 13, P.mute, s.vw, { lh: 18 });
}
const ge = [['60 General', 930, (s) => general(s)], ['61 General, restart needed', 1000, (s) => general(s, { restart: true })]];
// ---------- Info ----------
function info(s, o = {}) {
  const { b, P } = s; b.r(X, s.y, s.cw, 92, P.soft, { rad: 10 }); mark(b, X + 16, s.y + 14, 64); wordmark(b, X + 96, s.y + 36, 30, P.ink); b.t('0.1.0-alpha.13', X + 97, s.y + 66, 14, P.mute, { w: 400 }); s.y += 108;
  if (o.notice) s.note('Updated to version 0.1.0-alpha.13. The update was installed successfully.', P.green, 'check');
  s.sec('Updates', false);
  if (o.status) { const [t, tone, ic] = o.status; if (ic === 'spin') spinner(b, X, s.y - 2, 20, P.link); else icon(b, ic, X, s.y - 2, 20, tone(P)); b.t(t, X + 28, s.y + 8, 14.5, tone(P), { w: 600, max: s.cw - 28 }); s.y += 32; }
  if (o.avail) { s.btn(X, s.y, s.cw, 'Install and restart', { kind: 'yel' }); s.y += 50; } s.btn(X, s.y, s.cw, 'Check for updates', { op: o.busy ? 0.45 : 1 }); s.y += 56;
  s.row('Check for updates automatically', 'Looks on GitHub at start and once a day. Nothing installs without your click.', true);
  s.sec('Support Outatime', false).lab(null, 'Free and open source. If it keeps you on time, you can buy me a coffee.'); s.btn(X, s.y, s.cw, 'Buy me a coffee', { kind: 'yel', icon: 'cup' }); s.y += 56;
  s.row('Remind me now and then', 'A small note near the tray after many alerts. It closes by itself after 15 seconds.', true);
  s.sec('Links', false); s.y -= 8; for (const [t, h] of [['Report a problem', 'Opens the issues page on GitHub.'], ['Source code'], ['Privacy policy']]) { b.t(t, X, s.y + (h ? 14 : 20), 14.5, P.ink, { w: 600 }); if (h) b.t(h, X, s.y + 32, 12.5, P.mute, { w: 400 }); b.t('Open', X + s.cw, s.y + 21, 13.5, P.link, { w: 600, al: 'r' }); s.y += 42; s.line(); }
  if (o.avail) { s.head("What's new", 'Version 0.2.0 is available.'); b.r(s.vx, 96, s.vw, 330, P.card, { rad: 12, s: P.line }); let y = 124; for (const [h, ls] of [['0.2.0', ['New look for alerts, schedule and settings.', 'The dial shows how much time is left.', 'New app icon and tray icons.']], ['0.1.0', ['Outlook calendars.', 'Fixes.']]]) { b.t(h, s.vx + 18, y, 16, P.ink, { w: 700 }); y += 26; for (const l of ls) { b.c(s.vx + 22, y, 2.5, P.link); y = b.para(l, s.vx + 34, y, 14, P.ink, s.vw - 54, { lh: 19 }) + 5; } y += 14; } }
  else { s.head('Your data stays here', 'Read-only access, no server, no telemetry'); [['Calendars', 'Read only, straight from the provider'], ['Sign-in tokens', 'Windows Credential Manager'], ['Updates', 'Signed and checked before installing'], ['Analytics', 'None']].forEach(([t, h], i) => { const y = 96 + i * 82; b.r(s.vx, y, s.vw, 70, P.card, { rad: 10, s: P.line }); b.t(t, s.vx + 18, y + 25, 16, P.ink, { w: 700 }); b.t(h, s.vx + 18, y + 47, 13.5, P.mute, { w: 400 }); }); }
}
const inf = [
  ['70 Info', 960, (s) => info(s)], ['71 Info, checking', 990, (s) => info(s, { busy: true, status: ['Checking...', (P) => P.mute, 'spin'] })],
  ['72 Info, up to date', 990, (s) => info(s, { status: ['You are up to date.', (P) => P.green, 'check'] })],
  ['73 Info, update available', 1040, (s) => info(s, { avail: true, status: ['Version 0.2.0 is available.', (P) => P.orange, 'alert'] }), { updateDot: true }],
  ['74 Info, downloading', 990, (s) => info(s, { busy: true, status: ['Downloading and verifying...', (P) => P.mute, 'spin'] }), { updateDot: true }],
  ['75 Info, just updated', 1030, (s) => info(s, { notice: true })],
  ['76 Info, check failed', 990, (s) => info(s, { status: ['Check failed: network error', (P) => P.mute, 'alert'] })],
];
// ---------- Window ----------
function results(s, none) {
  const { b, P } = s, y = 110, rows = [['Snooze for', 'Alerts'], ['Snooze', 'Shortcuts'], ['Postpone choices', 'Alerts']], h = none ? 52 : rows.length * 48 + 12; b.r(X, y + 4, s.cw, h, '#000', { rad: 10, op: 0.18 }); b.r(X, y, s.cw, h, P.card, { rad: 10, s: P.off });
  if (none) return b.t('No match', X + 16, y + 26, 14, P.mute); rows.forEach(([t, p], i) => { const yy = y + 6 + i * 48; if (!i) b.r(X + 6, yy, s.cw - 12, 48, P.blue, { rad: 6 }); b.t(t, X + 18, yy + 24, 15, i ? P.ink : '#FFFFFF', { w: 600 }); b.t(p, X + s.cw - 18, yy + 24, 13, i ? P.mute : '#FFFFFF', { al: 'r' }); });
}
const win = [
  ['80 Search, results', 1, 700, (s) => { alerts(s); screenPreview(s); results(s); }, { query: 'snooze' }], ['81 Search, no match', 1, 700, (s) => { alerts(s); screenPreview(s); results(s, true); }, { query: 'zzz' }],
  ['82 Search, the setting glows', 1, 700, (s) => { alerts(s); screenPreview(s); s.b.r(X - 10, 262, s.cw + 20, 96, s.P.yel, { rad: 10, op: 0.22 }); s.b.r(X - 10, 262, s.cw + 20, 96, null, { rad: 10, s: s.P.yel, sw: 2 }); }],
  ['83 Saved', 1, 700, (s) => { alerts(s); screenPreview(s); }, { saved: true }],
  ['84 Smallest window', 1, 560, (s) => { alerts(s); screenPreview(s, { h: 214 }); s.b.r(488, 128, 5, 220, s.P.off, { rad: 2.5 }); }, { w: 760, cw: 364, vx: 520, vw: 220 }],
  ['85 Large window', 1, 900, (s) => { alerts(s); screenPreview(s, { h: 520, size: 2 }); }, { w: 1240, cw: 460, vx: 690, vw: 480 }],
  ['86 Italian labels', 4, 700, (s) => shortcuts(s), { title: 'Scorciatoie', nav: ['Calendari', 'Avvisi', 'Suono e voce', 'Ore di silenzio', 'Scorciatoie', 'Generali', 'Info'] }],
  ['87 Spanish and French labels', 3, 700, (s) => quiet(s), { title: 'Heures de silence', nav: ['Calendarios', 'Erinnerungen', 'Sonido y voz', 'Heures de silence', 'Tastenkürzel', 'Allgemein', 'Info'] }],
];
export function settingsBoards() {
  const out = []; for (const d of [false, true]) {
    [cal, al, so, qu, sh, ge, inf].forEach((set, page) => set.forEach(([n, h, f, o]) => { const s = new Page(d, n, page, h, o); f(s); s.b.endY = s.y; if (s.y > h && h > 720) (s.b.warn ??= []).push(`content ${Math.round(s.y)} > ${h}`); out.push(s.b); }));
    win.forEach(([n, page, h, f, o]) => { const s = new Page(d, n, page, h, o); f(s); out.push(s.b); });
  } return out;
}
