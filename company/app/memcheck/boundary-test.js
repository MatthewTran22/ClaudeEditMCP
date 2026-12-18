// "No stop at a boundary": plays raw footage across 10 boundaries of 2 minutes, plays a reel whose clips each
// cross one, and jumps to unseen places. Fails (exit 1) when the picture freezes, the sound has a gap or a
// jump is slow. Needs the engine with the test project (a second edit "Cross", see MEMORY.md) and Edge.
//   node boundary-test.js raw|reel|jumps|audio|all [label]   (limits: budget.json, "stops")
const fs = require('fs'); const { connect, sleep, OUT } = require('./cdp'); const { key, click } = require('./act'); const { analyze, audioGaps, waits } = require('./stops');
const B = JSON.parse(fs.readFileSync(require('path').join(__dirname, 'budget.json'), 'utf8')).stops;
const LIMITS = { freezeMs: B.freeze_ms, audioGapMs: B.audio_gap_ms, jumpMs: B.jump_ms, soundMs: B.sound_after_jump_ms, waits: B.waits };
const ruler = Number(process.env.RULER_Y) || 546; // y of the ruler: 546 in the old layout, 612 in a 1600x900 window of the one-edit screen
const clock = async c => { const t = await c.ev(`(document.body.innerText.match(/\\d+:\\d\\d:\\d\\d\\.\\d\\d/)||[])[0]`); if (!t) return null; const [h, m, s] = t.split(':'); return Number(h) * 3600 + Number(m) * 60 + Number(s); };
const mark = (c, n) => c.ev(`window.__mem.mark(${JSON.stringify(n)})`);
const results = []; const fails = [];
const report = (name, r, extra = {}) => { const ok = r.worstFreezeMs <= LIMITS.freezeMs && r.audioWorstGapMs <= LIMITS.audioGapMs && r.waits <= LIMITS.waits; results.push({ name, ...r, ...extra, ok }); if (!ok) fails.push(name); console.log((ok ? 'ok   ' : 'FAIL ') + name, JSON.stringify({ ...r, ...extra })); };
async function play(c, seconds, onTick) { await c.ev('window.__mem.start()'); await key(c, ' '); const t0 = await c.ev('performance.now()'); for (let i = 0; i < seconds; i++) { await sleep(1000); if (onTick) await onTick(i); } await key(c, ' '); await sleep(300); const rec = await c.ev('JSON.stringify(window.__mem.stop())').then(JSON.parse); if (process.env.KEEP) fs.writeFileSync(`${OUT}/results/rec-${Date.now()}.json`, JSON.stringify(rec)); return { rec, t0 }; }
const summary = (rec, from) => { const t1 = rec.frames[rec.frames.length - 1][0]; const p = analyze(rec, from + 700, t1 - 400, 50); const a = audioGaps(rec); const w = waits(rec, from + 700, t1 - 400); return { worstFreezeMs: p.worstFreezeMs, freezes: p.freezes.slice(0, 3), audioWorstGapMs: a.worstGapMs, audioLate: a.lateStarts, audioPieces: a.pieces, waits: w.length }; };
// The second of the FILE that the raw footage shows now (a window starts at its number times 120).
const where = c => c.ev(`(()=>{const v=document.querySelector('video.direct');if(!v)return null;const m=/window\\/(\\d+)/.exec(v.currentSrc);return (m?Number(m[1])*120:0)+v.currentTime;})()`);
async function raw(c) {
  await c.ev(`[...document.querySelectorAll('*')].find(e => e.children.length === 0 && e.textContent.trim() === 'Edit 1')?.click()`); await sleep(1000);
  await key(c, 'Home'); await sleep(500);
  for (let i = 0; i < (Number(process.env.BOUNDS) || 10); i++) {
    // Click in the raw footage until the place is 6 to 30 s before a 2-minute mark of the file.
    let at = null, left = 0;
    for (let tries = 0; tries < 40; tries++) {
      await click(c, 700 + Math.floor(Math.random() * 850), ruler); await sleep(1400);
      at = await where(c); if (at === null) continue; left = 120 - (at % 120); if (left >= 6 && left <= 30) break;
    }
    const { rec, t0 } = await play(c, Math.ceil(left) + 8); report(`raw boundary ${i + 1} (file second ${Math.round(at)}, mark in ${left.toFixed(1)} s)`, summary(rec, t0));
  }
}
async function reel(c) {
  await c.ev(`[...document.querySelectorAll('*')].find(e => e.children.length === 0 && e.textContent.trim() === 'Cross')?.click()`); await sleep(1500);
  await key(c, 'Home'); await sleep(1000);
  const { rec, t0 } = await play(c, 12 * 30 - 6); // 12 clips of 30 s, each one crosses a boundary in its middle
  const whole = summary(rec, t0); report('reel of 12 clips that cross 2-minute boundaries', whole, { videosLogged: rec.log.filter(e => e[1] === 'loadstart').length });
}
async function jumps(c) {
  const times = [];
  for (let i = 0; i < (Number(process.env.BOUNDS) || 10); i++) {
    await c.ev('window.__mem.start()'); await mark(c, 'click'); const x = 700 + Math.floor(Math.random() * 850); await click(c, x, ruler); await sleep(2500);
    const rec = await c.ev('JSON.stringify(window.__mem.stop())').then(JSON.parse); const t = rec.log.find(e => e[1] === 'MARK')[0];
    const done = rec.log.find(e => e[0] > t && ['seeked', 'loadeddata'].includes(e[1])); times.push(done ? Math.round(done[0] - t) : 9999);
  }
  const sorted = times.slice().sort((a, b) => a - b); const med = sorted[5], worst = sorted[9]; const ok = med <= LIMITS.jumpMs;
  results.push({ name: 'jumps to unseen places (ms)', times, median: med, worst, ok }); if (!ok) fails.push('jumps'); console.log((ok ? 'ok   ' : 'FAIL ') + 'jumps to unseen places: ' + times.join(' ') + ' ms, median ' + med);
}

// Sound after a jump while playing: how long until the first piece is scheduled to play (or, in raw footage,
// until the video plays), against the picture; and how long the engine took to answer each sound request.
async function audiojumps(c) {
  await c.ev(`[...document.querySelectorAll('*')].find(e => e.children.length === 0 && e.textContent.trim() === 'Edit 1')?.click()`); await sleep(1000);
  await key(c, 'Home'); await sleep(600);
  await c.ev('window.__mem.start()'); await key(c, ' '); await sleep(4000);
  let reelX = 300; const rows = [];
  const kinds = ['same clip', 'next clip', 'far in the reel', 'into raw footage', 'back where it was', 'far in the reel', 'back where it was', 'into raw footage', 'slow drag of the playhead', 'back where it was'];
  for (const kind of kinds) {
    let x; let what = null;
    if (kind === 'slow drag of the playhead') { for (const t of ['mouseMoved', 'mousePressed']) await c.send('Input.dispatchMouseEvent', { type: t, x: 150, y: ruler, button: 'left', buttons: 1, clickCount: 1 }); for (let i = 1; i <= 50; i++) { if (i === 50) await mark(c, kind); await c.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 150 + i * 6, y: ruler, button: 'left', buttons: 1 }); await sleep(100); } await c.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: 450, y: ruler, button: 'left', clickCount: 1 }); reelX = 450; }
    else if (kind === 'same clip') { await mark(c, kind); await key(c, 'ArrowRight', 8); }
    else { x = kind === 'next clip' ? reelX + 12 : kind === 'far in the reel' ? 100 + Math.floor(Math.random() * 560) : kind === 'into raw footage' ? 720 + Math.floor(Math.random() * 800) : reelX; await mark(c, kind); await click(c, x, ruler); if (kind !== 'into raw footage') reelX = x; }
    await sleep(4500);
  }
  await key(c, ' '); await sleep(300);
  const rec = await c.ev('JSON.stringify(window.__mem.stop())').then(JSON.parse); const sounds = await c.ev('JSON.stringify(window.__mem.sounds(0))').then(JSON.parse);
  const marks = rec.log.filter(e => e[1] === 'MARK');
  for (const m of marks) {
    const t = m[0], ctx0 = m[3];
    const picture = rec.log.find(e => e[0] > t && ['seeked', 'loadeddata', 'playing'].includes(e[1])); const piece = rec.audio.find(a => a[0] > t && a[2] >= ctx0 - 0.05); // the first piece the mixer schedules; whether the source is quiet there is the recording's business
    const video = rec.log.find(e => e[0] > t && e[0] < t + 3000 && e[1] === 'playing'); const raw = m[2].includes('raw');
    const asked = sounds.filter(s => s[0] >= t - 50 && s[0] <= t + 4500); const slowest = asked.length ? Math.max(...asked.map(s => s[1])) : 0;
    const soundMs = raw ? (video ? Math.round(video[0] - t) : 0) : piece ? Math.round((piece[2] - ctx0) * 1000) : 9999;
    const pictureMs = picture ? Math.round(picture[0] - t) : 9999;
    const ok = soundMs <= pictureMs + LIMITS.jumpMs && soundMs <= LIMITS.soundMs; const silent = rec.audio.filter(a => a[0] > t && a[0] < t + 4500 && a[4] < 0.001).length; rows.push({ jump: m[2], pictureMs, soundMs, silentPiecesInFirst4s: silent, slowestSoundRequestMs: slowest, requests: asked.length, ok });
    if (!ok) fails.push('sound after: ' + m[2]);
    console.log((ok ? 'ok   ' : 'FAIL ') + `sound after a jump (${m[2]}): picture ${pictureMs} ms, sound ${soundMs} ms, slowest sound request ${slowest} ms (${asked.length} asked)`);
  }
  results.push({ name: 'sound after jumps', rows });
}
(async () => {
  const mode = process.argv[2] || 'all'; const c = await connect('http://127.0.0.1:' + (process.env.ENGINE_PORT || 4460)); if (process.env.VIEW_W) await c.send('Emulation.setDeviceMetricsOverride', { width: Number(process.env.VIEW_W), height: Number(process.env.VIEW_H || 900), deviceScaleFactor: 1, mobile: false });
  if (mode === 'raw' || mode === 'all') await raw(c);
  if (mode === 'jumps' || mode === 'all') await jumps(c);
  if (mode === 'reel' || mode === 'all') await reel(c);
  if (mode === 'audio' || mode === 'all') await audiojumps(c);
  fs.writeFileSync(`${OUT}/results/${process.argv[3] || 'boundary'}-${mode}.json`, JSON.stringify(results, null, 1));
  console.log(fails.length ? `\nSTOPS FOUND: ${fails.join(', ')}` : '\nno stop at any boundary'); c.close(); process.exit(fails.length ? 1 : 0);
})();
