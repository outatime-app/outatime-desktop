// Serves this folder to the Penpot plugin (localhost only): node serve.mjs
import http from 'node:http';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), 'out');
http.createServer(async (q, r) => {
  const cors = { 'Access-Control-Allow-Origin': '*', 'Access-Control-Allow-Headers': '*', 'Access-Control-Allow-Private-Network': 'true' };
  if (q.method === 'OPTIONS') { r.writeHead(204, cors); return r.end(); }
  const f = path.resolve(root, '.' + decodeURIComponent(q.url.split('?')[0]));
  if (!f.startsWith(root + path.sep)) { r.writeHead(403, cors); return r.end(); }
  try { const b = await readFile(f); r.writeHead(200, { ...cors, 'Content-Type': 'application/json' }); r.end(b); }
  catch { r.writeHead(404, cors); r.end(); }
}).listen(8765, '127.0.0.1', () => console.log('http://127.0.0.1:8765'));
