// node preview.mjs [folder with the Barlow files]: builds this draft with tools/build-site.mjs into ../tool/out/site,
// with the boards in place of the screenshots of the app. Nothing outside tool/out is written.
import { readFileSync, writeFileSync, mkdirSync, cpSync, rmSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
const here = dirname(fileURLToPath(import.meta.url)), red = join(here, '..'), repo = join(red, '../..'), root = join(red, 'tool/out/site-root');
const fonts = process.argv[2] ?? join(repo, 'assets/fonts');
rmSync(root, { recursive: true, force: true });
for (const d of ['site', 'assets/fonts', 'docs/images', 'tools']) mkdirSync(join(root, d), { recursive: true });
for (const f of ['home.html', 'layout.html', 'style.css']) cpSync(join(here, f), join(root, 'site', f));
cpSync(join(repo, 'PRIVACY.md'), join(root, 'PRIVACY.md'));
cpSync(join(red, 'assets'), join(root, 'assets'), { recursive: true });
cpSync(join(repo, 'assets/fonts'), join(root, 'assets/fonts'), { recursive: true });
for (const [to, from] of [['Barlow-Regular', 'Barlow-400'], ['Barlow-SemiBold', 'Barlow-600'], ['BarlowCondensed-Bold', 'BarlowCondensed-700']])
  cpSync(join(fonts, `${process.argv[2] ? from : to}.ttf`), join(root, `assets/fonts/${to}.ttf`));
const shots = { 'popup-reminder': 'r1-popup/01-reminder-more-than-2-min', 'popup-soon': 'r1-popup/02-reminder-last-2-min', 'popup-final': 'r1-popup/03-final-alert', 'popup-started': 'r1-popup/04-started', popover: 'r2-popover/01-today', 'settings-calendars': 'r4-settings/01-calendars', 'settings-alerts': 'r4-settings/21-alerts-window-size' };
for (const [to, from] of Object.entries(shots)) for (const t of ['light', 'dark']) cpSync(join(red, `screens/${from}-${t}.png`), join(root, `docs/images/${to}-${t}.png`));
// The numbers on the tray icons are drawn by the app: here they come from countdown.txt.
execFileSync('python', [join(here, 'tray.py'), join(red, 'assets/tray'), join(root, 'docs/images')], { stdio: 'inherit' });
// The same copy lines go in tools/build-site.mjs.
const src = readFileSync(join(repo, 'tools/build-site.mjs'), 'utf8'), a = src.indexOf("cpSync('assets/fonts/RacingSansOne"), z = src.indexOf('writeFileSync(`${out}/CNAME`');
if (a < 0 || z < a) throw new Error('tools/build-site.mjs has changed: update preview.mjs');
writeFileSync(join(root, 'tools/build-site.mjs'), src.slice(0, a) + readFileSync(join(here, 'build-site-copies.mjs.txt'), 'utf8') + src.slice(z));
execFileSync(process.execPath, ['tools/build-site.mjs'], { cwd: root, stdio: 'inherit' });
cpSync(join(root, 'dist'), join(red, 'tool/out/site'), { recursive: true });
