// Cost of one video element by file: node cost.js name:file:seek ...   (page served by the test file server)
const { connect, sleep, procs, OUT } = require('./cdp'); const { execSync } = require('child_process'); const fs = require('fs');
const ws = () => Math.round(procs().find(p => p.role === 'edge:PAGE-renderer').ws / 1048576);
(async () => {
  for (const spec of process.argv.slice(2)) {
    const [name, file, seek] = spec.split(':');
    execSync('sh fresh.sh http://127.0.0.1:4465/blank.html 2', { cwd: __dirname, stdio: 'ignore', env: process.env });
    const c = await connect('http://127.0.0.1:4465'); const base = ws();
    const t0 = Date.now();
    const r = await c.ev(`new Promise(res=>{const v=document.createElement('video');v.muted=true;v.preload='auto';v.src='/${file}?${Math.random()}';document.body.appendChild(v);const t=performance.now();v.addEventListener('loadedmetadata',()=>{const m=performance.now()-t;v.currentTime=${seek};v.addEventListener('seeked',()=>res(JSON.stringify({meta:Math.round(m),seek:Math.round(performance.now()-t-m),dur:v.duration})),{once:true});},{once:true});v.addEventListener('error',()=>res('err '+v.error.message),{once:true});setTimeout(()=>res('timeout'),60000)})`);
    await sleep(3000);
    console.log(name.padEnd(14), r, 'renderer', base, '->', ws(), 'MB (+' + (ws() - base) + ')');
    c.close();
  }
})();
