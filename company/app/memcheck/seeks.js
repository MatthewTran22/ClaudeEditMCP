// Jump time and plain-playback quality of a file: node seeks.js <url path> ...
const { connect, sleep } = require('./cdp'); const { execSync } = require('child_process');
(async () => {
  for (const file of process.argv.slice(2)) {
    execSync('sh fresh.sh http://127.0.0.1:' + (process.env.ENGINE_PORT || 4465) + '/blank.html 2', { cwd: __dirname, stdio: 'ignore', env: process.env });
    const c = await connect('http://127.0.0.1:' + (process.env.ENGINE_PORT || 4465));
    const r = await c.ev(`(async()=>{
      const v=document.createElement('video');v.muted=true;v.preload='auto';v.src='${file}?'+Math.random();document.body.appendChild(v);
      await new Promise(r=>v.addEventListener('loadedmetadata',r,{once:true}));
      const seek=(t)=>new Promise(r=>{const a=performance.now();v.addEventListener('seeked',()=>r(performance.now()-a),{once:true});v.currentTime=t;});
      const first=await seek(20000); const times=[];
      for(const t of [3000,27000,12000,500,30000,16000,8000,22000,1000,25500,14000,29000]) times.push(Math.round(await seek(t)));
      // jump, then play 30 s and watch the frames
      await seek(15000.3); const q0=v.getVideoPlaybackQuality(); const marks=[]; let last=v.currentTime,lastT=performance.now(),maxFrozen=0;
      await v.play(); const t0=performance.now();
      await new Promise(res=>{const tick=()=>{const n=performance.now();if(v.currentTime!==last){last=v.currentTime;lastT=n;}else maxFrozen=Math.max(maxFrozen,n-lastT);if(n-t0<30000)requestAnimationFrame(tick);else res();};requestAnimationFrame(tick);});
      const q1=v.getVideoPlaybackQuality(); v.pause();
      const out={firstSeekMs:Math.round(first),seekMs:times,medianSeek:times.slice().sort((a,b)=>a-b)[6],played:+(v.currentTime-15000.3).toFixed(2),wallMs:Math.round(performance.now()-t0),frames:q1.totalVideoFrames-q0.totalVideoFrames,dropped:q1.droppedVideoFrames-q0.droppedVideoFrames,maxFrozenMs:Math.round(maxFrozen)};
      v.removeAttribute('src');v.load();v.remove();return JSON.stringify(out);})()`);
    console.log(file.padEnd(14), r); c.close();
  }
})();
