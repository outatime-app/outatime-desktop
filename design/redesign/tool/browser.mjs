// Headless Edge (or Chrome) through its debugging port: measures and draws with the real fonts.
import { spawn } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
const EXE = process.env.BROWSER_EXE ?? 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';
const CSS = 'https://fonts.googleapis.com/css2?family=Barlow+Condensed:wght@500;600;700&family=Barlow:wght@400;500;600;700&family=Racing+Sans+One&display=block';
export async function open() {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'ot-design-')), port = 9333 + Math.floor(Math.random() * 500);
  const proc = spawn(EXE, ['--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${dir}`, '--no-first-run', '--hide-scrollbars', 'about:blank'], { stdio: 'ignore' });
  let page; for (let i = 0; i < 80 && !page; i++) { await new Promise((r) => setTimeout(r, 150)); try { page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === 'page'); } catch {} }
  const ws = new WebSocket(page.webSocketDebuggerUrl); await new Promise((r) => { ws.onopen = r; });
  let id = 0; const wait = new Map(); ws.onmessage = (m) => { const d = JSON.parse(m.data); if (wait.has(d.id)) { wait.get(d.id)(d); wait.delete(d.id); } };
  const send = (method, params = {}) => new Promise((r) => { wait.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  const run = async (expression) => { const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }); if (r.result.exceptionDetails) throw new Error(JSON.stringify(r.result.exceptionDetails)); return r.result.result.value; };
  await run(`document.body.style.margin=0; new Promise(r=>{const l=document.createElement('link');l.rel='stylesheet';l.href=${JSON.stringify(CSS)};l.onload=r;document.head.append(l)}).then(()=>Promise.all([...document.fonts].map(f=>f.load()))).then(()=>document.fonts.size)`);
  await send('Emulation.setDefaultBackgroundColorOverride', { color: { r: 0, g: 0, b: 0, a: 0 } });
  return { send, run, async shot(svg, w, h, scale = 1) {
    await send('Emulation.setDeviceMetricsOverride', { width: Math.ceil(w), height: Math.ceil(h), deviceScaleFactor: scale, mobile: false });
    await run(`document.body.innerHTML=${JSON.stringify(svg)}; document.body.firstChild.style.display='block'; new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))`);
    return Buffer.from((await send('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: w, height: h, scale: 1 } })).result.data, 'base64');
  }, async close() { await send('Browser.close').catch(() => {}); proc.kill(); } };
}
