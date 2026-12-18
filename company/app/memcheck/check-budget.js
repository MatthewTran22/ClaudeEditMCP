// The memory budget as a check: fails (exit 1) when a number of a run is over its limit.
//   node check-budget.js <TAG>        (reads $MEMTEST_DIR/results/<TAG>-*.json, made by scenario.sh)
// The numbers are in budget.json. They count what is OURS: the page's renderer process, the engine and the
// programs it starts. The rest of a window (WebView2's browser, GPU and helper processes) is the floor of
// any window with any page; `floor-blank` measures it (snap.js floor-blank on a blank page of the engine).
const fs = require('fs');
const path = require('path');
const { OUT } = require('./cdp');
const budget = JSON.parse(fs.readFileSync(path.join(__dirname, 'budget.json'), 'utf8'));
const tag = process.argv[2] || 'run';
const mb = n => Math.round(n / 1048576);
const read = name => { const f = path.join(OUT, 'results', `${tag}-${name}.json`); return fs.existsSync(f) ? JSON.parse(fs.readFileSync(f, 'utf8')) : null; };
const part = (r, role) => (r.procs || []).filter(p => p.role === role).reduce((a, p) => a + p.ws, 0);
const ours = r => ({
  page: mb(part(r, 'edge:PAGE-renderer')),
  engine: mb(part(r, 'engine')),
  ffmpeg: (r.procs || []).filter(p => p.role === 'child:ffmpeg.exe').length,
  ffmpegMb: mb((r.procs || []).filter(p => p.role === 'child:ffmpeg.exe').reduce((a, p) => a + p.ws, 0)),
  whisper: (r.procs || []).filter(p => /whisper/i.test(p.role)).length,
  videos: ((r.pageGC || r.page).videos || []).filter(v => v.src).length,
});
const fails = []; const lines = [];
const check = (what, value, limit, unit = 'MB') => { const ok = value <= limit; lines.push(`${ok ? 'ok  ' : 'FAIL'} ${what}: ${value} ${unit} (limit ${limit})`); if (!ok) fails.push(what); };
const phases = { idle: ['0-loaded', '6-idle10min'], busy: ['2-played', '3-50edits', '4-50undos'] };
for (const n of phases.idle) { const r = read(n); if (!r) { lines.push(`skip ${n}: no result`); continue; } const o = ours(r);
  check(`idle (${n}) page renderer`, o.page, budget.idle.page_mb); check(`idle (${n}) engine`, o.engine, budget.idle.engine_mb);
  check(`idle (${n}) ffmpeg programs`, o.ffmpeg, budget.idle.ffmpeg_programs, 'programs'); check(`idle (${n}) whisper programs`, o.whisper, 0, 'programs'); }
const six = read('6-idle10min');
if (six) check('idle after 10 min: video elements with a file open', ours(six).videos, budget.idle.videos_open, 'elements');
for (const n of phases.busy) { const r = read(n); if (!r) { lines.push(`skip ${n}: no result`); continue; } const o = ours(r);
  check(`busy (${n}) page renderer`, o.page, budget.busy.page_mb); check(`busy (${n}) engine`, o.engine, budget.busy.engine_mb);
  check(`busy (${n}) video elements`, o.videos, budget.busy.videos_open, 'elements'); check(`busy (${n}) whisper programs`, o.whisper, 0, 'programs'); }
const five = read('5-idle5min');
if (five && six) { check('growth between minute 5 and 10 idle: page', ours(six).page - ours(five).page, budget.no_growth.page_mb); check('growth between minute 5 and 10 idle: engine', ours(six).engine - ours(five).engine, budget.no_growth.engine_mb); }
const loaded = read('0-loaded'), floor = read('floor-blank');
if (loaded && floor) { const all = r => mb((r.procs || []).filter(p => p.role.startsWith('edge:') && !p.role.includes('other-renderer')).reduce((a, p) => a + p.ws, 0)) + ours(r).engine; const over = all(loaded) - all(floor); lines.push(`info whole app idle ${all(loaded)} MB; floor (blank page + engine) ${all(floor)} MB; ours above the floor ${over} MB`); check('idle: whole app above the floor', over, budget.idle.above_floor_mb); }
const lf = path.join(OUT, `${tag}-listeners.txt`);
if (fs.existsSync(lf)) { const m = /keydown=(\d+)/.exec(fs.readFileSync(lf, 'utf8')); if (m) check('keydown listeners left on the window after 50 edits and 50 undos', Number(m[1]), budget.window_keydown_listeners, 'listeners'); }
console.log(lines.join('\n')); console.log(fails.length ? `\nOVER BUDGET: ${fails.length}` : '\nwithin budget'); process.exit(fails.length ? 1 : 0);
