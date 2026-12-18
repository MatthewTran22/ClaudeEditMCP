const { connect } = require('./cdp');
(async () => {
  const c = await connect('http://127.0.0.1:' + (process.env.ENGINE_PORT || 4460));
  const r = await c.send('Runtime.evaluate', { includeCommandLineAPI: true, returnByValue: true, expression: `(()=>{const out={byType:{},byTarget:{},total:0};const add=(t,name)=>{const ls=getEventListeners(t);for(const k in ls){const n=ls[k].length;out.byType[k]=(out.byType[k]||0)+n;out.byTarget[name]=(out.byTarget[name]||0)+n;out.total+=n;}};add(window,'window');add(document,'document');add(document.body,'body');for(const el of document.querySelectorAll('*')){add(el,el.tagName.toLowerCase()+(el.className&&typeof el.className==='string'?'.'+el.className.split(' ')[0]:''));}return JSON.stringify(out);})()` });
  const o = JSON.parse(r.result.value);
  const top = (m, n) => Object.entries(m).sort((a, b) => b[1] - a[1]).slice(0, n).map(([k, v]) => k + '=' + v).join(' ');
  console.log('total', o.total, '\nby type:', top(o.byType, 12), '\nby target:', top(o.byTarget, 15));
  c.close();
})();
