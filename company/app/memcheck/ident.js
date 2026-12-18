const { connect, sleep } = require('./cdp');
(async () => {
  const v = await (await fetch('http://127.0.0.1:' + (process.env.EDGE_PORT || 4470) + '/json/version')).json();
  const bw = new WebSocket(v.webSocketDebuggerUrl); await new Promise(r => bw.onopen = r);
  let id = 0; const pend = {}; bw.onmessage = m => { const d = JSON.parse(m.data); if (pend[d.id]) pend[d.id](d.result); };
  const bsend = (method, params = {}) => new Promise(r => { const i = ++id; pend[i] = r; bw.send(JSON.stringify({ id: i, method, params })); });
  const c = await connect('http://127.0.0.1:' + (process.env.ENGINE_PORT || 4460));
  const info = async () => (await bsend('SystemInfo.getProcessInfo')).processInfo;
  const a = await info();
  await c.ev('(()=>{const t=Date.now();while(Date.now()-t<2500){}return 1})()');
  const b = await info();
  const d = b.map(p => [p.id, p.type, p.cpuTime - (a.find(x => x.id === p.id) || { cpuTime: 0 }).cpuTime]).sort((x, y) => y[2] - x[2]);
  console.log(JSON.stringify(d.slice(0, 4)));
  require('fs').writeFileSync(require('./cdp').OUT + '/renderer.pid', String(d[0][0]));
  c.close(); bw.close();
})();
