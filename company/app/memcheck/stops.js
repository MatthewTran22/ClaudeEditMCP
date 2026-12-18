// Measures stops of picture and sound while playing.   node stops.js analyze <file.json>   (and used by boundary-test.js)
const fs = require('fs');
// Media time of a frame sample: the second of the FILE being shown. A window starts at its number times 120.
const fileSecond = (src, t) => { const m = /window\/(\d+)/.exec(src); return (m ? Number(m[1]) * 120 : 0) + t; };
// Longest time the picture did not move while it should have, from `from` ms on; plus how many separate freezes over `limit` ms.
function analyze(rec, from, to, limit = 50) {
  const fr = rec.frames.filter(f => f[0] >= from && f[0] <= to);
  let worst = 0, count = 0, run = 0, runStart = null, last = null, lastT = null, shown = null;
  const freezes = [];
  for (const [t, vs] of fr) {
    // The picture shown: the playing video that is furthest on (a video being prepared may be hidden or paused and is left out).
    const now = vs.length ? Math.max(...vs.map(v => v[2] >= 2 ? fileSecond(v[0], v[1]) : -1)) : -1;
    const moved = last !== null && now > last + 1e-6 && now - last < 1;
    if (!moved && last !== null) { if (runStart === null) runStart = lastT; run = t - runStart; } else { if (runStart !== null && run > limit) { freezes.push([Math.round(runStart), Math.round(run)]); count++; } worst = Math.max(worst, run); runStart = null; run = 0; }
    if (now >= 0) { last = now; lastT = t; }
  }
  if (runStart !== null && run > limit) { freezes.push([Math.round(runStart), Math.round(run)]); worst = Math.max(worst, run); count++; }
  return { worstFreezeMs: Math.round(worst), freezesOverLimit: count, freezes };
}
// Gaps in what the mixer scheduled: end of one piece to start of the next (negative: overlap), and pieces that came too late.
function audioGaps(rec) {
  const a = rec.audio.slice().sort((x, y) => x[2] - y[2]); let worst = 0, late = 0;
  for (let i = 0; i < a.length; i++) { if (a[i][2] > 0 && a[i][2] < a[i][1] - 0.03) late++; if (i) worst = Math.max(worst, a[i][2] - (a[i - 1][2] + a[i - 1][3])); }
  return { pieces: a.length, worstGapMs: Math.round(worst * 1000), lateStarts: late };
}
const waits = (rec, from, to) => rec.log.filter(e => e[0] >= from && e[0] <= to && ['waiting', 'emptied', 'stalled', 'error'].includes(e[1]));
module.exports = { analyze, audioGaps, waits, fileSecond };
if (require.main === module) { const rec = JSON.parse(fs.readFileSync(process.argv[3], 'utf8')); const t0 = rec.frames[0][0], t1 = rec.frames[rec.frames.length - 1][0]; console.log(JSON.stringify({ picture: analyze(rec, t0 + 600, t1), audio: audioGaps(rec), waits: waits(rec, t0, t1).length })); }
