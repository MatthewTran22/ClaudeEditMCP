// Live office: reads this session's workflow logs and serves who is doing what.
import http from 'node:http'
import fs from 'node:fs'
import path from 'node:path'
import os from 'node:os'
import crypto from 'node:crypto'
import { fileURLToPath } from 'node:url'

const PORT = 4317
const here = path.dirname(fileURLToPath(import.meta.url))
const project = path.join(os.homedir(), '.claude', 'projects', path.dirname(here).replace(/[^a-zA-Z0-9]/g, '-'))
const STALE_MS = 10 * 60 * 1000
const tails = new Map() // file -> what has been read from that agent's log so far

const ls = d => { try { return fs.readdirSync(d) } catch { return [] } }
const clip = (s, n = 110) => { s = String(s ?? '').replace(/\s+/g, ' ').trim(); return s.length > n ? s.slice(0, n - 1) + '…' : s }

function describe(name, i = {}) {
  const file = clip(path.basename(String(i.file_path ?? '').replace(/\\/g, '/')), 60)
  if (name === 'WebSearch') return 'Searching: ' + clip(i.query)
  if (name === 'WebFetch') { try { return 'Reading ' + new URL(i.url).hostname.replace(/^www\./, '') } catch { return 'Reading a page' } }
  if (name === 'Write') return 'Writing ' + file
  if (name === 'Edit') return 'Editing ' + file
  if (name === 'Read') return 'Opening ' + file
  if (name === 'Bash' || name === 'PowerShell') return clip(i.description || 'Running a command')
  if (name === 'StructuredOutput' || name === 'SubagentHandback') return 'Handing in the work'
  if (name === 'ToolSearch') return 'Getting tools ready'
  return 'Using ' + clip(name, 50)
}

// Read only what was appended since the last poll.
function tail(file) {
  const t = tails.get(file) ?? { pos: 0, rest: Buffer.alloc(0), calls: 0, recent: [], last: 0, turns: new Map(), model: '' }
  tails.set(file, t)
  let st
  try { st = fs.statSync(file) } catch { return t }
  t.last = st.mtimeMs
  if (st.size <= t.pos) return t
  const fd = fs.openSync(file, 'r')
  const buf = Buffer.alloc(st.size - t.pos)
  const n = fs.readSync(fd, buf, 0, buf.length, t.pos)
  fs.closeSync(fd)
  t.pos += n
  const all = Buffer.concat([t.rest, buf.subarray(0, n)])
  const cut = all.lastIndexOf(10) + 1
  t.rest = all.subarray(cut)
  for (const line of all.subarray(0, cut).toString('utf8').split('\n')) {
    if (!line) continue
    let o
    try { o = JSON.parse(line) } catch { continue }
    if (o.type !== 'assistant' || !Array.isArray(o.message?.content)) continue
    const u = o.message.usage
    if (u) t.turns.set(o.message.id, [(u.input_tokens || 0) + (u.cache_creation_input_tokens || 0) + (u.cache_read_input_tokens || 0), u.output_tokens || 0])
    if (o.message.model) t.model = o.message.model
    for (const c of o.message.content) {
      if (c.type !== 'tool_use') continue
      t.calls++
      t.recent.push({ at: Date.parse(o.timestamp) || 0, text: describe(c.name, c.input) })
      if (t.recent.length > 8) t.recent.shift()
    }
  }
  return t
}

// What the agent's context is made of, in order: [kind, tokens].
// Each turn re-reads everything so far, so growth beyond the last turn is new material.
function body(turns) {
  let out = [], size = 0
  for (const [input, output] of turns.values()) {
    if (!out.length || input < size * 0.7) out = [['start', input]] // first turn, or the context was condensed
    else if (input > size) out.push(['read', input - size])
    out.push(['wrote', output])
    size = input + output
  }
  return out
}

function allRuns() {
  return ls(project).flatMap(s => {
    const base = path.join(project, s, 'subagents', 'workflows')
    return ls(base).filter(d => d.startsWith('wf_')).map(d => path.join(base, d))
  }).map(dir => {
    try { return { dir, born: fs.statSync(path.join(dir, 'journal.jsonl')).birthtimeMs } } catch { return null }
  }).filter(Boolean).sort((a, b) => a.born - b.born) // a newer run of a team replaces its older one
}

// Ideas that survived the editor, with the founder's verdicts.
const verdictFile = path.join(here, '..', 'company', 'verdicts.json')
const verdicts = () => { try { return JSON.parse(fs.readFileSync(verdictFile, 'utf8')) } catch { return {} } }
function ideas() {
  const v = verdicts(), out = [], seen = new Set()
  for (const { dir } of allRuns()) {
    const labels = {}
    for (const line of fs.readFileSync(path.join(dir, 'journal.jsonl'), 'utf8').split('\n')) {
      let e
      try { e = JSON.parse(line) } catch { continue }
      if (e.type === 'started') labels[e.agentId] = e.label
      if (e.type !== 'result' || !/^cut:/.test(labels[e.agentId] ?? '')) continue
      let r = e.result
      if (typeof r === 'string') { try { r = JSON.parse(r) } catch { continue } }
      for (const x of r?.ideas ?? []) {
        const id = crypto.createHash('sha1').update(x.name + x.what).digest('hex').slice(0, 12)
        if (seen.has(id)) continue
        seen.add(id)
        out.push({ id, name: x.name, what: x.what, say: x.say, happens: x.happens, earns: x.earns, hook: x.hook, price: x.price, hustle: x.hustle, by: labels[e.agentId], verdict: v[id]?.verdict ?? null })
      }
    }
  }
  return out
}

function judge(body) {
  const { id, verdict } = JSON.parse(body)
  const idea = ideas().find(i => i.id === id)
  if (!idea || !['yes', 'maybe', 'no', null].includes(verdict)) return false
  const v = verdicts()
  if (verdict) v[id] = { verdict, name: idea.name, what: idea.what, by: idea.by }
  else delete v[id]
  fs.mkdirSync(path.dirname(verdictFile), { recursive: true })
  fs.writeFileSync(verdictFile + '.tmp', JSON.stringify(v, null, 1))
  fs.renameSync(verdictFile + '.tmp', verdictFile)
  return true
}

function soloists() {
  return ls(project).flatMap(s => {
    const dir = path.join(project, s, 'subagents')
    return ls(dir).filter(f => f.endsWith('.meta.json')).map(f => {
      try {
        const role = /^([\w ]+):/.exec(JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8')).description)?.[1]
        const file = path.join(dir, f.replace('.meta.json', '.jsonl'))
        return role && { file, role: role.toLowerCase(), started: fs.statSync(file).birthtimeMs }
      } catch { return null }
    })
  }).filter(Boolean).sort((a, b) => a.started - b.started)
}

function state() {
  const agents = new Map()
  for (const { dir } of allRuns()) {
    const byId = new Map()
    for (const line of fs.readFileSync(path.join(dir, 'journal.jsonl'), 'utf8').split('\n')) {
      let e
      try { e = JSON.parse(line) } catch { continue }
      if (e.type === 'started') {
        const file = path.join(dir, `agent-${e.agentId}.jsonl`)
        let started = 0
        try { started = fs.statSync(file).birthtimeMs } catch {}
        const t = tail(file)
        const a = { label: e.label, phase: e.phase, status: 'working', started, last: t.last, calls: t.calls, recent: t.recent, body: body(t.turns), model: t.model, result: '' }
        if (Date.now() - t.last > STALE_MS) a.status = 'quiet'
        byId.set(e.agentId, a)
        agents.set(e.label, a)
      } else if (e.agentId && byId.has(e.agentId)) {
        const a = byId.get(e.agentId)
        if (e.type === 'result') {
          a.status = e.result == null ? 'failed' : 'done'
          a.result = (typeof e.result === 'string' ? e.result : JSON.stringify(e.result, null, 1) ?? '').slice(0, 6000)
        } else if (/fail|error/i.test(e.type)) a.status = 'failed'
      }
    }
  }
  // People sent out on their own, outside a group run. Their task is named "Timeline: what to do",
  // and the part before the colon is their seat.
  for (const { file, role, started } of soloists()) {
    const t = tail(file)
    const handedIn = t.recent.at(-1)?.text === 'Handing in the work'
    const status = handedIn ? 'done' : Date.now() - t.last > STALE_MS ? 'quiet' : 'working'
    agents.set('team:' + role, { label: 'team:' + role, phase: '', status, started, last: t.last, calls: t.calls, recent: t.recent, body: body(t.turns), model: t.model, result: '' })
  }
  return { now: Date.now(), agents: [...agents.values()] }
}

http.createServer((req, res) => {
  if (!/^(localhost|127\.0\.0\.1):4317$/.test(req.headers.host ?? '')) { res.writeHead(403).end(); return }
  try {
    if (req.url === '/api/state') {
      const body = JSON.stringify(state())
      res.writeHead(200, { 'content-type': 'application/json', 'cache-control': 'no-store' }).end(body)
    } else if (req.url === '/api/ideas') {
      res.writeHead(200, { 'content-type': 'application/json', 'cache-control': 'no-store' }).end(JSON.stringify(ideas()))
    } else if (req.url === '/api/verdict' && req.method === 'POST') {
      // Only our own page may write.
      if (!/^http:\/\/(localhost|127\.0\.0\.1):4317$/.test(req.headers.origin ?? '')) { res.writeHead(403).end(); return }
      let body = ''
      req.on('data', d => { body += d; if (body.length > 2000) req.destroy() })
      req.on('end', () => { let ok = false; try { ok = judge(body) } catch (err) { console.error(err) } res.writeHead(ok ? 204 : 400).end() })
    } else if (['/', '/ideas'].includes(req.url.split('?')[0])) {
      const page = req.url.startsWith('/ideas') ? 'ideas.html' : 'index.html'
      res.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' }).end(fs.readFileSync(path.join(here, page)))
    } else if (req.url.startsWith('/looks/')) {
      // The design mocks. Only files inside company/design, only these types.
      const root = path.join(here, '..', 'company', 'design')
      let file = path.normalize(path.join(root, decodeURIComponent(req.url.split('?')[0].slice(7))))
      if (file.endsWith(path.sep)) file += 'index.html'
      const type = { '.html': 'text/html; charset=utf-8', '.jpg': 'image/jpeg', '.png': 'image/png', '.svg': 'image/svg+xml', '.mp4': 'video/mp4', '.wav': 'audio/wav', '.mp3': 'audio/mpeg' }[path.extname(file)]
      if (!type || !file.startsWith(root + path.sep) || !fs.existsSync(file)) { res.writeHead(404).end(); return }
      // Video needs to jump to any spot, so answer requests for a part of the file.
      const size = fs.statSync(file).size
      const part = /^bytes=(\d+)-(\d*)$/.exec(req.headers.range ?? '')
      if (part && +part[1] < size) {
        const start = +part[1], end = Math.min(part[2] ? +part[2] : size - 1, size - 1)
        res.writeHead(206, { 'content-type': type, 'content-range': `bytes ${start}-${end}/${size}`, 'content-length': end - start + 1, 'accept-ranges': 'bytes' })
        fs.createReadStream(file, { start, end }).pipe(res)
        return
      }
      res.writeHead(200, { 'content-type': type, 'content-length': size, 'accept-ranges': 'bytes', 'cache-control': 'no-store' })
      fs.createReadStream(file).pipe(res)
    } else res.writeHead(404).end()
  } catch (err) { console.error(err); res.writeHead(500).end('error') }
}).listen(PORT, '127.0.0.1', () => console.log(`Office open on http://localhost:${PORT}, watching ${project}`))
