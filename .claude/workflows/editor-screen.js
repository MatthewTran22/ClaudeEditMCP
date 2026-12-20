export const meta = {
  name: 'editor-screen',
  description: 'Builds the approved editor screen into the real desktop app: timeline with the reel left and raw footage right, live player, panels. Then puts together, tests and fixes',
  whenToUse: 'args: { root: absolute project folder, scratch: absolute scratch folder, video: absolute path of the long test video }',
  phases: [{ title: 'Base' }, { title: 'Build' }, { title: 'Put together' }, { title: 'Test' }, { title: 'Fix' }],
}
const { root, scratch, video } = args || {}
const TMP = String((args && args.tmp) || (typeof process !== 'undefined' && process.env && (process.env.TEMP || process.env.TMPDIR)) || '/tmp').split('\\').join('/').replace(/\/$/, '') // scratch folder for builds; override with args.tmp
if (!root || !scratch || !video) throw new Error('args.root, args.scratch and args.video are required')
const rel = `${scratch}/rel-editor`
const BASE = `You work on a desktop video editor in Rust (Tauri 2, Leptos, a local engine) that a person uses by hand and that their own Claude operates through two MCP tools. Project: ${root}. App workspace: ${root}/company/app.
READ FIRST, once: company/REEL.md (what you build), then the parts of company/ARCHITECTURE.md, company/DESIGN.md, company/design/UX.md and company/PRODUCT_DECISIONS.md that touch your job, and open the pictures in company/design/mock. REEL.md wins over the others, except PRODUCT_DECISIONS.md. The founder approved the mock and is annoyed that the real app does not look like it yet: match it, do not redesign it.

RULES
- NEVER play sound out loud. Test browsers run headless with --mute-audio. Never open a video in a player or a visible window. Check sound by measuring samples.
- The founder is using this computer. One heavy command at a time, keep jobs = 4, test only crates you touched. Do not change processor priority or limits. Stop only programs you started, by process id.
- Ports 4317, 4318, 4345, 4346 and the folders ${scratch}/rel and ${scratch}/rel-slices belong to someone else: leave them. Use ports from 4370 up and your own folders under ${scratch}/editor. Test projects are copies there; the finished words of the stream are in ${TMP}/edtest/stream (copy words/, cache/ and facts.json, and the first line of steps.jsonl with project.json; change nothing there).
- ${video} is only ever read. No downloads except Rust crates through cargo, no installs, accounts or anything online. No TypeScript or Node in the product, no Visual Studio.
- Never run cargo fmt --all: format only your own crates with cargo fmt -p.
- Do not commit; the integrator does. Delete nothing outside your own test folders.
- Match the code around you. Simple, well named code, short comments that say why. No placeholders and no buttons that do nothing: leave a thing out and say so instead. Every new rule gets a test that fails without it.
- Others work in the same folder at the same time. Change only your own files. If their half-done work breaks your build, wait a minute and try again, or build only your crate. Needs from others go in your report.
- Be careful with tokens: read what you need, take few pictures, do not print long logs. Report under 300 words: what works and how you checked it, what does not, what others must know.

`
const BUGS = { type: 'object', properties: {
  worked: { type: 'string', description: 'what was tried and works, under 200 words' },
  bugs: { type: 'array', items: { type: 'object', properties: {
    title: { type: 'string' }, severity: { type: 'string', enum: ['blocker', 'major', 'minor'] },
    steps: { type: 'string', description: 'exact steps, what happened, what should happen' },
  }, required: ['title', 'severity', 'steps'] } },
}, required: ['worked', 'bugs'] }

phase('Base')
const base = await agent(`${BASE}ROLE: Lead engineer. The page at "/" (ui/shell with timeline, player, panels) is an empty shell; the plain page in ui/simple works. Lay the base so five engineers can work at once without waiting:
1. The stored types and commands for raw footage (RawPart, Timeline.raw, UseRaw, turning a clip into raw and back), serde defaults so old projects open, laid out for the page: one plain function that gives where the reel ends, where raw parts are drawn and which time the ruler shows at a place, with tests. Bodies that are large may refuse plainly for now; say who fills them.
2. Everything the page parts need from each other in ui/state: selection, view (with the squeezed raw part), playhead in the reel or in the raw footage, drags, what is playing, dialogs. Signatures that each engineer builds against.
3. The desktop window opens the full editor; the plain page stays reachable with EDITOR_PAGE=simple until the full one can do everything it can.
Owners after you: core+claude (crates/core, crates/desk, crates/claude), player (ui/player, crates/playback, crates/engine, crates/media), timeline (ui/timeline), left (ui/kit and the left side of ui/panels: media, words, text, effects), right (the rest of ui/panels: top bar, preview frame, details, changes, export, dialogs; and ui/shell). Split ui/panels files so that left and right never touch the same file. Done when all builds, also for wasm, and existing tests pass. Report the exact names and signatures per owner.`,
  { label: 'ed:lead', phase: 'Base', model: 'opus', effort: 'high' })
if (!base) throw new Error('The lead returned nothing')

phase('Build')
const M = o => `Your contract is also in company/MODULES.json under the owner "${o}": build all of it that concerns your files, in its order, with REEL.md on top.`
const JOBS = [
  ['reel', `Owner of crates/core, crates/desk and crates/claude (not src/bridge). Build raw footage through every command, undo, saving and "What Claude changed"; and everything under "Through Claude": project(), t.stretch, t.done, the new guides word for word, execute and search texts within their limits (1,100 tokens, 10,000 bytes). Old slice functions keep working. Test a job of three stretches with a change in between and a good one that stays locked.`],
  ['player', `Owner of ui/player, crates/playback, crates/engine and crates/media. ${M('playback')} The reel must play smoothly and in sync straight from the timeline, with zooms, texts, pictures and sounds on top, also right after an edit. Raw footage plays as source view. The page never starts sound by itself: playing only ever begins with a press by the person. Measure with numbers on the long stream.`],
  ['timeline', `Owner of ui/timeline. ${M('timeline')} Then everything on the timeline under "On screen" in REEL.md: raw part, squeezed fit, stretches line, two kinds of ruler time, Add to reel.`],
  ['left', `Owner of ui/kit and the left side of ui/panels. ${M('panels')} Yours are its points 1 to 4. Finish the kit first, since others use it. Take in what the plain page can do with files (adding, pasting, words progress, missing files).`],
  ['right', `Owner of the rest of ui/panels and ui/shell. ${M('panels')} Yours are its points 5 to 10. Take in what the plain page can do with Claude: the Allow question, connections, Stop, Pause and Continue, the address to copy, finished videos, undo and redo. Until the kit has a control you need, agree on its shape from the mock and say so in app/requests.`],
]
const built = await parallel(JOBS.map(([key, job]) => () =>
  agent(`${BASE}ROLE: ${job}\n\nTHE LEAD'S BASE:\n${base}`, { label: `ed:${key}`, phase: 'Build', model: 'sonnet', effort: 'medium' })))
const reports = JOBS.map(([key], i) => `## ${key}\n${built[i] ?? 'NO REPORT: this engineer did not finish. Look at what is there and finish it.'}`).join('\n\n')

phase('Put together')
const whole = await agent(`${BASE}ROLE: Integrator and reviewer. Five engineers built in parallel. Read the whole change with fresh eyes against REEL.md and ARCHITECTURE.md: wrong layer, the same thing built twice, promises the code does not keep, buttons that do nothing, anything that can start sound by itself, anything slow on a 2.5 hour recording. Fix it, do the requests between owners, make the whole thing build. Compare headless pictures of the real editor with each picture of the mock at 1440x900 and 1100x700, and fix what differs. Then fmt of our crates, clippy without warnings, all tests. Walk through all four points under "Done when" in REEL.md on a copy of the stream, the first one in a headless browser: do not open the desktop window, the founder is at the screen.
Make a release build into ${rel} (crates/desktop/release.ps1 -Out), with editor.exe opening the full editor. Commit to git in a few clear commits, each message ending with the line "Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>". Update company/BUILD_REPORT.md. Report honestly what differs from the mock, what was measured and what is not built, and the exact command to start the test program.

REPORTS\n${reports}`, { label: 'ed:integrate', phase: 'Put together', model: 'opus', effort: 'high' })
if (!whole) throw new Error('The integrator returned nothing')

phase('Test')
const TEST = `${BASE}You test the release build in ${rel} in a headless, muted browser. Change no code. Report only what you saw happen, with exact steps.\n\nINTEGRATOR'S REPORT:\n${whole}\n\n`
const [hand, claude] = await parallel([
  () => agent(`${TEST}ROLE: Someone who used CapCut before and opens this editor for the first time, with the 2.5 hour stream. By mouse and keys only: make a reel of six clips from the first half hour, trim, split, move and delete some, undo and redo, add a title, a picture, a sound and a zoom, play parts and measure that picture and sound move on together, then export and check the file. Be a harsh judge of looks too: put your pictures next to the mock and name everything that is cut off, overlaps, is empty, does nothing or looks cheap.`,
    { label: 'ed:test-hand', phase: 'Test', model: 'sonnet', effort: 'medium', schema: BUGS }),
  () => agent(`${TEST}ROLE: A customer's everyday Claude, with the editor open in the browser beside you. Read the tool descriptions and follow them. The customer typed "make me a funny highlight reel of my stream". Do three stretches of 30 minutes. Where you would stop for the customer, play the customer: "the second clip is too long", "put that fire joke back", "good, go on". After each step look at the open timeline: reel on the left, raw footage on the right, right times, new clips marked, nothing playing by itself. Edit something by hand in the page while Claude is in the middle of a stretch. Then judge the reel from what will be heard: dead lines, cut off sentences, does it make sense from left to right.`,
    { label: 'ed:test-claude', phase: 'Test', model: 'sonnet', effort: 'medium', schema: BUGS }),
])
const bugs = [...(hand?.bugs ?? []), ...(claude?.bugs ?? [])]
log(`${bugs.length} bugs found${hand ? '' : '; the test by hand did not finish'}${claude ? '' : '; the test with Claude did not finish'}`)
if (!bugs.length) return { whole, hand, claude, fixed: null }

phase('Fix')
const fixed = await agent(`${BASE}ROLE: Integrator, last round. Two testers found the bugs below. For each: make it happen, fix the cause, add a test where one can catch it. Blockers and majors first; a minor one may stay if the fix is risky, and then goes in BUILD_REPORT.md. If it is not a bug, say why. Then clippy, all tests, a fresh release build into ${rel}, pictures of the five states of the mock saved in ${scratch}/editor/final, and commit as before (same last line in the message). Report under 350 words: each bug and what happened to it, test numbers as you saw them, what is still broken or differs from the mock.

BUGS\n${JSON.stringify(bugs, null, 1)}`, { label: 'ed:fix', phase: 'Fix', model: 'opus', effort: 'high' })
return { whole, hand, claude, fixed: fixed ?? 'The fixer did not finish: bugs may still be open.' }
