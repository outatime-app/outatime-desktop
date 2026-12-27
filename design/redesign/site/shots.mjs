// node shots.mjs <address> : pictures of the page, wide and phone, light and dark, in ../screens/r7-site.
import { writeFileSync, mkdirSync } from 'node:fs';
import { open } from '../tool/browser.mjs';
const base = process.argv[2] ?? 'http://127.0.0.1:8770/', out = new URL('../screens/r7-site/', import.meta.url); mkdirSync(out, { recursive: true });
const b = await open();
for (const [name, url, w] of [['01-home', '', 1280], ['02-home-phone', '', 390], ['03-privacy', 'privacy/', 1280], ['04-home-320', '', 320]]) for (const t of ['light', 'dark']) {
  await b.send('Emulation.setDeviceMetricsOverride', { width: w, height: 900, deviceScaleFactor: 1, mobile: false });
  await b.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: t }] });
  await b.send('Page.navigate', { url: base + url }); await new Promise((r) => setTimeout(r, 600));
  await b.run(`document.querySelectorAll('img').forEach(i=>i.loading='eager'); Promise.all([...document.images].map(i=>i.complete?0:new Promise(r=>{i.onload=i.onerror=r}))).then(()=>document.fonts.ready).then(()=>0)`);
  const h = await b.run('document.documentElement.scrollHeight'), bad = await b.run(`JSON.stringify({ wide: document.documentElement.scrollWidth, broken: [...document.images].filter(i=>!i.naturalWidth).length, fonts: [...document.fonts].filter(f=>f.status==='error').length })`);
  console.log(name, t, w, h, bad);
  if (w === 320) continue;
  await b.send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  writeFileSync(new URL(`${name}-${t}.png`, out), Buffer.from((await b.send('Page.captureScreenshot', { format: 'png' })).result.data, 'base64'));
}
await b.close();
