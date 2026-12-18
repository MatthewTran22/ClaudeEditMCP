// node snap.js <label> [--heap]   -> results/<label>.json and a short line
const fs = require('fs');
const { connect, sleep, procs, OUT } = require('./cdp');
const mb = n => Math.round(n / 1048576 * 10) / 10;
async function heapSummary(c) {
  let chunks = []; c.ws.onevent = d => { if (d.method === 'HeapProfiler.addHeapSnapshotChunk') chunks.push(d.params.chunk); };
  await c.send('HeapProfiler.enable'); await c.send('HeapProfiler.collectGarbage');
  await c.send('HeapProfiler.takeHeapSnapshot', { reportProgress: false, captureNumericValue: false });
  const snap = JSON.parse(chunks.join('')); chunks = null;
  const f = snap.snapshot.meta.node_fields, nf = f.length, ti = f.indexOf('type'), ni = f.indexOf('name'), si = f.indexOf('self_size');
  const types = snap.snapshot.meta.node_types[0]; const by = {}; let total = 0;
  for (let i = 0; i < snap.nodes.length; i += nf) { const t = types[snap.nodes[i + ti]]; const size = snap.nodes[i + si]; total += size; const name = (t === 'object' || t === 'native' || t === 'closure' || t === 'string' || t === 'array') ? (t === 'string' ? '(string)' : t + ':' + snap.strings[snap.nodes[i + ni]]) : '(' + t + ')'; const e = by[name] || (by[name] = { n: 0, size: 0 }); e.n++; e.size += size; }
  const top = Object.entries(by).sort((a, b) => b[1].size - a[1].size).slice(0, 14).map(([k, v]) => [k, v.n, mb(v.size)]);
  await c.send('HeapProfiler.disable'); return { total: mb(total), top };
}
(async () => {
  const label = process.argv[2]; const heap = process.argv.includes('--heap');
  const c = await connect('http://127.0.0.1:' + (process.env.ENGINE_PORT || 4460));
  await c.send('Performance.enable'); await c.send('Runtime.enable');
  const out = { label, time: new Date().toISOString() };
  const metric = async () => Object.fromEntries((await c.send('Performance.getMetrics')).metrics.map(m => [m.name, m.value]));
  const before = await metric();
  out.procsRaw = procs();
  out.page = await c.ev('JSON.stringify(window.__mem.stats())').then(JSON.parse);
  out.dom = await c.send('Memory.getDOMCounters');
  await c.send('HeapProfiler.enable'); await c.send('HeapProfiler.collectGarbage'); await c.send('HeapProfiler.collectGarbage');
  await sleep(1500);
  const after = await metric();
  out.pageGC = await c.ev('JSON.stringify(window.__mem.stats())').then(JSON.parse);
  out.jsHeapBeforeGC = mb(before.JSHeapUsedSize); out.jsHeapAfterGC = mb(after.JSHeapUsedSize); out.jsHeapTotal = mb(after.JSHeapTotalSize);
  out.metrics = { Nodes: after.Nodes, JSEventListeners: after.JSEventListeners, Documents: after.Documents, LayoutCount: after.LayoutCount };
  out.procs = procs();
  if (heap) out.heap = await heapSummary(c);
  fs.writeFileSync(OUT + '/results/' + label + '.json', JSON.stringify(out, null, 1));
  // short line
  const grp = {}; for (const p of out.procs) { const k = p.role.startsWith('edge') ? p.role : p.role.startsWith('child:') ? (p.role.includes('ffmpeg') ? 'ffmpeg' : p.role.includes('whisper') ? 'WHISPER' : 'other') : p.role; if (!grp[k]) grp[k] = { n: 0, ws: 0, priv: 0 }; grp[k].n++; grp[k].ws += p.ws; grp[k].priv += p.priv; }
  const line = Object.entries(grp).filter(([k]) => !k.startsWith('other')).map(([k, v]) => `${k}x${v.n}=${mb(v.ws)}/${mb(v.priv)}`).join('  ');
  console.log(`[${label}] jsHeap ${out.jsHeapBeforeGC}->${out.jsHeapAfterGC}MB (total ${out.jsHeapTotal}) wasm ${out.page.wasmBytes.map(mb)}MB canvasPx ${out.page.canvasPxMB}MB imgs ${out.page.imgs.loaded}/${out.page.imgs.alive}=${out.page.imgPxMB}MB video ${out.page.dom.video}/${out.page.counts.video || 0} audio ${out.page.dom.audio} nodes ${out.dom.nodes} listeners ${out.dom.jsEventListeners}`);
  console.log('   ' + line);
  if (heap) console.log('   heap: total ' + out.heap.total + 'MB; ' + out.heap.top.map(t => t.join(' ')).join(' | '));
  c.close();
})().catch(e => { console.error(e); process.exit(1); });
