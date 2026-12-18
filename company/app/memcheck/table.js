// node table.js <TAG> [<TAG2> ...]  -> a markdown table of the numbers of runs made by scenario.sh
const fs = require('fs'); const path = require('path'); const { OUT } = require('./cdp');
const mb = n => Math.round(n / 1048576);
const phases = ['0-loaded', '1-scrolled', '2-played', '3-50edits', '4-50undos', '5-idle5min', '6-idle10min'];
const sum = (r, f) => (r.procs || []).filter(f).reduce((a, p) => a + p.ws, 0);
console.log('| run | step | page renderer | engine | ffmpeg | GPU | browser + helpers | whole app | JS heap | wasm | video elements |');
console.log('|---|---|---|---|---|---|---|---|---|---|---|');
for (const tag of process.argv.slice(2)) for (const ph of phases) {
  const f = path.join(OUT, 'results', `${tag}-${ph}.json`); if (!fs.existsSync(f)) continue; const r = JSON.parse(fs.readFileSync(f, 'utf8'));
  const page = sum(r, p => p.role === 'edge:PAGE-renderer'), eng = sum(r, p => p.role === 'engine'), ff = sum(r, p => p.role === 'child:ffmpeg.exe');
  const nff = r.procs.filter(p => p.role === 'child:ffmpeg.exe').length, gpu = sum(r, p => p.role === 'edge:gpu-process');
  const rest = sum(r, p => p.role === 'edge:browser' || p.role === 'edge:utility');
  const g = r.pageGC || r.page; const vids = (g.videos || []).filter(v => v.src).length;
  console.log(`| ${tag} | ${ph} | ${mb(page)} MB | ${mb(eng)} MB | ${nff} x ${nff ? mb(ff / nff) : 0} MB | ${mb(gpu)} MB | ${mb(rest)} MB | ${mb(page + eng + ff + gpu + rest)} MB | ${r.jsHeapAfterGC} MB | ${(r.page.wasmBytes[0] / 1048576).toFixed(1)} MB | ${vids} |`);
}
