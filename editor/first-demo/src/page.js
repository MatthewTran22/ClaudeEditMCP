{
const $ = i => document.getElementById(i), v = $('v')
let p = null, clip = -1 // clip = which kept piece is playing
const clips = () => p.clips.length ? p.clips : [{ start: 0, end: p.length, caption: '', zoom: 1 }]
const total = () => clips().reduce((n, c) => n + c.end - c.start, 0)
const clock = s => Math.floor(s / 60) + ':' + String(Math.floor(s % 60)).padStart(2, '0')
const inEdit = l => clips().some(c => Math.min(l.end, c.end) - Math.max(l.start, c.start) > (l.end - l.start) / 2)
const go = i => { clip = i; v.currentTime = clips()[i].start }
const draw = () => {
  $('headline').textContent = p.clips.length ? `${clock(p.length)} became ${clock(total())}` : 'Raw footage'
  $('note').textContent = p.note || 'Ask Claude to edit it. You’ll see every cut here.'
  $('play').textContent = v.paused ? (p.clips.length ? 'Play the edit' : 'Play') : 'Pause'
  $('save').hidden = !p.exported
  $('bar').querySelectorAll('i').forEach(e => e.remove())
  for (const c of clips()) { const e = document.createElement('i'); e.style.left = c.start / p.length * 100 + '%'; e.style.width = (c.end - c.start) / p.length * 100 + '%'; $('bar').append(e) }
  $('lines').replaceChildren(...p.lines.map((l, i) => {
    const li = document.createElement('li'), b = document.createElement('button'), t = document.createElement('time'), s = document.createElement('span')
    t.textContent = clock(l.start); s.textContent = l.text; b.className = inEdit(l) ? 'in' : ''; b.setAttribute('aria-pressed', inEdit(l)); b.append(t, s); b.onclick = () => toggle(i); li.append(b); return li
  }))
}
const toggle = async line => {
  const r = await fetch('/toggle', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ line }) }).catch(() => null)
  $('err').hidden = !!r?.ok
  $('err').textContent = r?.status === 409 ? 'That’s the last line in the video, so it has to stay.' : 'That didn’t save. Is the editor still running?'
  load()
}
const tick = () => {
  if (p) {
    const all = clips(), t = v.currentTime
    if (!v.paused) {
      if (clip < 0 || clip >= all.length) go(0)
      else if (t >= all[clip].end - .02 && !v.seeking) { if (clip + 1 < all.length) go(clip + 1); else { v.pause(); go(0) } }
    }
    const c = all[clip] ?? all[0], done = all.slice(0, Math.max(clip, 0)).reduce((n, x) => n + x.end - x.start, 0)
    v.style.transform = `scale(${c.zoom})`
    $('cap').textContent = c.caption
    $('time').textContent = `${clock(done + Math.min(Math.max(t - c.start, 0), c.end - c.start))} / ${clock(total())}`
    $('head').style.left = t / p.length * 100 + '%'
    p.lines.forEach((l, i) => $('lines').children[i]?.firstChild.classList.toggle('now', t >= l.start && t <= l.end))
  }
  requestAnimationFrame(tick)
}
$('play').onclick = () => { if (v.paused) { if (clip < 0) go(0); v.play() } else v.pause() }
v.onplay = v.onpause = () => p && draw()
$('bar').onclick = e => { const r = $('bar').getBoundingClientRect(), t = (e.clientX - r.left) / r.width * p.length, i = clips().findIndex(c => t >= c.start && t < c.end); if (i >= 0) { clip = i; v.currentTime = t } }
const load = async () => { try { const d = await (await fetch('/state')).json(); if (d.version !== p?.version) { p = d; clip = -1; v.pause(); go(0); draw() } } catch {} }
setInterval(load, 1000); load(); tick()
}
