// Small DevTools-protocol helper (Node 22, global WebSocket).
const fs = require('fs');
const { execFileSync } = require('child_process');
const PORT = process.env.EDGE_PORT || 4470;
// Everything the harness writes goes here: pid files, results.
const OUT = process.env.MEMTEST_DIR || require('path').join(process.cwd(), 'memtest-out');
require('fs').mkdirSync(OUT + '/results', { recursive: true });
async function targets() { return await (await fetch(`http://127.0.0.1:${PORT}/json`)).json(); }
async function connect(match) {
  const list = await targets();
  const page = list.find(t => t.type === 'page' && (match ? t.url.startsWith(match) : true));
  if (!page) throw new Error('no page ' + match);
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });
  let id = 0; const pending = {}; const events = [];
  ws.onmessage = m => { const d = JSON.parse(m.data); if (d.id && pending[d.id]) { pending[d.id](d); delete pending[d.id]; } else if (d.method) events.push(d); if (d.method && ws.onevent) ws.onevent(d); };
  const send = (method, params = {}) => new Promise((res, rej) => { const i = ++id; pending[i] = d => d.error ? rej(new Error(method + ': ' + JSON.stringify(d.error))) : res(d.result); ws.send(JSON.stringify({ id: i, method, params })); });
  const ev = async (expr) => { const r = await send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) return 'EXC ' + JSON.stringify(r.exceptionDetails).slice(0, 300); return r.result.value; };
  return { ws, send, ev, events, close: () => ws.close(), id: page.id };
}
const sleep = ms => new Promise(r => setTimeout(r, ms));
// Process table of my own programs: the engine and its children, and my own Edge.
function procs() {
  const out = execFileSync('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', __dirname + '/procs.ps1', OUT], { encoding: 'utf8', maxBuffer: 1 << 24 });
  return JSON.parse(out);
}
module.exports = { connect, sleep, procs, targets, OUT };
