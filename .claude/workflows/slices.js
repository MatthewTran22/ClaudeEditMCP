export const meta = {
  name: 'slices',
  description: 'Builds the slice by slice flow from company/SLICES.md: a lead lays the base, five specialists build in parallel, then review, put together, test and fix',
  whenToUse: 'args: { root: absolute project folder, scratch: absolute scratch folder, video: absolute path of the long test video }',
  phases: [{ title: 'Base' }, { title: 'Build' }, { title: 'Put together' }, { title: 'Test' }, { title: 'Fix' }],
}
const { root, scratch, video } = args || {}
if (!root || !scratch || !video) throw new Error('args.root, args.scratch and args.video are required')

const BASE = `You work on a desktop video editor in Rust that a person's own Claude operates through two MCP tools. Project: ${root}. App workspace: ${root}/company/app. Bridge server: ${root}/bridge.
READ FIRST, once: company/SLICES.md (the plan you build), then only the parts of company/ARCHITECTURE.md and company/PRODUCT_DECISIONS.md that touch your job. SLICES.md wins over ARCHITECTURE.md, PRODUCT_DECISIONS.md wins over both.

RULES
- NEVER play sound. Do not open a video or sound in a player or a normal browser window. Test browsers run headless with --mute-audio. Check sound by measuring the file.
- The founder is using this computer. One heavy command at a time, keep jobs = 4, test only the crates you touched (cargo test -p ...). Do not change processor priority or limits. Stop only programs you started, by process id.
- Two programs on ports 4345/4346 and 4317 belong to someone else: leave them, and leave ${scratch}/rel alone. Use your own ports from 4360 up and your own test folders under ${scratch}/slices.
- ${video} is only ever read. No downloads, installs, accounts or anything online. No TypeScript or Node in the product, no Visual Studio.
- Never run cargo fmt --all (it also rewrites the bridge): format only your own crates with cargo fmt -p.
- Do not commit; the integrator does. Do not delete anything outside your own test folders.
- Match the code around you. Simple, well named code with short comments that say why. No placeholder code: if something is not done, say so. Every new rule gets a test that fails without it.
- Other engineers work in the same folder at the same time. Change only your own files. If their half-done work breaks your build, wait a minute and try again, or build only your crate. If you need a change in someone else's files, put it in your report.
- Be careful with tokens: read what you need, do not print long logs, keep your report under 300 words: what works and how you checked it, what does not, what others must know.

`
const BUGS = { type: 'object', properties: {
  worked: { type: 'string', description: 'what was tried and works, under 200 words' },
  bugs: { type: 'array', items: { type: 'object', properties: {
    title: { type: 'string' }, owner: { type: 'string', enum: ['core', 'claude', 'media', 'page', 'bridge'] },
    severity: { type: 'string', enum: ['blocker', 'major', 'minor'] },
    steps: { type: 'string', description: 'exact steps, what happened, what should happen' },
  }, required: ['title', 'owner', 'severity', 'steps'] } },
}, required: ['worked', 'bugs'] }

phase('Base')
const base = await agent(`${BASE}ROLE: Lead engineer. Lay the base so five engineers can then work at the same time without waiting for each other. Add, across the crates, every shared type and signature that SLICES.md needs: SliceId, Slice, SliceState, Timeline.slices, Clip.slice, the commands (with a plain refusal as a temporary body where the logic is large), the stretch and size on the export order, the preview request, status and address for the page, and the request that says what the person is watching. Keep old projects opening and old signatures working. The bodies are for the others; do not build them.
Owners after you: core (crates/core, crates/desk), claude (crates/claude except src/bridge), media (crates/media, crates/playback, crates/engine), page (ui/*, crates/messages if needed), bridge (${root}/bridge and crates/claude/src/bridge).
Done when the whole workspace builds, also for wasm, and the existing core, desk and claude tests pass. Report the exact new names and signatures, per owner, and who fills in which body.`,
  { label: 'base:lead', phase: 'Base', model: 'opus', effort: 'high' })
if (!base) throw new Error('The lead returned nothing')

phase('Build')
const JOBS = [
  ['core', `Owner of crates/core and crates/desk. Build how slices are stored: the commands, clips of one slice staying together, split, cut, freeze, pauses and paste handing the slice on, dropping and bringing back, moving a slice with its clips, "Good means hands off" for Claude (checked in one place for every command, including ones on things tied to a good slice's clips), undo and redo, rows in "What Claude changed", and all three points under "What check() must catch now". Test it hard: random command sequences must keep slices together, keep every clip, and never let Claude change a good slice. Also the two known bugs in BUILD_REPORT.md: no one-click undo when Claude only renamed something, and the missing first "Added" row.`],
  ['claude', `Owner of crates/claude except src/bridge. Build everything under "What Claude can do": the new functions, guide() with the two texts word for word, the updated execute and search texts within their limits, the read-coverage nudge saved per project, and project() with what the person is watching and the next step. Error messages tell Claude what to do next. Also in BUILD_REPORT.md: an allowed connection must be removable after a restart. Write a test that does a whole job through scripts: list, keep, edit one, show, good, refused change, open again, order, check, export.`],
  ['media', `Owner of crates/media, crates/playback and crates/engine. Build everything under "Watching": exporting a stretch, previews kept by fingerprint and never shown stale, what the person is watching kept for project(), and 1080p by default with a size option. Measure on the real stream: how long a 30 second slice preview takes, and that a 1080p export has the right size, length, loudness and sound in sync. Add --mute-audio to every test browser the engine starts.`],
  ['page', `Owner of ui/*. Build everything under "The window" in ui/simple, with the approved look from company/design/mock and the ui kit. Remove every autoplay. Tell the engine what is being watched and where it is stopped. Look at your work in headless pictures at 1100x750 and 1600x1000, with no slices, with 12 slices in mixed states, and with long names, and fix what looks cramped or unclear. Words on screen are plain and short, for someone who has never edited a video.`],
  ['bridge', `Owner of ${root}/bridge and crates/claude/src/bridge. Build "Access instead of credits". Remove the credit code instead of leaving it beside the new code, update PROTOCOL.md and README.md, and keep every test that still makes sense, rewritten for access. Think like someone who wants free videos: a changed app, the same edit under a new name, two computers, a permit asked twice, the clock set back. Say honestly which of these cannot be stopped.`],
]
const built = await parallel(JOBS.map(([key, job]) => () =>
  agent(`${BASE}ROLE: ${job}\n\nTHE LEAD'S BASE:\n${base}`, { label: `build:${key}`, phase: 'Build', model: 'sonnet', effort: 'medium' })))
const reports = JOBS.map(([key], i) => `## ${key}\n${built[i] ?? 'NO REPORT: this engineer did not finish. Look at what is there and finish it.'}`).join('\n\n')

phase('Put together')
const whole = await agent(`${BASE}ROLE: Integrator and reviewer. Five engineers built in parallel. First read the whole change (git diff) with fresh eyes against SLICES.md and ARCHITECTURE.md: wrong layer, the same thing built twice, promises in reports that the code does not keep, a way for Claude to change a good slice or delete for good, anything that can play sound by itself. Fix what you find, do the requests between owners, and make the whole thing build. Then fmt (only our crates), clippy without warnings, all tests of the app and the bridge, and one whole job through execute on the real stream in your own test home: list, keep, edit two slices, show, good, order, check, export at 1080p.
Make a release build into ${scratch}/rel-slices (crates/desktop/release.ps1 -Out; the other rel folder must stay). It must hold editor-dev-claude.exe too, and the speech tools.
Then commit to git in a few clear commits, each message ending with the line "Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>". Update company/BUILD_REPORT.md: what works, how it was checked, what is still broken. Report the exact command to start the release build with its own home, project and ports.

REPORTS\n${reports}`, { label: 'integrate', phase: 'Put together', model: 'opus', effort: 'high' })
if (!whole) throw new Error('The integrator returned nothing')

phase('Test')
const TEST = `${BASE}You test the release build in ${scratch}/rel-slices. Change no code. Use your own home, project and ports; words that were already made can be seeded as the integrator did, to save the graphics card. Report only bugs you saw happen, with exact steps.\n\nINTEGRATOR'S REPORT:\n${whole}\n\n`
const [customer, breaker] = await parallel([
  () => agent(`${TEST}ROLE: You are a customer's everyday Claude, and the editor's two tools are all you have for editing. Read the tool descriptions first and follow what they tell you, as a fresh Claude would. Your customer typed: "i have a stream in my project, make me a funny highlight video for youtube". Work slice by slice as the tools say. Where you would stop and wait for the customer, play the customer yourself, briefly and a bit difficult: drop some moments, ask for one that is missing, say "end this one earlier", "that sound is annoying" and "fix this" while the app says you are watching a certain slice. Do 8 slices, then order, check, show and export. After 4 slices, start over as if it were a new chat: use only what project() and the tools tell you. Judge the result: did you read the whole recording, are there dead lines, does it end on a whole sentence, what did the guides get wrong or leave out. Put problems with the tools in bugs, and in "worked" put the list of slices, the export's path, the rounds and roughly the tokens used.`,
    { label: 'test:customer', phase: 'Test', model: 'sonnet', effort: 'medium', schema: BUGS }),
  () => agent(`${TEST}ROLE: Breaker. Try to break slices, the page and the access rules. Ideas: Claude changes a good slice through every command you can find, also by undo, pasting, whole-edit commands and things on top; a preview that shows an old version; undo across keep, drop and good; the person and Claude changing one slice at once; closing the app in the middle of a preview; a project from before slices; 200 slices; an empty slice; anything that plays by itself; videos without access. Use headless muted Edge for the page.`,
    { label: 'test:breaker', phase: 'Test', model: 'sonnet', effort: 'medium', schema: BUGS }),
])
const bugs = [...(customer?.bugs ?? []), ...(breaker?.bugs ?? [])]
log(`${bugs.length} bugs found${customer ? '' : '; the customer test did not finish'}${breaker ? '' : '; the breaker did not finish'}`)
if (!bugs.length) return { whole, customer, breaker, fixed: null }

phase('Fix')
const fixed = await agent(`${BASE}ROLE: Integrator, last round. Two testers found the bugs below. For each: make it happen, find the cause, fix the cause, add a test. Blockers and majors first; a minor one may stay if the fix is risky, and then goes in BUILD_REPORT.md. Doubt them: if it is not a bug, say why. Then clippy, all tests, a fresh release build into ${scratch}/rel-slices, and commit as before (same last line in the message). Report under 350 words: each bug and what happened to it, test numbers as you saw them, what is still broken.

BUGS\n${JSON.stringify(bugs, null, 1)}`, { label: 'fix', phase: 'Fix', model: 'opus', effort: 'high' })
return { whole, customer, breaker, fixed: fixed ?? 'The fixer did not finish: bugs may still be open.' }
