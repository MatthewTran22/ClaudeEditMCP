// node act.js <scroll|play|edits|undo|zoomfit|click x y|key ...>
const { connect, sleep } = require('./cdp');
const KEYS = { ArrowRight: 39, ArrowLeft: 37, Home: 36, End: 35, Delete: 46, ' ': 32 };
async function key(c, k, mods = 0, text) {
  const code = k.length === 1 ? 'Key' + k.toUpperCase() : k; const vk = KEYS[k] || k.toUpperCase().charCodeAt(0);
  const base = { key: k, code: k === ' ' ? 'Space' : code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers: mods };
  await c.send('Input.dispatchKeyEvent', { type: 'keyDown', ...base, text: mods & 2 ? undefined : (text ?? (k.length === 1 ? k : undefined)) });
  await c.send('Input.dispatchKeyEvent', { type: 'keyUp', ...base });
}
async function wheel(c, x, y, dx, dy, mods = 0) { await c.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: dx, deltaY: dy, modifiers: mods }); }
async function click(c, x, y) { for (const t of ['mouseMoved', 'mousePressed', 'mouseReleased']) await c.send('Input.dispatchMouseEvent', { type: t, x, y, button: 'left', clickCount: 1, buttons: t === 'mousePressed' ? 1 : 0 }); }
const ruler = 546; // y of the ruler in a 1600x900 window
module.exports = { key, wheel, click };
if (require.main === module) (async () => {
  const c = await connect('http://127.0.0.1:' + (process.env.ENGINE_PORT || 4460));
  const cmd = process.argv[2];
  const state = () => c.ev("(document.body.innerText.match(/\d+:\d\d:\d\d\.\d\d/)||[])[0]");
  if (cmd === 'scroll') {
    for (const zoom of [-700, -700, -800]) {
      await wheel(c, 400, 640, 0, zoom, 2); await sleep(400);
      for (let i = 0; i < 40; i++) { await wheel(c, 800, 640, 500, 0); await sleep(120); }
      for (let i = 0; i < 40; i++) { await wheel(c, 800, 640, -500, 0); await sleep(120); }
      console.log('zoom step done', zoom);
    }
    await key(c, 'Z', 8); await sleep(800);
  } else if (cmd === 'play') {
    // Play 2 minutes in total, in several places: the reel's start, middle and end, then raw footage.
    const places = [[100, 25], [300, 25], [600, 25], [900, 25], [1300, 25], [1500, 25]];
    for (const [x, secs] of places) {
      await click(c, x, ruler); await sleep(600);
      await key(c, ' '); // play
      for (let i = 0; i < secs; i++) await sleep(1000);
      await key(c, ' '); await sleep(500);
      console.log('played at', x, await state());
    }
  } else if (cmd === 'edits') {
    const n = Number(process.argv[3] || 50);
    for (let i = 0; i < n; i++) { await click(c, 100 + ((i * 37) % 560), ruler); await sleep(80); await key(c, 'b', 2); await sleep(120); }
    console.log('splits done');
  } else if (cmd === 'undo') {
    const n = Number(process.argv[3] || 50);
    for (let i = 0; i < n; i++) { await key(c, 'z', 2); await sleep(120); }
  } else if (cmd === 'redo') {
    const n = Number(process.argv[3] || 50);
    for (let i = 0; i < n; i++) { await key(c, 'z', 10); await sleep(120); }
  } else if (cmd === 'click') { await click(c, Number(process.argv[3]), Number(process.argv[4])); }
  else if (cmd === 'key') { await key(c, process.argv[3], Number(process.argv[4] || 0)); }
  c.close();
})();
