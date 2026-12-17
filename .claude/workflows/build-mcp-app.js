export const meta = {
  name: 'build-mcp-app',
  description: 'Builds the app in two steps on the chief architect\'s foundation: first everything Claude needs through MCP, then the full editor screen. Tests and fixes after each',
  whenToUse: 'args: { root, video, modules: the chief architect\'s modules, step: "mcp" or "editor" }',
  phases: [{ title: 'Build' }, { title: 'Review' }, { title: 'Integrate' }, { title: 'Test' }, { title: 'Fix' }],
}
const { root, video, modules, step } = args || {}
if (!root || !video || !Array.isArray(modules) || !modules.length) throw new Error('args.root, args.video and args.modules are required')
if (step !== 'mcp' && step !== 'editor') throw new Error('args.step must be "mcp" or "editor"')
const dir = `${root}\\company`
const app = `${dir}\\app`
const must = (value, who) => { if (value == null) throw new Error(`${who} returned nothing. Resume the run to try again.`); return value }

const BASE = `You are part of a small agent-run company building a desktop video editor in Rust that a person uses by hand and that Claude can also operate through MCP.

READ FIRST: ${dir}\\FOUNDER_CHANGES.md. It beats everything else. Then the parts of ${dir}\\SPEC.md that concern you (it is long: read its headings, then only your sections). The working demo is in ${root}\\editor\\src. If ${dir}\\FIELD_NOTES.md exists, read it too: lessons from real edits, which count as requirements.

HOUSE RULES
- Never change, stop or use ${root}\\editor, ${root}\\saved, ${root}\\office, or ports 4317 and 4318. The founder is using them right now. The app lives in ${app}. Use ports 4330 to 4349.
- The long test video is ${video} (2 h 31 min, 640x360). Read it, never change it. Whisper and its models are in ${root}\\editor\\tools: use them from there.
- Local only. No accounts, no uploads, no publishing, no contacting anyone, no spending. Rust libraries from crates.io are fine; download nothing else.
- Stop every program you start, by its own process id. Never kill by name: the founder has ffmpeg, browsers and editors of their own running.
- The founder watches token use. Read only what you need, do not paste long files into your answer, take few screenshots, and stop when the work is done.
- Say plainly what does not work. Never report something as working unless you ran it.

`
const STACK = `TECH, fixed by the founder: everything in Rust. No TypeScript, no Node, no npm. Tauri 2 desktop app, Windows first, interface in Leptos built with Trunk. JavaScript only where the browser leaves no other way. ffmpeg and Whisper run as separate programs.
- Build with the default toolchain, which is gnu. The msvc one cannot link here, because the Visual Studio build tools are not installed, so do not use it. cargo tauri, trunk and the wasm32 target are installed. A small working Tauri window is in C:/Users/yourl/AppData/Local/Temp/edspike/hello: the release build needs --features tauri/custom-protocol, and WebView2Loader.dll must sit beside the program. Set CARGO_TARGET_DIR to C:/Users/yourl/AppData/Local/Temp/edbuild, because paths here are too long for Windows otherwise. Others build at the same time, so waiting for a lock is normal; use cargo check -p and cargo test -p on your own crate.
- Look up the current API of each crate in ~/.cargo/registry or docs.rs. Do not write it from memory.
- The founder is learning Rust and will read this code. Simplest form that works: few generics, no macros of our own, no unsafe, no unwrap outside tests, clear names, short comments that say why.

`
const SHOOT = `For screenshots use Bash, then look with the Read tool:
"/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" --headless --disable-gpu --hide-scrollbars --allow-file-access-from-files --user-data-dir="$(cygpath -w "$(mktemp -d)")" --window-size=1440,900 --virtual-time-budget=5000 --screenshot="<absolute Windows path>.png" "<address>"`

const CREW = {
  core: 'Core engineer. The project, every edit command, undo, saving, captions following cuts. The most tested part of the app.',
  media: 'Media engineer. Importing video, images and sound, thumbnails, sound waves, preview copies, speech to text with corrected word times, the cache, and export.',
  playback: 'Playback engineer. Instant seeking, smooth playing across cuts, overlays, text and several sounds in the preview.',
  claude: 'Claude engineer. The MCP server inside the app, all of Claude\'s tools, live on the open project, cheap in tokens.',
  timeline: 'Timeline engineer, in Leptos. The timeline: lanes, clips, trimming, dragging, snapping, zooming, the playhead, selection, keyboard, 1,000 clips at 60 frames a second.',
  panels: 'Interface engineer, in Leptos. Everything else on screen: media list, preview frame and handles, details panel, script, review of Claude\'s changes, export, and the design system from DESIGN.md.',
  desktop: 'Desktop engineer. The Tauri window, menus, file picking, dragging in and pasting files and images, talking between window and engine, a development server that runs the same interface and engine in a normal browser, logging, test tooling.',
}
const KEYS = Object.keys(CREW)
// The chief architect plans and checks on the strongest model. The people doing the work run on cheaper ones.
const WORKER = 'sonnet'
const LEAD = 'opus'
const FIRST = ['core', 'media', 'claude', 'desktop']
// Export needs the sound mixer and drawn text, which are playback's. Its on-screen player waits for the second step.
const SPLIT = { mcp: m => ({ ...m, files: m.files.filter(f => f.startsWith('crates/')), contract: `ONLY the sound mixer, the drawn text and effects, and the picture layers that export and quick previews need. Finish those first, since the media engineer is waiting for them. The on-screen player comes later.\n\n${m.contract}` }), editor: m => ({ ...m, files: m.files.filter(f => !f.startsWith('crates/')) }) }
const building = modules.flatMap(m => m.owner === 'playback' ? [SPLIT[step](m)] : FIRST.includes(m.owner) === (step === 'mcp') ? [m] : [])
const GOAL = step === 'mcp'
  ? `THIS STEP: everything Claude needs through MCP, and nothing more. The timeline and interface engineers and the on-screen player are on hold, so leave their shells alone. The window for now is simple, made by the desktop engineer from the existing interface kit in the approved style: add files by dragging, picking or pasting; see the media; see what Claude is doing, with Stop; a list of finished videos to watch in the window's own video player; what Claude changed, with Bring back; undo. It must also work with the window closed, from the tray.\nPASS TEST: one fresh Claude, using only search and execute, gets "I have this stream in my project, make me a highlight video" and delivers one of 2 to 4 minutes, with moments from across the stream, natural cuts, some zooms, a few sounds and labels, and clean sound.\n\n`
  : `THIS STEP: the full editor screen on top of the working engine: timeline, smooth playback and the whole interface, matching the approved design. Nothing Claude can do may break.\n\n`

phase('Build')
const built = await parallel(building.map(m => () =>
  agent(`${BASE}${STACK}${GOAL}Read ${dir}\\ARCHITECTURE.md${m.owner === 'core' || m.owner === 'claude' || m.owner === 'media' ? '' : `, ${dir}\\DESIGN.md and the mock in ${dir}\\design\\mock`}.\n\nROLE: ${CREW[m.owner]}\nChange ONLY these paths: ${m.files.join(', ')}${step === 'mcp' && m.owner === 'desktop' ? ', and one new page for the simple window inside the interface folder, which only you use' : ''}. Others are building theirs right now. If you need a shared type changed, work around it and report it.\n\nYOUR MODULE, as the architect wrote it (THIS STEP above wins where they differ):\n${m.contract}${m.owner === 'claude' ? `\n\nAlso yours: the connection to our server. It is already written and tested in ${root}\\bridge\\helper, with its messages in ${root}\\bridge\\PROTOCOL.md. Move that code into the app, off by default, and do not write it again. Do not change the bridge folder.` : ''}\n\nBuild it completely, not a sketch, with tests for what matters, and try it on the long video where that applies. Return under 400 words: what works and how you know, what does not, speeds you measured, and what the integrator must do.`,
    { label: `dev:${m.owner}`, phase: 'Build', model: WORKER })))
building.forEach((m, i) => must(built[i], `The ${m.owner} engineer`))

phase('Review')
const VERDICT = { type: 'object', properties: { modules: { type: 'array', items: { type: 'object', properties: { owner: { type: 'string', enum: KEYS }, good: { type: 'boolean' }, send_back: { type: 'string', description: 'exactly what to change and why, or empty' } }, required: ['owner', 'good', 'send_back'] } } }, required: ['modules'] }
const review = must(await agent(`${BASE}${STACK}${GOAL}ROLE: Chief architect, checking work you handed out. You delegate and judge; you do not write code here. Read ${dir}\\ARCHITECTURE.md, then for each module read the parts others depend on and the riskiest code, not everything, and run its tests. Judge: does it do what was asked, does it fit the others, is anything faked or claimed without proof, does it break a rule in FOUNDER_CHANGES.md, will it hold for a 2.5 hour video. Send a module back only for things that matter, with exact instructions.\n\nREPORTS:\n${building.map((m, i) => `## ${m.owner} (${m.files.join(', ')})\n${built[i]}`).join('\n\n')}`,
  { label: 'dev:architect', phase: 'Review', schema: VERDICT }), 'The chief architect')
const back = review.modules.filter(r => !r.good && r.send_back && building.some(m => m.owner === r.owner))
log(`Chief architect: ${building.length - back.length} modules accepted, ${back.length} sent back`)
const redone = await parallel(back.map(r => () =>
  agent(`${BASE}${STACK}${GOAL}Read ${dir}\\ARCHITECTURE.md.\n\nROLE: ${CREW[r.owner]}\nThe chief architect checked your module and sent it back. Change ONLY these paths: ${building.find(m => m.owner === r.owner).files.join(', ')}. Do what is asked, with tests, and return under 200 words on what changed and what is still open.\n\nFROM THE CHIEF ARCHITECT:\n${r.send_back}`,
    { label: `dev:${r.owner}`, phase: 'Review', model: WORKER }).then(t => `${r.owner}, after being sent back: ${t ?? 'NO REPORT: assume it is not fixed'}`)))

phase('Integrate')
let report = must(await agent(`${BASE}${STACK}${GOAL}Read ${dir}\\ARCHITECTURE.md.\n\nROLE: Integrator. Put the modules together into one working app. Make cargo fmt, cargo clippy -D warnings and all tests pass. Run it through the development server and do a whole job yourself with the long video, through execute${step === 'editor' ? ' and by hand' : ''}: many moments in one video, zooms, text, an image, sounds, undo, check, export. Look at frames of the exported file and read its sound back with Whisper. Build the real Tauri program in release mode, confirm it opens, then close it.\n${SHOOT}\nWrite ${dir}\\BUILD_REPORT.md: how to start the app and the development server, what works, what does not, speeds. And ${dir}\\HOW_IT_WORKS.md: a short tour of the code for a founder new to Rust. Commit only ${app} and these two files to git when tests pass. Return the build report.\n\nENGINEERS:\n${building.map((m, i) => `## ${m.owner}\n${built[i]}`).join('\n\n')}\n\n${redone.map((r, i) => r ?? `${back[i].owner}: the redo failed, assume it is not fixed`).join('\n\n')}`,
  { label: 'dev:integrator', phase: 'Integrate', model: LEAD }), 'The integrator')

const BUGS = {
  type: 'object',
  properties: {
    bugs: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          title: { type: 'string' },
          severity: { type: 'string', enum: ['blocker', 'major', 'minor'] },
          owner: { type: 'string', enum: KEYS, description: 'who owns the broken code, from OWNERS.json' },
          repro: { type: 'string' },
          expected: { type: 'string' },
          actual: { type: 'string' },
        },
        required: ['title', 'severity', 'owner', 'repro', 'expected', 'actual'],
      },
    },
    works: { type: 'string', description: 'what you tried that works, in under 120 words' },
  },
  required: ['bugs', 'works'],
}
const TESTERS = [
  { key: 'ai', role: 'AI tester. You are a person\'s Claude and know nothing but our MCP tools: read their names and descriptions, then use only them, with no other commands for the job itself. Do the pass test first and save the video as company\\tests\\highlight-round-N.mp4. Then short ones: "put this image on screen when she says plane", "make it shorter", "undo that". Afterwards, outside the role, check the files with frames and Whisper: every line whole, no choppy cuts, effects on the right moment, sound level. Report wording that misleads, missing abilities, wasted calls and tokens per job.' },
  { key: 'breaker', role: 'Breaker. Try to lose work or destroy something. Through execute: delete or change original files, reach other files, run forever, fill the disk, break the undo, leave half a change behind. Around it: kill the app in the middle of an edit and an export, broken, silent, huge and odd files, a file that was moved, the person and Claude changing things at once.' },
  step === 'mcp'
    ? { key: 'product', role: 'Product tester. Be a person with the simple window: add videos, images and sounds by dragging and pasting, watch what Claude does, stop it, play the result, bring back a cut, undo, close and reopen, use it with the window closed. Check it on the 2.5 hour video. Say what would confuse a normal person and what looks cheap.' }
    : { key: 'product', role: 'Product tester. Edit by hand like a person: trim, split, move, copy, paste an image, overlay, text, sounds, captions, undo, reopen, export, also on the 2.5 hour video, and measure the speed goals. Compare every state with the design pictures and report what looks broken, cheap or unlike a real video editor.' },
]
const rounds = 2
let open = [], missing = [], works = []
for (let round = 1; round <= rounds; round++) {
  phase('Test')
  const found = await parallel(TESTERS.map((t, i) => () =>
    agent(`${BASE}${GOAL}Read ${dir}\\BUILD_REPORT.md and ${dir}\\OWNERS.json.\n\nROLE: ${t.role.replace('round-N', `${step}-round-${round}`)}\n\nTest the built programs with your own data folder, with the development server on port ${4332 + i}. Other testers are working too. Never change ${app} and never fix anything: you report. ${SHOOT}\nReport only what you reproduced, at most 12 bugs, worst first.${open.length ? `\n\nThese were sent back last round. Recheck yours and report any that still happen, then look for new ones:\n${JSON.stringify(open.filter(b => b.foundBy === t.key), null, 1)}` : ''}`,
      { label: `qa:${t.key}`, phase: 'Test', schema: BUGS, model: WORKER })))
  missing = TESTERS.filter((t, i) => !found[i]).map(t => t.key)
  works = found.flatMap((f, i) => (f ? [`${TESTERS[i].key}: ${f.works}`] : []))
  open = found.flatMap((f, i) => (f ? f.bugs.map(b => ({ ...b, foundBy: TESTERS[i].key })) : []))
  log(`Round ${round}: ${open.length} bugs, ${open.filter(b => b.severity !== 'minor').length} serious${missing.length ? `, no report from ${missing.join(', ')}` : ''}`)
  if (!open.length) break
  phase('Fix')
  const queues = KEYS.map(k => ({ owner: k, bugs: open.filter(b => b.owner === k) })).filter(q => q.bugs.length)
  const fixes = await parallel(queues.map(q => () =>
    agent(`${BASE}${STACK}${GOAL}Read ${dir}\\ARCHITECTURE.md.\n\nROLE: ${CREW[q.owner]}\nThe testers sent these back to you. Others are fixing theirs at the same time, so change only the paths listed under "${q.owner}" in ${dir}\\OWNERS.json${q.owner === 'desktop' ? ' and the simple window' : ''}. For each: reproduce it, find the cause, fix it, add a test that fails without the fix. Blockers and majors first; minors only if quick. If the cause is in someone else's code, say where and what to change.\n\nBUGS:\n${JSON.stringify(q.bugs, null, 1)}\n\nReturn one line per bug.`,
      { label: `dev:${q.owner}`, phase: 'Fix', model: WORKER })))
  report = must(await agent(`${BASE}${STACK}${GOAL}ROLE: Integrator. Engineers fixed bugs in parallel. Make the changes they left for others, get fmt, clippy and all tests passing, build the release programs, and do one whole job again through execute. Update ${dir}\\BUILD_REPORT.md with the true state, including what is still broken, and commit ${app} and the report to git. Return the report.\n\n${queues.map((q, i) => `## ${q.owner}\n${fixes[i] ?? 'NO REPORT: assume these bugs are not fixed'}`).join('\n\n')}`,
    { label: 'dev:integrator', phase: 'Fix', model: LEAD }), 'The integrator')
}
return { step, report, works, last_bugs_found: open, missing, note: 'Bugs found in the last round were sent for fixing but not tested again.' }
