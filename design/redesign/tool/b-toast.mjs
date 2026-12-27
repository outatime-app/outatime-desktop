import { Board, pal, tw, icon, wrap } from './parts.mjs';
export function toast(d, o) {
  const P = pal(d), b = new Board('', '', o.w, o.h, P.card, { rad: 12, stroke: d ? P.line : '#C9D0DC' }), band = 52;
  b.r(0, 0, band, o.h, o.tone); icon(b, o.icon, band / 2 - 15, o.act ? 26 : o.h / 2 - 15, 30, o.ic ?? '#FFFFFF');
  icon(b, 'close', o.w - 32, 12, 20, P.mute);
  const x = band + 16; let y = 28; for (const l of wrap(o.head, o.w - x - 40, 16, 700)) { b.t(l, x, y, 16, P.ink, { w: 700 }); y += 21; }
  b.para(o.body, x, y + 3, 13, P.mute, o.w - x - 18, { lh: 18 });
  if (o.act) { const yb = o.h - 48, w = tw(o.act, 14, 600) + 24; b.r(x, yb, w, 34, o.fill ?? P.blue, { rad: 8 }); b.t(o.act, x + w / 2, yb + 17, 14, o.onfill ?? '#FFFFFF', { w: 600, al: 'c' }); let lx = x + w + 12; for (const l of o.links) { lx += b.t(l, lx, yb + 17, 13, P.ink, { w: 600 }) + 12; } if (lx > o.w - 2) (b.warn ??= []).push('links overflow'); }
  b.r(band, o.h - 4, o.w - band, 4, P.line); b.r(band, o.h - 4, (o.w - band) * (o.left ?? 0.6), 4, P.yel);
  return b;
}
const T = [
  ['01 Support', (P) => ({ w: 430, h: 160, tone: P.yel, ic: '#0F1B2D', icon: 'cup', head: 'Outatime has alerted you 50 times', body: "If it keeps you on time, you can buy me a coffee. This won't show up often.", act: 'Buy me a coffee', fill: P.yel, onfill: '#0F1B2D', links: ['Not now', "Don't show again"] })],
  ['02 One account cannot sync', (P) => ({ w: 380, h: 150, tone: P.fin, icon: 'alert', head: 'Calendar sync problem', body: 'matteo@example.com: network error', act: 'Retry now', links: ['Open settings'] })],
  ['03 Several accounts cannot sync', (P) => ({ w: 380, h: 150, tone: P.fin, icon: 'alert', head: '3 accounts can’t sync', body: 'matteo@example.com, team@example.org, Team Rome', act: 'Retry now', links: ['Open settings'] })],
  ['04 Sign-in expired', (P) => ({ w: 380, h: 150, tone: P.fin, icon: 'alert', head: 'Sign-in expired', body: 'matteo@example.com', act: 'Sign in again', links: ['Open settings'] })],
  ['05 No meeting to join', (P) => ({ w: 340, h: 120, tone: P.blue, icon: 'video', head: 'No meeting to join', body: 'Nothing with a meeting link is running or coming up today.' })],
  ['06 Support, French', (P) => ({ w: 430, h: 160, tone: P.yel, ic: '#0F1B2D', icon: 'cup', head: 'Outatime vous a alerté 50 fois', body: "S'il vous aide à être à l'heure, vous pouvez m'offrir un café. Ce message sera rare.", act: 'Offrez-moi un café', fill: P.yel, onfill: '#0F1B2D', links: ['Pas maintenant', 'Ne plus afficher'] })],
];
export function toastBoards() { const out = []; for (const [n, f] of T) for (const d of [false, true]) { const b = toast(d, f(pal(d))); b.page = 'R3 Toast'; b.name = `${n} · ${d ? 'dark' : 'light'}`; out.push(b); } return out; }
