// node memdump.js <label> : Chromium's own memory-infra dump, for my page renderer and the GPU process.
const fs = require('fs');
(async () => {
  const label = process.argv[2] || 'dump';
  const v = await (await fetch('http://127.0.0.1:' + (process.env.EDGE_PORT || 4470) + '/json/version')).json();
  const bw = new WebSocket(v.webSocketDebuggerUrl); await new Promise(r => bw.onopen = r);
  let id = 0; const pend = {}; const data = [];
  let done; const complete = new Promise(r => done = r);
  bw.onmessage = m => { const d = JSON.parse(m.data); if (d.id && pend[d.id]) pend[d.id](d); else if (d.method === 'Tracing.dataCollected') data.push(...d.params.value); else if (d.method === 'Tracing.tracingComplete') done(); };
  const send = (method, params = {}) => new Promise(r => { const i = ++id; pend[i] = r; bw.send(JSON.stringify({ id: i, method, params })); });
  await send('Tracing.start', { traceConfig: { recordMode: 'recordUntilFull', includedCategories: ['disabled-by-default-memory-infra'], memoryDumpConfig: { triggers: [] } } });
  const r = await send('Tracing.requestMemoryDump', { deterministic: true, levelOfDetail: 'detailed' });
  await send('Tracing.end'); await complete;
  const rend = Number(fs.readFileSync(require('./cdp').OUT + '/renderer.pid', 'utf8'));
  const mb = h => Math.round(parseInt(h, 16) / 1048576 * 10) / 10;
  const out = {};
  for (const e of data) {
    if (e.ph !== 'v' || !e.args || !e.args.dumps) continue;
    const pid = e.pid; const al = e.args.dumps.allocators || {}; const tot = e.args.dumps.process_totals || {};
    const rows = {};
    for (const [name, a] of Object.entries(al)) { const sz = a.attrs && (a.attrs.effective_size || a.attrs.size); if (!sz || sz.units !== 'bytes') continue; const depth = name.split('/').length; if (depth <= 2) rows[name] = mb(sz.value); }
    out[pid] = { totals: Object.fromEntries(Object.entries(tot).map(([k, x]) => [k, mb(x)])), rows };
  }
  fs.writeFileSync(require('./cdp').OUT + '/results/dump-' + label + '.json', JSON.stringify(out, null, 1));
  for (const [pid, o] of Object.entries(out)) {
    const tag = Number(pid) === rend ? 'PAGE-RENDERER' : '';
    if (Number(pid) !== rend && !process.argv.includes('--all')) continue;
    const top = Object.entries(o.rows).sort((a, b) => b[1] - a[1]).slice(0, 18).map(([k, x]) => k + '=' + x).join('  ');
    console.log(pid, tag, 'resident', o.totals.resident_set_size, 'private', o.totals.private_footprint_bytes || '', '\n  ', top);
  }
  bw.close();
})();
