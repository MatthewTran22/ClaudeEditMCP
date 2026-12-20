export const meta = {
  name: 'tools-test',
  description: 'Builds a two-tool version (search and execute) of the demo in a separate copy, then has fresh Claudes do the same job with both versions so the cost can be compared',
  whenToUse: 'args: { root: absolute session folder }',
  phases: [
    { title: 'Find out', detail: 'how others do it, and what can run scripts safely in Rust' },
    { title: 'Build', detail: 'a copy of the demo with two tools' },
    { title: 'Race', detail: 'same job, two tries each' },
  ],
}
const { root } = args || {}
const TMP = String((args && args.tmp) || (typeof process !== 'undefined' && process.env && (process.env.TEMP || process.env.TMPDIR)) || '/tmp').split('\\').join('/').replace(/\/$/, '') // scratch folder for builds; override with args.tmp
if (!root) throw new Error('args.root is required')
const lab = `${root}\\lab`
const SCRATCH = (args && args.scratch) || `${TMP}/edclip`
const BASE = `A founder is building a desktop video editor in Rust that people's Claude operates through MCP. He wants it cheap in tokens, like Cloudflare's "Code Mode": two tools, "search" to look up what is possible and "execute" to run a small script that does many steps at once. The working demo with 9 separate tools is in ${root}\\editor (source in src). Measured on a real job, finding and cutting 5 clips from a 2.5 hour stream: tool descriptions 1,300 tokens, transcript 25,000, 12 rounds. Never change or stop ${root}\\editor, ${root}\\saved, ${root}\\company\\app or ports 4317, 4318 and 4330 to 4349. Stop only programs you started, by process id. He watches token use: be brief.

`
phase('Find out')
const facts = await agent(`${BASE}ROLE: Researcher. Use web search, official sources first. Answer in under 600 words with links: (1) exactly how Cloudflare's Code Mode works, its two tools, the savings they report and for what kind of API; (2) what others found, good and bad, about script tools against many small tools, including how often models write broken scripts, and Anthropic's own advice on code execution with MCP and on loading tools only when needed; (3) whether Claude's desktop app, web and phone apps handle such a tool normally, and approval prompts for a tool that can change things; (4) the best way to run small scripts safely inside a Rust program on Windows with the gnu toolchain: boa, rquickjs, rhai, or a plain list of commands as JSON. Compare how well Claude writes each, limits on time and memory, and build trouble. Recommend one.`,
  { label: 'tools:research', phase: 'Find out' })

phase('Build')
const built = await agent(`${BASE}ROLE: Engineer. Copy ${root}\\editor\\src and Cargo.toml to ${lab} and turn the copy into a two-tool version: "search" and "execute", on port 4350. Reuse the demo's project and video code unchanged where you can. Copy ${root}\\editor\\library\\videoplayback-497469321\\project.json into the lab's own library, with its clips emptied, so nothing has to be listened to again; take Whisper from ${root}\\editor\\tools if needed at all.
The script can: read words between times, search words with some words around each hit, get loud moments, make, change, check and delete clips (by first and last words, with parts left out, pause length, shape, captions), look at pictures, and read status. Scripts can loop, filter and return only what they need. Put the everyday commands with one good example in the description of execute, so a simple job needs no search. Errors must say how to fix the script. Long reads stay allowed, because judging jokes needs the real words. Limits on time, memory and answer size. A failed script changes nothing.
Set CARGO_TARGET_DIR to ${TMP}/edlab. Look up crate APIs in ~/.cargo/registry. Copy ${SCRATCH}/tool.cjs to ${SCRATCH}/tool2.cjs with port 4350, and let it also take the arguments from a file: node tool2.cjs execute @file.json. Test it properly: a good script, a broken one, an endless loop, a huge answer, and a full job. Then start the release program in the background from ${lab} so it keeps running for the testers, with its own process id written to ${lab}\\pid.txt. Write ${lab}\\README.md: how to start it. Return under 250 words: the two descriptions' size in tokens, what you tested, and what is weak.

RESEARCH:\n${facts ?? 'No report. Decide yourself: a JavaScript engine in Rust unless there is a strong reason against it.'}`,
  { label: 'tools:build', phase: 'Build' })
if (!built) throw new Error('The two-tool version was not built')

phase('Race')
const JOB = (tool, extra) => `You are a person's everyday AI assistant, and a video editor is connected. Reach it only like this, in Bash:
  node "${SCRATCH}/${tool}"   (lists its tools with descriptions and inputs)
  node "${SCRATCH}/${tool}" <tool> '<json arguments>'   (calls one; pictures are saved and the path printed, open them with Read)${extra}
Use nothing else: no ffmpeg, browser, skills, other agents or other files. This is a test of whether the tools are enough and how much they cost, so be economical.

The video is already open in the editor. The person typed: "from the first hour of this stream, cut the 3 funniest moments into clips for tiktok. 15 to 45 seconds each, start on something interesting, end right on the best line". Start each clip name with "XX ". Leave any other clips alone. Make sure yours are finished. Then report in under 150 words: each clip's name, time and length, and anything about the tools that misled you or wasted a step.`
const runs = [
  { key: 'nine-1', tool: 'tool.cjs', tag: 'N1', extra: '' }, { key: 'nine-2', tool: 'tool.cjs', tag: 'N2', extra: '' },
  { key: 'two-1', tool: 'tool2.cjs', tag: 'T1', extra: '\n  Long arguments can come from a file you write in your temp folder: execute @file.json' }, { key: 'two-2', tool: 'tool2.cjs', tag: 'T2', extra: '\n  Long arguments can come from a file you write in your temp folder: execute @file.json' },
]
const results = await parallel(runs.map(r => () => agent(JOB(r.tool, r.extra).replace('"XX "', `"${r.tag} "`), { label: `tools:${r.key}`, phase: 'Race' })))
return { facts, built, results: runs.map((r, i) => ({ run: r.key, report: results[i] ?? 'NO REPORT' })) }
