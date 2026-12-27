// Builds the GitHub Pages site into ./dist. No dependencies: needs only Node 18+.
// PRIVACY.md is the single source of the privacy policy; it is converted at build time.
import { readFileSync, writeFileSync, mkdirSync, cpSync, rmSync } from 'node:fs';

const DOMAIN = 'outatime.matteocarrano.it';
const REPO = 'https://github.com/outatime-app/outatime-desktop';
const out = 'dist';

const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

function inline(text) {
  const codes = [];
  let s = esc(text).replace(/`([^`]+)`/g, (_, c) => `\u0000${codes.push(`<code>${c}</code>`) - 1}\u0000`);
  s = s.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, t, u) => `<a href="${u}">${t}</a>`);
  s = s.replace(/(^|[\s(])(https?:\/\/[^\s<)]+[^\s<).,;])/g, '$1<a href="$2">$2</a>');
  s = s.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
  s = s.replace(/(^|[\s(])[_*]([^_*]+)[_*](?=$|[\s).,;])/g, '$1<em>$2</em>');
  return s.replace(/\u0000(\d+)\u0000/g, (_, i) => codes[i]);
}

// Minimal Markdown: headings, paragraphs, bullet lists, links, code spans, bold, italics.
function markdown(md) {
  const lines = md.replace(/\r\n/g, '\n').split('\n');
  const html = [];
  let title = '';
  let para = [];
  let list = null;
  const flushPara = () => { if (para.length) html.push(`<p>${inline(para.join(' '))}</p>`); para = []; };
  const flushList = () => { if (list) html.push(`<ul>${list.map((i) => `<li>${inline(i)}</li>`).join('')}</ul>`); list = null; };
  for (const line of lines) {
    let m;
    if ((m = line.match(/^(#{1,3})\s+(.*)$/))) {
      flushPara(); flushList();
      const lvl = m[1].length;
      if (lvl === 1 && !title) title = m[2];
      html.push(`<h${lvl}>${inline(m[2])}</h${lvl}>`);
    } else if ((m = line.match(/^[-*]\s+(.*)$/))) {
      flushPara();
      (list ??= []).push(m[1]);
    } else if (/^\s+\S/.test(line) && list) {
      list[list.length - 1] += ' ' + line.trim();
    } else if (!line.trim()) {
      flushPara(); flushList();
    } else {
      flushList();
      para.push(line.trim());
    }
  }
  flushPara(); flushList();
  return { html: html.join('\n'), title };
}

const fill = (tpl, vars) => tpl.replace(/\{\{(\w+)\}\}/g, (_, k) => vars[k] ?? '');

rmSync(out, { recursive: true, force: true });
mkdirSync(`${out}/privacy`, { recursive: true });
mkdirSync(`${out}/img`, { recursive: true });

const common = { repo: REPO, domain: DOMAIN };
const layout = readFileSync('site/layout.html', 'utf8');

const policy = markdown(readFileSync('PRIVACY.md', 'utf8'));
writeFileSync(`${out}/privacy/index.html`, fill(layout, {
  ...common,
  title: `${policy.title} | Outatime`,
  description: 'How Outatime handles your data: everything stays on your computer.',
  canonical: `https://${DOMAIN}/privacy/`,
  body: `<article class="doc">\n${policy.html}\n</article>`,
  root: '../',
}));

writeFileSync(`${out}/index.html`, fill(layout, {
  ...common,
  title: 'Outatime: calendar alerts you can’t miss',
  description: 'Outatime is a small Windows tray app that shows a real popup before each calendar event, with one-click join for your online meetings.',
  canonical: `https://${DOMAIN}/`,
  body: fill(readFileSync('site/home.html', 'utf8'), common),
  root: './',
}));

cpSync('site/style.css', `${out}/style.css`);
for (const f of ['RacingSansOne-Regular.ttf', 'Barlow-Regular.ttf', 'Barlow-SemiBold.ttf', 'BarlowCondensed-Bold.ttf']) {
  cpSync(`assets/fonts/${f}`, `${out}/${f}`);
}
cpSync('assets/svg/mark-on-blue.svg', `${out}/img/mark-on-blue.svg`);
cpSync('assets/icon/icon-32.png', `${out}/favicon.png`);
for (const f of ['popup-reminder', 'popup-soon', 'popup-final', 'popup-started', 'popover', 'settings-calendars']) {
  for (const t of ['light', 'dark']) cpSync(`docs/images/${f}-${t}.png`, `${out}/img/${f}-${t}.png`);
}
for (const s of ['base-normal', 'base-soon', 'base-urgent', 'joined', 'quiet']) {
  cpSync(`docs/images/tray-${s}.png`, `${out}/img/tray-${s}.png`);
}
writeFileSync(`${out}/CNAME`, DOMAIN + '\n');
writeFileSync(`${out}/.nojekyll`, '');
console.log('site built in', out);
