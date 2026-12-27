import { popup } from './parts.mjs';
const FR = { snooze: 'Répéter dans 10 min', postpone: 'Reporter', close: 'Fermer', dismiss: 'Ignorer', confirm: 'Confirmer', join: 'Rejoindre Google Meet', tostart: 'avant le début', until: "jusqu'à", hint: 'Maintenez Alt et appuyez sur la touche affichée sur un bouton', again: 'Me le rappeler dans' };
const DE = { snooze: 'Pause 10 Min.', postpone: 'Verschieben', close: 'Schließen', dismiss: 'Verwerfen', confirm: 'Bestätigen', join: 'Google Meet beitreten', tostart: 'bis zum Beginn', until: 'bis', hint: 'Alt halten und die Taste auf der Schaltfläche drücken' };
const IT = { snooze: 'Posticipa di 10 min', postpone: 'Rimanda', close: 'Chiudi', dismiss: 'Ignora', confirm: 'Conferma', join: 'Partecipa con Google Meet', tostart: "all'inizio", until: 'fino alle', started: 'Iniziata', ago: ['da 1 h', '12 min'], hint: 'Tieni premuto Alt e premi il tasto mostrato su un pulsante' };
export const STATES = [
  ['01 Reminder, more than 2 min', { far: true, clock: '9:58', left: 0.97, L: { snooze: 'Snooze 2 min' } }],
  ['02 Reminder, last 2 min', {}],
  ['03 Final alert', { final: true }],
  ['04 Started', { final: true, started: true }],
  ['05 No meeting link', { link: false, title: 'Dentist', prov: 'google', cal: 'Personal', tone: '#B07A1C' }],
  ['06 Snooze not possible', { snooze: false, clock: '0:52', left: 0.43 }],
  ['07 Postpone not possible', { postpone: false }],
  ['08 Final, only Close and Dismiss', { final: true, postpone: false, link: false, clock: '9 s', left: 0.3 }],
  ['09 Postpone menu open', { menu: true }],
  ['10 Dismiss asks to confirm', { confirm: true }],
  ['11 More alerts waiting', { waiting: true }],
  ['12 Privacy, details hidden', { privacy: true, masked: true }],
  ['13 Privacy, details shown', { privacy: true, waiting: true }],
  ['14 Privacy, final alert hidden', { privacy: true, masked: true, final: true }],
  ['15 Long names, 24-hour clock', { title: 'Quarterly planning with the whole product and design team', cal: 'Team calendar for Rome', acc: 'team.calendar.rome@example.org', prov: 'microsoft', tone: '#2F7F7F', time: '14:45', pm: '', sub: 'until 16:30, 1h 45m', L: { join: 'Join Microsoft Teams' } }],
  ['16 Different modifier per shortcut', { hint: 'Join: Ctrl + Alt + Enter   ·   Snooze: Alt + S   ·   Close: Ctrl + Shift + C', kj: 'Ctrl + Alt + Enter' }],
  ['17 No shortcuts set', { keys: false }],
  ['18 French', { L: FR, confirm: true, sub: "jusqu'à 16:30, 1h 45m", time: '14:45', pm: '' }],
  ['19 German', { L: DE, sub: 'bis 16:30, 1h 45m', time: '14:45', pm: '' }],
  ['20 Italian, started', { L: IT, final: true, started: true, sub: 'fino alle 16:30, 1h 45m', time: '14:45', pm: '' }],
  ['21 Italian, reminder', { L: IT, sub: 'fino alle 16:30, 1h 45m', time: '14:45', pm: '' }],
];
export function popupBoards() {
  const out = [];
  for (const [n, o] of STATES) for (const d of [false, true]) { const b = popup(d, o); b.page = 'R1 Popup'; b.name = `${n} · ${d ? 'dark' : 'light'}`; out.push(b); }
  return out;
}
