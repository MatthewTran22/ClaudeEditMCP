// Frames of a window against frames of the original at the same second of the file: equal when the window starts exactly where it says.
const { connect } = require('./cdp');
(async () => {
  const c = await connect('http://127.0.0.1:' + (process.env.ENGINE_PORT || 4460));
  const r = await c.ev(`(async()=>{
    const W=300; const mk=(src)=>new Promise((res)=>{const v=document.createElement('video');v.muted=true;v.preload='auto';v.src=src;v.addEventListener('loadedmetadata',()=>res(v),{once:true});v.addEventListener('error',()=>res(null),{once:true});document.body.appendChild(v);});
    const seek=(v,t)=>new Promise((res)=>{v.addEventListener('seeked',()=>setTimeout(res,150),{once:true});v.currentTime=t;});
    const cv=document.createElement('canvas');cv.width=96;cv.height=54;const x=cv.getContext('2d',{willReadFrequently:true});
    const grab=(v)=>{x.drawImage(v,0,0,96,54);return x.getImageData(0,0,96,54).data;};
    const diff=(a,b)=>{let s=0;for(let i=0;i<a.length;i+=4)s+=Math.abs(a[i]-b[i])+Math.abs(a[i+1]-b[i+1])+Math.abs(a[i+2]-b[i+2]);return s/(a.length/4*3);};
    const orig=await mk('/media/2/original?acc=1'); const out=[];
    for(const T of [12345.6, 20000.25, 25000.0, 3601.5, 30000.9]){
      const n=Math.floor(T/W), into=T-n*W; const t0=performance.now();
      const win=await mk('/media/2/window/'+n); const made=Math.round(performance.now()-t0);
      if(!win){out.push({T,err:'window failed'});continue;}
      await seek(orig,T); await seek(win,into); const same=diff(grab(orig),grab(win));
      await seek(win,into+1.0); const shifted=diff(grab(orig),grab(win));
      await seek(win,into); 
      out.push({T,window:n,into:+into.toFixed(2),firstOpenMs:made,duration:+win.duration.toFixed(1),diffSameSecond:+same.toFixed(2),diffOneSecondLater:+shifted.toFixed(2)});
      win.remove();
    }
    orig.remove(); return JSON.stringify(out,null,0);})()`);
  console.log(r.replace(/\},\{/g, '},\n{'));
  c.close();
})();
