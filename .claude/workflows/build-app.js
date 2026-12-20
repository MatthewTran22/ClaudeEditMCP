export const meta = {
  name: 'build-app',
  description: 'Design and developer teams build the real desktop editor end to end: design and architecture together, specialists in parallel, then test and fix rounds',
  whenToUse: 'args: { root: absolute session folder, video: absolute path of the long test video, rounds?: max test rounds, default 2 }',
  phases: [
    { title: 'Design', detail: 'layout, look, slop critic, polish' },
    { title: 'Architecture', detail: 'two architects, then a chief architect who scaffolds it' },
    { title: 'Build', detail: 'seven specialists in parallel' },
    { title: 'Integrate', detail: 'put together and run the real app' },
    { title: 'Test', detail: 'four testers' },
    { title: 'Fix', detail: 'bugs go back to whoever owns the code' },
  ],
}

const { root, video } = args || {}
const TMP = String((args && args.tmp) || (typeof process !== 'undefined' && process.env && (process.env.TEMP || process.env.TMPDIR)) || '/tmp').split('\\').join('/').replace(/\/$/, '') // scratch folder for builds; override with args.tmp
if (!root || !video) throw new Error('args.root and args.video are required')
const rounds = (args && args.rounds) || 2
const dir = `${root}\\company`
const app = `${dir}\\app`
const must = (value, who) => { if (value == null) throw new Error(`${who} returned nothing. Resume the run to try again.`); return value }

const BASE = `You are part of a small agent-run company building a desktop video editor in Rust that a person uses by hand and that Claude can also operate through MCP.

READ FIRST: ${dir}\\PRODUCT_DECISIONS.md. It beats everything else. Then the parts of ${dir}\\SPEC.md that concern you (it is long: read its headings, then only your sections). The working demo is in ${root}\\editor\\src. If ${dir}\\FIELD_NOTES.md exists, read it too: lessons from real edits, which count as requirements.

HOUSE RULES
- Never change, stop or use ${root}\\editor, ${root}\\saved, ${root}\\office, or ports 4317 and 4318. The founder is using them right now. The app lives in ${app}. Use ports 4330 to 4349.
- The long test video is ${video} (2 h 31 min, 640x360). Read it, never change it. Whisper and its models are in ${root}\\editor\\tools: use them from there.
- Local only. No accounts, no uploads, no publishing, no contacting anyone, no spending. Rust libraries from crates.io are fine; download nothing else.
- Stop every program you start, by its own process id. Never kill by name: the founder has ffmpeg, browsers and editors of their own running.
- The founder watches token use. Read only what you need, do not paste long files into your answer, take few screenshots, and stop when the work is done.
- Say plainly what does not work. Never report something as working unless you ran it.

`
const STACK = `TECH, fixed by the founder: everything in Rust. No TypeScript, no Node, no npm. Tauri 2 desktop app, Windows first, interface in Leptos built with Trunk. JavaScript only where the browser leaves no other way. ffmpeg and Whisper run as separate programs.
- Build with the default toolchain, which is gnu. The msvc one cannot link here, because the Visual Studio build tools are not installed, so do not use it. cargo tauri, trunk and the wasm32 target are installed. A small working Tauri window is in ${TMP}/edspike/hello: the release build needs --features tauri/custom-protocol, and WebView2Loader.dll must sit beside the program. Set CARGO_TARGET_DIR to ${TMP}/edbuild, because paths here are too long for Windows otherwise. Others build at the same time, so waiting for a lock is normal; use cargo check -p and cargo test -p on your own crate.
- Look up the current API of each crate in ~/.cargo/registry or docs.rs. Do not write it from memory.
- The founder is learning Rust and will read this code. Simplest form that works: few generics, no macros of our own, no unsafe, no unwrap outside tests, clear names, short comments that say why.

`
const SHOOT = `For screenshots use Bash, then look with the Read tool:
"/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" --headless --disable-gpu --hide-scrollbars --allow-file-access-from-files --user-data-dir="$(cygpath -w "$(mktemp -d)")" --window-size=1440,900 --virtual-time-budget=5000 --screenshot="<absolute Windows path>.png" "<address>"`

// ---------- Design and architecture at the same time ----------
const TASTE = `The founder's words about the first try: "it does not look like a video editor at all", "pleasing to the human eye", "the feel of a normal video editor", "very slopped". Use what all good editors share (media on one side, a big preview, details of the selected thing, a timeline with a ruler, playhead, clips with thumbnails, captions and sound waves) with a look of our own. Never copy CapCut's or anyone's branding, icons, colors or exact layout.
The look: serious and calm, like professional software. Neutral dark grays with no blue tint, tight spacing, small crisp readable type. Color appears only where it means something: kinds of clips, the playhead, what Claude changed.
Not allowed, because it reads as AI-made: purple or blue gradients, glowing edges, glass cards, everything in rounded boxes, emoji, big empty areas, oversized headings, the same gap everywhere, marketing words inside the app, gray text nobody can read.`

const designing = (async () => {
  const ux = must(await agent(`${BASE}${TASTE}\n\nROLE: UX designer. Write ${dir}\\design\\UX.md: the layout with sizes at 1440x900 and 1100x700; every panel; lanes for main video, overlays, text and sound; how files are dragged in, pasted and placed; what each click, drag and key does on the timeline; moving and resizing an image on the preview; a 2.5 hour timeline, with an overview strip and zooming; several finished clips from one long video; and the states: empty, getting a video ready, editing, Claude working, reviewing what Claude did, exporting, missing file. A person must see at a glance what Claude changed, play it, bring back one piece with one click, and undo it all. There is no chat box: the chat is Claude. Give the real words for every label and button, short and plain. Return the document.`,
    { label: 'design:ux', phase: 'Design' }), 'The UX designer')
  must(await agent(`${BASE}${TASTE}\n\nROLE: UI designer. Load the frontend-design skill if you have it. Build the look as a clickable mock in ${dir}\\design\\mock\\index.html: one file of plain HTML, CSS and a little JavaScript, no libraries. All colors, sizes and type as CSS variables at the top, because the engineers will lift the CSS straight into the app. Draw one consistent SVG icon set. Use the pictures in ${dir}\\design\\photos as stand-in footage and stills from the long video (take a few with ffmpeg) for a stream project; never draw cartoon people. States by address: #editing, #working (Claude mid-edit), #review, #export, #empty. Timeline must show an image overlay, text, music and a long video. It must hold at 1440x900 and 1100x700.\n\nUX DOCUMENT:\n${ux}\n\n${SHOOT}\nLook at your own work and fix it until you would put it in your portfolio. Return a short note on what is weak or fake.`,
    { label: 'design:ui', phase: 'Design' }), 'The UI designer')
  const critic = await agent(`${BASE}${TASTE}\n\nROLE: Design critic who uses video editors daily and spots lazy, generic, AI-looking work instantly. Review ${dir}\\design\\mock\\index.html in all its states at both sizes. ${SHOOT}\nDoes a stranger believe this is real, shipping software? Is it pleasing? Is the eye led to the preview and timeline? Check spacing, alignment, type, contrast, icon quality, timeline details, and whether Claude's changes are obvious. List at most 12 problems, worst first, each with an exact fix. Edit nothing.`,
    { label: 'design:critic', phase: 'Design' })
  return must(await agent(`${BASE}${TASTE}\n\nROLE: UI designer, finishing ${dir}\\design\\mock\\index.html. Fix what the critic found, then take it one step further. ${SHOOT}\nSave the final pictures as editing.png, working.png, review.png, export.png and empty.png beside it. Then write ${dir}\\DESIGN.md for the engineers: the variables, every component with its states and sizes, icons, motion, and what matters most to get right. Return 5 plain sentences about the result, including what is still weak.\n\nCRITIC:\n${critic ?? 'No report. Review it yourself first.'}`,
    { label: 'design:polish', phase: 'Design' }), 'The design polisher')
})()

const architecting = (async () => {
  const [engine, editing] = await parallel([
    () => agent(`${BASE}${STACK}ROLE: Engine architect. Write ${dir}\\architecture\\ENGINE.md: how to make a 2.5 hour project fast. Decide with evidence, by trying the risky parts in small throwaway programs under ${TMP}/edspike: instant seeking and smooth playing across cuts inside a Tauri window, with overlays and several sounds; formats the window cannot play; preview copies, thumbnails and sound waves made in pieces, in the order the person needs them; caching and its size; correcting Whisper's word times against the sound; composing several lanes at export with the graphics card and a fallback; memory. Meet the speed goals or say by how much you miss. Give numbers you measured. Under 1500 words plus figures.`,
      { label: 'dev:arch-engine', phase: 'Architecture' }),
    () => agent(`${BASE}${STACK}ROLE: Editing architect. Write ${dir}\\architecture\\EDITING.md: the heart of the app, independent of any window. The project file; media, lanes, clips, captions, effects; time without rounding drift; every edit as a command that can be undone; ripple and linked sound; the same footage used many times; captions following the words through cuts; copy and paste; bringing back what was cut; several finished clips from one long video; saving safely after every step; the person and Claude editing at once; Claude's MCP tools in full, cheap in tokens, covering media and overlays too, and how Claude on this computer reaches the running app. Think through 1,000 clips on a timeline. Show the main Rust types. Under 1800 words plus types.`,
      { label: 'dev:arch-editing', phase: 'Architecture' }),
  ])
  must(engine, 'The engine architect'); must(editing, 'The editing architect')
  return { engine, editing }
})()

const [look, plans] = await Promise.all([designing, architecting])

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
const PLAN = {
  type: 'object',
  properties: {
    modules: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          owner: { type: 'string', enum: KEYS },
          files: { type: 'array', items: { type: 'string' }, description: 'files or folders relative to the app, owned only by this engineer' },
          contract: { type: 'string', description: 'what to build, the exact types and functions others rely on, and how to know it is done' },
        },
        required: ['owner', 'files', 'contract'],
      },
    },
    risks: { type: 'string' },
  },
  required: ['modules', 'risks'],
}

phase('Architecture')
const plan = must(await agent(`${BASE}${STACK}ROLE: Chief architect. This app stands or falls on its architecture, so take the time it needs. Read ${dir}\\architecture\\ENGINE.md, ${dir}\\architecture\\EDITING.md, ${dir}\\DESIGN.md and ${dir}\\design\\UX.md. Settle every conflict and write ${dir}\\ARCHITECTURE.md: the parts, who depends on whom, how data flows for a click, a Claude edit and an export, threads and what may never block, errors, and the decisions with their reasons.

Then scaffold ${app}: a Cargo workspace whose crates match the parts, with the shared types, the commands and the messages between parts written for real, not as stubs, since seven engineers will build against them at the same time. Everything must pass cargo check, the window must open with an empty shell, and the same interface must also run in a normal browser through a development server on port 4330 using the real engine, so it can be tested without a screen.

Give each of these engineers one module, with no file owned twice:
${KEYS.map(k => `- ${k}: ${CREW[k]}`).join('\n')}
Save the split to ${dir}\\OWNERS.json as {"owner": ["path", ...]}. Return the modules.`,
  { label: 'dev:architect', phase: 'Architecture', schema: PLAN }), 'The chief architect')

// ---------- Build ----------
phase('Build')
const built = await parallel(plan.modules.map(m => () =>
  agent(`${BASE}${STACK}Read ${dir}\\ARCHITECTURE.md${['timeline', 'panels', 'playback', 'desktop'].includes(m.owner) ? `, ${dir}\\DESIGN.md and the mock in ${dir}\\design\\mock` : ''}.\n\nROLE: ${CREW[m.owner]}\nChange ONLY these paths: ${m.files.join(', ')}. Six others are building theirs right now. If you need a shared type changed, work around it and report it.\n\nYOUR MODULE:\n${m.contract}\n\nBuild it completely, not a sketch, with tests for what matters, and try it on the long video where that applies. Return under 400 words: what works and how you know, what does not, speeds you measured, and what the integrator must do.`,
    { label: `dev:${m.owner}`, phase: 'Build' })))
plan.modules.forEach((m, i) => must(built[i], `The ${m.owner} engineer`))

phase('Integrate')
let report = must(await agent(`${BASE}${STACK}Read ${dir}\\ARCHITECTURE.md.\n\nROLE: Integrator. Put the modules together into one working app. Make cargo fmt, cargo clippy -D warnings and all tests pass. Run it through the development server and go through a whole job yourself: open the long video, cut by hand, add an image, text and a sound, undo, let Claude's tools make a clip, export, and check the exported file. Compare the screen with the pictures in ${dir}\\design\\mock and fix what is far off. Measure the speed goals. Build the real Tauri program in release mode and confirm it opens, then close it again.\n${SHOOT}\nWrite ${dir}\\BUILD_REPORT.md: how to start the app and the development server, what works, what does not, speeds against goals. And ${dir}\\HOW_IT_WORKS.md: a short tour of the code for a founder new to Rust. Return the build report.\n\nENGINEERS:\n${plan.modules.map((m, i) => `## ${m.owner}\n${built[i]}`).join('\n\n')}`,
  { label: 'dev:integrator', phase: 'Integrate' }), 'The integrator')

// ---------- Test and fix ----------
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
  { key: 'product', role: 'Product tester. Edit like a person: drag in several videos, images and sounds, paste an image, trim, split, move, copy, overlay, caption, undo everything, close and reopen, export. Then do it with the 2.5 hour video and measure the speed goals. Watch exported files for the right length, sound in step and the right picture at the right time.' },
  { key: 'breaker', role: 'Breaker. Find where it loses work or falls over: kill it mid-edit and mid-export, broken, huge, silent and odd files, a file that was moved, two hundred quick edits, undo across everything, the person and Claude editing at once, a full cache, no graphics card.' },
  { key: 'ai', role: 'AI tester. Be a person\'s Claude that knows nothing but our MCP tools: read their names and descriptions, then use only them. Jobs: "find the 5 funniest moments in this stream and make clips", "cut my mistakes and pauses", "put this image on screen when I say the word plane", "add this music quietly", "undo that last thing". Report wording that misleads, missing abilities, wasted calls, and tokens used per job.' },
  { key: 'look', role: 'Look tester. Compare the running app with the pictures in the design folder at 1440x900 and 1100x700, in every state. Report what looks broken, cheap, misaligned, unreadable or generic, and anything that does not feel like a real video editor. The founder hates slop.' },
]
let open = [], missing = [], works = []
for (let round = 1; round <= rounds; round++) {
  phase('Test')
  const found = await parallel(TESTERS.map((t, i) => () =>
    agent(`${BASE}Read ${dir}\\BUILD_REPORT.md and ${dir}\\OWNERS.json.\n\nROLE: ${t.role}\n\nTest the built programs with your own data folder, with the development server on port ${4332 + i}. Other testers are working too. Never change ${app} and never fix anything: you report. ${SHOOT}\nReport only what you reproduced, at most 12 bugs, worst first.${open.length ? `\n\nThese were sent back last round. Recheck the ones in your area and report any that still happen, then look for new ones:\n${JSON.stringify(open.filter(b => b.foundBy === t.key), null, 1)}` : ''}`,
      { label: `qa:${t.key}`, phase: 'Test', schema: BUGS })))
  missing = TESTERS.filter((t, i) => !found[i]).map(t => t.key)
  works = found.flatMap((f, i) => (f ? [`${TESTERS[i].key}: ${f.works}`] : []))
  open = found.flatMap((f, i) => (f ? f.bugs.map(b => ({ ...b, foundBy: TESTERS[i].key })) : []))
  const serious = open.filter(b => b.severity !== 'minor').length
  log(`Round ${round}: ${open.length} bugs, ${serious} serious${missing.length ? `, no report from ${missing.join(', ')}` : ''}`)
  if (!open.length) break

  phase('Fix')
  const queues = KEYS.map(k => ({ owner: k, bugs: open.filter(b => b.owner === k) })).filter(q => q.bugs.length)
  const fixes = await parallel(queues.map(q => () =>
    agent(`${BASE}${STACK}Read ${dir}\\ARCHITECTURE.md.\n\nROLE: ${CREW[q.owner]}\nThe testers sent these back to you. Others are fixing theirs at the same time, so change only the paths listed under "${q.owner}" in ${dir}\\OWNERS.json. For each: reproduce it, find the cause, fix it, add a test that fails without the fix. Blockers and majors first. If the cause is in someone else's code, say where and what to change.\n\nBUGS:\n${JSON.stringify(q.bugs, null, 1)}\n\nReturn one line per bug.`,
      { label: `dev:${q.owner}`, phase: 'Fix' })))
  report = must(await agent(`${BASE}${STACK}ROLE: Integrator. Engineers fixed bugs in parallel. Make the changes they left for others, get fmt, clippy and all tests passing, build the release programs, and run through one whole job again. Update ${dir}\\BUILD_REPORT.md with the true state, including what is still broken. Return it.\n\n${queues.map((q, i) => `## ${q.owner}\n${fixes[i] ?? 'NO REPORT: assume these bugs are not fixed'}`).join('\n\n')}`,
    { label: 'dev:integrator', phase: 'Fix' }), 'The integrator')
}
return { look, risks: plan.risks, report, works, last_bugs_found: open, missing, note: 'Bugs found in the last round were sent for fixing but not tested again.' }
