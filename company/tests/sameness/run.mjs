// Preview against export: the same frames of a test project drawn by the page and by the export.
//
//   node company/tests/sameness/run.mjs --engine <editor-dev-claude.exe> --web <built page folder>
//        [--scenes <folder for the founder's scene pictures>] [--out <work folder>] [--only name,name] [--chrome <chrome.exe>] [--port 4444] [--keep]
//
// What it does (headless, muted, nothing visible, no sound):
//  1. `cargo test -p editor-media --test sameness -- --ignored make_the_sameness_project` writes a project:
//     a 10 s test pattern (colour bars with a grid), a second file, a crop and five split screens, and
//     frames.json (the frames to compare). Skipped with --project <folder> if you already have one.
//  2. starts the engine on that project, exports the edit at 1280x720 (the real export), and cuts the
//     frames out of the exported file with ffmpeg.
//  3. opens the page in headless Chrome, puts the playhead on each frame with the keyboard, takes a
//     picture of the stage at 1280x720.
//  4. compares: the share of pixels where any colour differs by more than 32/255 (edges, codec and
//     resampling make a few), and the mean difference. PASS needs at most 6% off and a mean under 6.
// It writes <out>/report.md and, for each frame, export, preview and a difference picture (png).
//
// Needs: node 22 (global WebSocket, fetch), ffmpeg on the PATH, Chrome. Ports: --port and --port + 1.
// Everything it starts it stops, children first.

import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const args = Object.fromEntries(
  process.argv.slice(2).reduce((all, a, i, list) => {
    if (a.startsWith('--')) all.push([a.slice(2), list[i + 1]?.startsWith('--') || list[i + 1] === undefined ? true : list[i + 1]]);
    return all;
  }, []),
);
const port = Number(args.port ?? 4444);
const out = path.resolve(args.out ?? 'sameness-out');
const engineExe = args.engine;
const web = args.web;
const chromeExe = args.chrome ?? 'C:/Program Files/Google/Chrome/Application/chrome.exe';
if (!engineExe || !web) {
  console.error('give --engine <editor-dev-claude.exe> and --web <built page folder>');
  process.exit(2);
}
const W = 1280, H = 720;
const MAX_SHARE = 0.06, MAX_MEAN = 6, STEP = 32;
const children = [];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function stopAll() {
  for (const c of children) {
    try {
      spawnSync('taskkill', ['/PID', String(c.pid), '/T', '/F'], { stdio: 'ignore' });
    } catch {}
  }
}
process.on('exit', stopAll);
process.on('SIGINT', () => process.exit(1));

fs.mkdirSync(out, { recursive: true });
const projectFolder = args.project ? path.resolve(args.project) : path.join(out, 'project-root');
if (!args.project) {
  const made = spawnSync('cargo', ['test', '-p', 'editor-media', '--test', 'sameness', '--', '--ignored', 'make_the_sameness_project'], {
    env: { ...process.env, SAMENESS_OUT: projectFolder },
    cwd: path.resolve(import.meta.dirname, '../../app'),
    stdio: 'inherit',
    shell: true,
  });
  if (made.status !== 0) process.exit(made.status ?? 1);
}
const only = typeof args.only === 'string' ? args.only.split(',') : null;
const frames = JSON.parse(fs.readFileSync(path.join(projectFolder, 'frames.json'), 'utf8')).filter((f) => !only || only.includes(f.name));

// ---- the engine ----
const base = `http://127.0.0.1:${port}`;
const engine = spawn(engineExe, ['--port', String(port), '--home', path.join(out, 'home'), '--project', path.join(projectFolder, 'project'), '--web', web, '--key', 'dev'], { stdio: ['ignore', fs.openSync(path.join(out, 'engine.log'), 'w'), 'inherit'], env: { ...process.env, EDITOR_TRACE: '1' } });
children.push(engine);
let cookie = '';
for (let i = 0; i < 60 && !cookie; i++) {
  await sleep(500);
  try {
    const r = await fetch(`${base}/?key=dev`, { redirect: 'manual' });
    cookie = (r.headers.getSetCookie?.()[0] ?? '').split(';')[0];
  } catch {}
}
if (!cookie) throw new Error('the engine did not start');
const api = async (body) =>
  (await fetch(`${base}/api`, { method: 'POST', headers: { 'content-type': 'application/json', cookie, origin: base }, body: JSON.stringify(body) })).json();

// ---- the export ----
// The real export, a few frames at each place (a whole 10 s export in a debug build takes minutes). The
// first frame of each piece is the frame asked for.
const exportFolder = path.join(out, 'export');
fs.mkdirSync(exportFolder, { recursive: true });
const rgb = (cmd) =>
  spawnSync('ffmpeg', ['-v', 'error', '-nostdin', ...cmd, '-frames:v', '1', '-vf', `scale=${W}:${H}`, '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'], { maxBuffer: 64 * 1024 * 1024 }).stdout;
const exported = [];
for (const f of frames) {
  const from = Math.round(f.seconds * 30);
  console.error('exporting', f.name);
  const started = await api({ Export: { order: { timelines: [1], name: f.name, folder: exportFolder, size: 'SameAsVideo', without_missing: false, stretch: { from, to: from + 6 }, upscale: false } } });
  if (started.Err) throw new Error(JSON.stringify(started.Err));
  let file = null;
  for (let i = 0; i < 240 && !file; i++) {
    await sleep(500);
    const all = (await api('Everything')).Ok.Everything;
    const job = all.jobs.filter((j) => j.kind.Export).pop();
    if (job?.state?.Failed) throw new Error('export failed: ' + JSON.stringify(job.state));
    if (job?.state?.Done) file = job.state.Done.file;
  }
  if (!file) throw new Error('the export of ' + f.name + ' did not finish');
  exported.push(rgb(['-i', file]));
}

// ---- the page ----
const profile = path.join(out, 'chrome');
fs.rmSync(profile, { recursive: true, force: true });
const chrome = spawn(chromeExe, ['--headless=new', '--mute-audio', `--remote-debugging-port=${port + 1}`, `--user-data-dir=${profile}`, '--autoplay-policy=no-user-gesture-required', `--window-size=1700,1000`, 'about:blank'], { stdio: 'ignore' });
children.push(chrome);
let target;
for (let i = 0; i < 60 && !target; i++) {
  await sleep(500);
  try {
    target = (await (await fetch(`http://127.0.0.1:${port + 1}/json`)).json()).find((t) => t.type === 'page');
  } catch {}
}
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let nextId = 0;
const waiting = {};
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.id && waiting[d.id]) waiting[d.id](d);
};
const cdp = (method, params = {}) => new Promise((r) => { const id = ++nextId; waiting[id] = r; ws.send(JSON.stringify({ id, method, params })); });
const key = async (name, code, vk, modifiers = 0) => {
  await cdp('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: name, code, windowsVirtualKeyCode: vk, modifiers });
  await cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: name, code, windowsVirtualKeyCode: vk, modifiers });
};
await cdp('Emulation.setDeviceMetricsOverride', { width: 1700, height: 1000, deviceScaleFactor: 1, mobile: false });
await cdp('Page.navigate', { url: `${base}/?key=dev` });
await sleep(6000);

const previews = [];
for (const f of frames) {
  await key('Home', 'Home', 36);
  const whole = Math.floor(f.seconds);
  for (let i = 0; i < whole; i++) await key('ArrowRight', 'ArrowRight', 39, 8); // Shift: a second
  for (let i = 0; i < Math.round((f.seconds - whole) * 30); i++) await key('ArrowRight', 'ArrowRight', 39);
  await sleep(1500); // the video seeks, the pictures arrive
  for (let i = 0; i < 40; i++) {
    const ready = (await cdp('Runtime.evaluate', { expression: '[...document.querySelectorAll(".stagefit video")].every(v => v.readyState >= 2 && !v.seeking) && !document.querySelector(".stagefit .missing")', returnByValue: true })).result.result.value;
    if (ready) break;
    await sleep(500);
  }
  await sleep(400);
  const rect = (await cdp('Runtime.evaluate', { expression: 'JSON.stringify(document.querySelector(".stagefit .frame").getBoundingClientRect())', returnByValue: true })).result.result.value;
  const r = JSON.parse(rect);
  const shot = await cdp('Page.captureScreenshot', { format: 'png', clip: { x: r.x, y: r.y, width: r.width, height: r.height, scale: W / r.width } });
  const png = path.join(out, `${f.name}.preview.png`);
  fs.writeFileSync(png, Buffer.from(shot.result.data, 'base64'));
  previews.push(spawnSync('ffmpeg', ['-v', 'error', '-nostdin', '-i', png, '-vf', `scale=${W}:${H}`, '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'], { maxBuffer: 64 * 1024 * 1024 }).stdout);
}
ws.close();

// ---- the comparison ----
const rows = [];
let failed = false;
frames.forEach((f, i) => {
  const a = exported[i], b = previews[i];
  let off = 0, sum = 0;
  const diff = Buffer.alloc(a.length);
  for (let p = 0; p < a.length; p += 3) {
    let worst = 0;
    for (let c = 0; c < 3; c++) {
      const d = Math.abs(a[p + c] - b[p + c]);
      sum += d;
      worst = Math.max(worst, d);
      diff[p + c] = Math.min(255, d * 4);
    }
    if (worst > STEP) off++;
  }
  const share = off / (a.length / 3), mean = sum / a.length;
  const pass = share <= MAX_SHARE && mean <= MAX_MEAN;
  failed ||= !pass;
  rows.push(`| ${f.name} | ${f.seconds} | ${(share * 100).toFixed(2)}% | ${mean.toFixed(2)} | ${pass ? 'PASS' : 'FAIL'} |`);
  for (const [name, buf] of [['export', a], ['diff', diff]]) {
    const raw = path.join(out, `${f.name}.${name}.rgb`);
    fs.writeFileSync(raw, buf);
    spawnSync('ffmpeg', ['-v', 'error', '-y', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-s', `${W}x${H}`, '-i', raw, path.join(out, `${f.name}.${name}.png`)]);
    fs.rmSync(raw);
  }
});
const report = [`# Sameness: preview against export`, '', `Tolerance: at most ${MAX_SHARE * 100}% of the pixels differ by more than ${STEP}/255 in any colour, and a mean difference under ${MAX_MEAN}/255.`, '', '| frame | second | pixels off | mean | |', '|---|---|---|---|---|', ...rows, ''].join('\n');
fs.writeFileSync(path.join(out, 'report.md'), report);
// For people to look at (with --scenes <folder>): the founder's scene, page on the left and export on the
// right, and six consecutive frames of it (top row the page, bottom row the export).
if (args.scenes && args.scenes !== true) {
  fs.mkdirSync(args.scenes, { recursive: true });
  const png = (name, kind) => path.join(out, `${name}.${kind}.png`);
  spawnSync('ffmpeg', ['-v', 'error', '-y', '-i', png('founders_scene', 'preview'), '-i', png('founders_scene', 'export'), '-filter_complex', 'hstack=inputs=2', path.join(args.scenes, 'founders-scene.png')]);
  const names = ['founders_scene', ...[1, 2, 3, 4, 5].map((n) => `founders_scene_${n}`)];
  const inputs = ['preview', 'export'].flatMap((kind) => names.flatMap((n) => ['-i', png(n, kind)]));
  spawnSync('ffmpeg', ['-v', 'error', '-y', ...inputs, '-filter_complex', '[0][1][2][3][4][5]hstack=inputs=6[a];[6][7][8][9][10][11]hstack=inputs=6[b];[a][b]vstack,scale=1920:-1', path.join(args.scenes, 'scene-strip.png')]);
}
console.log(report);
process.exit(failed ? 1 : 0);
