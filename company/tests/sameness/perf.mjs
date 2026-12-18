// What the page costs per frame while several characters move (slice P2).
//
//   node company/tests/sameness/perf.mjs --engine <exe> --web <page folder> --project <folder made by run.mjs, project-root/project> [--port 4448]
//
// Opens the project that run.mjs made, plays 2.5 s of the "crowd" scene (four characters shaking, sweating,
// bouncing, bobbing, crying and walking) and reports: the time the page's own drawing took for each moment
// (the page counts it itself: `data-stage-ms` is "mean/worst/count" for each 30 moments), and the gaps
// between the browser's animation frames. Headless, muted. Use a page built with optimisation for numbers
// that mean something (a debug wasm is several times slower).
import { spawn, spawnSync } from 'node:child_process';
import path from 'node:path';

const args = Object.fromEntries(process.argv.slice(2).reduce((all, a, i, l) => (a.startsWith('--') ? [...all, [a.slice(2), l[i + 1]]] : all), []));
const port = Number(args.port ?? 4448);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const kids = [];
process.on('exit', () => kids.forEach((c) => spawnSync('taskkill', ['/PID', String(c.pid), '/T', '/F'], { stdio: 'ignore' })));
const home = path.join(path.dirname(path.resolve(args.project)), `perf-home-${port}`);
const engine = spawn(args.engine, ['--port', String(port), '--home', home, '--project', path.resolve(args.project), '--web', path.resolve(args.web), '--key', 'dev'], { stdio: 'ignore' });
kids.push(engine);
const chrome = spawn(args.chrome ?? 'C:/Program Files/Google/Chrome/Application/chrome.exe', ['--headless=new', '--mute-audio', `--remote-debugging-port=${port + 1}`, `--user-data-dir=${home}-chrome`, '--window-size=1700,1000', '--autoplay-policy=no-user-gesture-required', 'about:blank'], { stdio: 'ignore' });
kids.push(chrome);
let target;
for (let i = 0; i < 60 && !target; i++) {
  await sleep(500);
  try { target = (await (await fetch(`http://127.0.0.1:${port + 1}/json`)).json()).find((t) => t.type === 'page'); } catch {}
}
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0; const waiting = {};
ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id && waiting[d.id]) waiting[d.id](d); };
const cdp = (method, params = {}) => new Promise((r) => { const i = ++id; waiting[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
const key = async (name, code, vk, modifiers = 0) => {
  await cdp('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: name, code, windowsVirtualKeyCode: vk, modifiers });
  await cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: name, code, windowsVirtualKeyCode: vk, modifiers });
};
await cdp('Emulation.setDeviceMetricsOverride', { width: 1700, height: 1000, deviceScaleFactor: 1, mobile: false });
await cdp('Page.navigate', { url: `http://127.0.0.1:${port}/?key=dev` });
await sleep(8000);
await key('Home', 'Home', 36);
for (let i = 0; i < 26; i++) await key('ArrowRight', 'ArrowRight', 39, 8);
await sleep(3000);
await key(' ', 'Space', 32);
const probe = `new Promise((resolve) => {
  const gaps = []; let last = performance.now(); const samples = []; const end = last + 2500;
  const step = (t) => { gaps.push(t - last); last = t; const s = document.documentElement.dataset.stageMs; if (s && samples[samples.length - 1] !== s) samples.push(s); if (t < end) requestAnimationFrame(step); else resolve(JSON.stringify({ gaps, samples })); };
  requestAnimationFrame(step);
})`;
const got = JSON.parse((await cdp('Runtime.evaluate', { expression: probe, awaitPromise: true, returnByValue: true })).result.result.value);
await key(' ', 'Space', 32);
const gaps = got.gaps.slice(2).sort((a, b) => a - b);
const mean = gaps.reduce((a, b) => a + b, 0) / gaps.length;
const p95 = gaps[Math.floor(gaps.length * 0.95)];
const over = gaps.filter((g) => g > 20).length;
console.log(JSON.stringify({ frames: gaps.length, meanGapMs: +mean.toFixed(2), fps: +(1000 / mean).toFixed(1), p95GapMs: +p95.toFixed(1), gapsOver20ms: over, stageMs_mean_worst_count: got.samples }, null, 1));
ws.close();
process.exit(0);
