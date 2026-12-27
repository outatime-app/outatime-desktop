// node render.mjs [filter]: out/boards.json for Penpot, ../screens/**.svg and .png references.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { boards } from './boards.mjs';
import { toSvg } from './kit.mjs';
import { open } from './browser.mjs';
const only = process.argv[2] && new RegExp(process.argv[2], 'i');
const slug = (s) => s.toLowerCase().replace(/&/g, 'and').replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
const all = boards(); const seen = new Set();
for (const b of all) { b.file = `${slug(b.page)}/${slug(b.name)}`; if (seen.has(b.file)) throw new Error('duplicate ' + b.file); seen.add(b.file); }
mkdirSync(new URL('./out/', import.meta.url), { recursive: true });
writeFileSync(new URL('./out/boards.json', import.meta.url), JSON.stringify(all.map(({ warn, grp, ...b }) => b)));
const todo = [];
for (const b of all) {
  if (b.warn) console.log('WARN', b.file, [...new Set(b.warn)].join(' | '));
  if (only && !only.test(b.file)) continue;
  const svg = toSvg(b), url = new URL(`../screens/${b.file}.svg`, import.meta.url), png = new URL(`../screens/${b.file}.png`, import.meta.url);
  if (existsSync(png) && existsSync(url) && readFileSync(url, 'utf8') === svg) continue; // unchanged
  todo.push({ b, svg, url, png });
}
const total = todo.length;
await Promise.all(Array.from({ length: Math.min(4, Math.ceil(total / 4)) }, async () => {
  const br = await open();
  for (let j; (j = todo.pop());) { mkdirSync(new URL('./', j.url), { recursive: true }); writeFileSync(j.png, await br.shot(j.svg, j.b.w, j.b.h, j.b.scale ?? 1)); writeFileSync(j.url, j.svg); }
  await br.close();
}));
console.log(all.length, 'boards,', total, 'drawn'); process.exit(0);
