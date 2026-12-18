(() => {
  try { performance.setResourceTimingBufferSize(20000); } catch (e) {}
  const M = window.__mem = { wasm: [], els: [], fetches: 0 };
  const grab = (r) => { try { const inst = r.instance || r; const m = inst.exports && inst.exports.memory; if (m) M.wasm.push(m); } catch (e) {} return r; };
  const oi = WebAssembly.instantiate; WebAssembly.instantiate = function (...a) { return oi.apply(this, a).then(grab); };
  if (WebAssembly.instantiateStreaming) { const os = WebAssembly.instantiateStreaming; WebAssembly.instantiateStreaming = function (...a) { return os.apply(this, a).then(grab); }; }
  const track = (el) => { M.els.push(new WeakRef(el)); return el; };
  const ce = document.createElement; document.createElement = function (...a) { const el = ce.apply(this, a); const t = (a[0] + '').toLowerCase(); if (t === 'img' || t === 'video' || t === 'audio' || t === 'canvas') track(el); return el; };
  const OI = window.Image; window.Image = function (...a) { return track(new OI(...a)); }; window.Image.prototype = OI.prototype;
  const OA = window.Audio; window.Audio = function (...a) { return track(new OA(...a)); }; window.Audio.prototype = OA.prototype;
  // ImageBitmap accounting, in case the page ever uses it.
  M.bitmaps = 0; M.bitmapsClosed = 0;
  if (window.createImageBitmap) { const o = window.createImageBitmap; window.createImageBitmap = function (...a) { return o.apply(this, a).then(b => { M.bitmaps++; const c = b.close; b.close = function () { M.bitmapsClosed++; return c.call(this); }; return b; }); }; }

  // ---- Stops: what the player does around a playing video, frame by frame, and what the audio mixer schedules.
  M.log = []; M.frames = []; M.audio = []; M.rec = false;
  ['waiting', 'playing', 'seeking', 'seeked', 'emptied', 'loadstart', 'loadeddata', 'canplay', 'stalled', 'ended', 'pause', 'play', 'error'].forEach(ev => document.addEventListener(ev, e => { if (M.rec && e.target.tagName === 'VIDEO') M.log.push([+performance.now().toFixed(1), ev, (e.target.currentSrc || e.target.src || '').split('/').slice(-2).join('/'), +e.target.currentTime.toFixed(3)]); }, true));
  const tick = () => { if (M.rec) { const t = performance.now(); const vs = []; for (const v of document.querySelectorAll('video')) { if (v.paused || getComputedStyle(v).visibility === 'hidden') continue; vs.push([(v.currentSrc || v.src || '').split('/').slice(-2).join('/'), v.currentTime, v.readyState]); } M.frames.push([t, vs]); } requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
  const ostart = AudioBufferSourceNode.prototype.start;
  AudioBufferSourceNode.prototype.start = function (when, ...rest) { M.ctx = this.context; if (M.rec && this.buffer) { let peak = 0; try { const d = this.buffer.getChannelData(0); for (let i = 0; i < d.length; i += 8) { const a = Math.abs(d[i]); if (a > peak) peak = a; } } catch (e) {} M.audio.push([performance.now(), this.context.currentTime, when || 0, this.buffer.duration, +peak.toFixed(4)]); } return ostart.call(this, when, ...rest); };
  M.mark = (name) => { M.log.push([+performance.now().toFixed(1), 'MARK', name, M.ctx ? M.ctx.currentTime : -1]); };
  M.sounds = (from) => performance.getEntriesByType('resource').filter(e => e.name.includes('/sound/') && e.startTime >= from).map(e => [Math.round(e.startTime), Math.round(e.responseEnd - e.startTime)]);
  M.start = () => { M.log = []; M.frames = []; M.audio = []; M.rec = true; };
  M.stop = () => { M.rec = false; return { log: M.log, frames: M.frames, audio: M.audio }; };
  M.stats = () => {
    const out = { wasmBytes: M.wasm.map(m => m.buffer.byteLength), counts: {}, canvases: [], canvasPx: 0, videos: [], imgs: { alive: 0, loaded: 0, px: 0, big: 0 }, audio: [], bitmaps: [M.bitmaps, M.bitmapsClosed] };
    const seen = new Set();
    for (const w of M.els) { const el = w.deref(); if (!el || seen.has(el)) continue; seen.add(el); const t = el.tagName.toLowerCase(); out.counts[t] = (out.counts[t] || 0) + 1; const attached = el.isConnected;
      if (t === 'canvas') { const px = el.width * el.height; out.canvasPx += px; out.canvases.push([el.width, el.height, attached]); }
      else if (t === 'video') out.videos.push({ src: (el.currentSrc || el.src || '').slice(-60), attached, w: el.videoWidth, h: el.videoHeight, rs: el.readyState, paused: el.paused, ns: el.networkState });
      else if (t === 'audio') out.audio.push({ src: (el.currentSrc || '').slice(-40), rs: el.readyState, paused: el.paused });
      else if (t === 'img') { out.imgs.alive++; if (el.complete && el.naturalWidth) { out.imgs.loaded++; out.imgs.px += el.naturalWidth * el.naturalHeight; if (el.naturalWidth * el.naturalHeight > 500000) out.imgs.big++; } } }
    // Everything in the DOM, as a second view (elements made by the framework itself).
    out.dom = { all: document.getElementsByTagName('*').length, canvas: document.querySelectorAll('canvas').length, video: document.querySelectorAll('video').length, img: document.querySelectorAll('img').length, audio: document.querySelectorAll('audio').length };
    out.canvasPxMB = Math.round(out.canvasPx * 4 / 1048576 * 10) / 10;
    out.imgPxMB = Math.round(out.imgs.px * 4 / 1048576 * 10) / 10;
    const r = performance.getEntriesByType('resource'); const by = {};
    for (const e of r) { const k = new URL(e.name).pathname.replace(/\/\d+(?=\/|$)/g, '/N').replace(/\/[0-9a-f]{10,}/g, '/K').replace(/\/\d+$/, '/N'); const b = by[k] || (by[k] = { n: 0, body: 0 }); b.n++; b.body += e.decodedBodySize || 0; }
    out.resources = by;
    out.windowsAsked = [...new Set(r.map(e => new URL(e.name).pathname).filter(p => p.includes('/window/')))].length;
    out.windowRequests = r.filter(e => e.name.includes('/window/')).length;
    if (performance.memory) out.jsHeap = [performance.memory.usedJSHeapSize, performance.memory.totalJSHeapSize];
    return out;
  };
})();
