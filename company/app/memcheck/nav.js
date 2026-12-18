const { connect, sleep } = require('./cdp');
(async () => {
  const url = process.argv[2] || 'http://127.0.0.1:' + (process.env.ENGINE_PORT || 4460) + '/?key=dev';
  const res = await fetch('http://127.0.0.1:' + (process.env.EDGE_PORT || 4470) + '/json/new?about:blank', { method: 'PUT' }).then(r => r.json());
  const ws = res.webSocketDebuggerUrl;
  const c = await connect('about:blank');
  await c.send('Page.enable'); await c.send('Runtime.enable'); await c.send('Performance.enable');
  await c.send('Emulation.setDeviceMetricsOverride', { width: 1600, height: 900, deviceScaleFactor: 1, mobile: false });
  await c.send('Page.addScriptToEvaluateOnNewDocument', { source: require('fs').readFileSync(__dirname + '/inject.js', 'utf8') });
  await c.send('Page.navigate', { url });
  await sleep(6000);
  console.log(await c.ev('document.title + " | " + document.body.innerText.slice(0,200)'));
  c.close();
})();
