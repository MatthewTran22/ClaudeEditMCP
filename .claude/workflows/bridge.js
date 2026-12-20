export const meta = {
  name: 'bridge',
  description: 'Builds the small server that lets Claude on the web reach the editor on someone\'s computer, with credits, then has it attacked and fixed',
  whenToUse: 'args: { root: absolute session folder }',
  phases: [{ title: 'Build' }, { title: 'Break' }, { title: 'Fix' }],
}
const { root } = args || {}
const TMP = String((args && args.tmp) || (typeof process !== 'undefined' && process.env && (process.env.TEMP || process.env.TMPDIR)) || '/tmp').split('\\').join('/').replace(/\/$/, '') // scratch folder for builds; override with args.tmp
if (!root) throw new Error('args.root is required')
const dir = `${root}\\bridge`
const BASE = `A founder sells video editing done by people's own Claude. Claude on the web cannot reach a person's computer, so a small server of ours, the bridge, sits between: Claude calls it over MCP, and a program on the person's computer keeps an outgoing connection open to it. No video passes through, only commands, words and small pictures. Read ${root}\\company\\PRODUCT_DECISIONS.md from "Two tools" to the end. Work only in ${dir}.

HOUSE RULES: all Rust, default gnu toolchain, CARGO_TARGET_DIR ${TMP}/edbridge, at most 4 build jobs, ports 4360 to 4369, listening on 127.0.0.1 only. Nothing goes online: no tunnels, no hosting, no accounts. Never touch ${root}\\editor, ${root}\\saved, ${root}\\office, ${root}\\company\\app, or programs you did not start. Open no windows. The founder is learning Rust: simple code, clear names, short comments that say why. He watches token use: be brief. Never say something works unless you ran it.

`
const SPEC = `WHAT IT DOES
1. Two small programs in one Cargo workspace: "bridge" (axum, rmcp 3.x streamable HTTP, SQLite through sqlx) and "helper", a stand-in for the desktop app until that exists.
2. Who is who, for now without accounts: the helper asks the bridge for a new person once and keeps a secret on the computer. The bridge gives back a personal link for Claude with a long random part, such as /c/<secret>/mcp. The helper's secret and the link's secret are different, stored only as hashes, and can be replaced. Leave one clear place where real sign-in (OAuth) takes over later.
3. Claude's side: exactly two tools, "search" (only reads) and "execute". Descriptions come from the connected helper when it is there, and from a saved copy when it is not, so Claude never sees an empty list.
4. Passing it on: the helper holds one WebSocket open, with heartbeats and reconnecting by itself. Many people at once, each only ever reaching their own computer. Calls have ids, limits on size, and answer inside 230 seconds; slower work returns a job number that can be asked about later. Every state gets a plain sentence Claude can repeat to the person: editor not running, computer asleep, two computers connected, newer version needed.
5. Credits: people start with 3 free. One credit is one finished video. Before making a video for Claude the helper must ask the bridge for a permit, which holds a credit; finished turns it into a charge, failed or timed out gives it back. The same job can never be charged twice, also after a crash or a repeated message. Looking, searching and changing cost nothing. With none left, the tool result says so in one sentence with a placeholder address, and no tool description ever mentions buying. A command on the bridge machine adds credits. Keep a ledger that always adds up.
6. Write down for each call: who (an id, not a secret), which tool, how long, sizes, worked or not. Never words, pictures or secrets.
7. The helper passes calls to the two-tool copy of the demo in ${root}\\lab (its README says how to start it; port 4350, start your own copy and stop it afterwards, and delete the test clips you make). Ask for the permit where a clip gets made.
8. PROTOCOL.md: the messages between bridge and app, exactly enough for other engineers to build the app's side. README.md: how to run and try it, and what it would need before going online.
`
phase('Build')
// Once it exists, pass built: true to go straight to attacking it.
const built = args.built ? `Read ${dir}\\BUILDER_REPORT.md.` : await agent(`${BASE}${SPEC}\nROLE: Engineer. Build it. Prove it with automated tests and one real run: an MCP client calls the personal link, the script runs in the lab copy through the helper, a clip is made and one credit is charged. Also try: helper off, helper dropping in the middle, credits used up, a failed job. Return under 300 words: what works and how you know, what does not, and what is not decided.`,
  { label: 'bridge:builder', phase: 'Build' })
if (!built) throw new Error('The builder returned nothing')

phase('Break')
const BUGS = { type: 'object', properties: { bugs: { type: 'array', items: { type: 'object', properties: { title: { type: 'string' }, severity: { type: 'string', enum: ['blocker', 'major', 'minor'] }, repro: { type: 'string' }, fix: { type: 'string' } }, required: ['title', 'severity', 'repro', 'fix'] } }, holds: { type: 'string' } }, required: ['bugs', 'holds'] }
const found = await agent(`${BASE}${SPEC}\nROLE: Breaker. Attack our own local copy of the bridge; change nothing in its code. Try to: reach another person's computer, guess or leak a secret, get videos without paying, get charged twice or lose a credit, confuse it with two helpers, dropped connections, repeated and reordered messages, a killed bridge in the middle of a job, huge messages, many calls at once, a helper that lies. Check the logs for words or secrets. Read the code for what you cannot trigger. Report only what you reproduced or can show in the code, at most 12, worst first.\n\nTHE BUILDER SAYS:\n${built}`,
  { label: 'bridge:breaker', phase: 'Break', schema: BUGS, model: 'opus' })

phase('Fix')
const fixed = await agent(`${BASE}${SPEC}\nROLE: Engineer. ${found ? `A breaker attacked the bridge. Fix every blocker and major and the cheap minors, each with a test that fails without the fix:\n${JSON.stringify(found.bugs, null, 1)}` : 'The breaker did not report. Review the bridge yourself for mixed-up people, double charges and leaked secrets, and fix what you find.'}\n\nRun all tests and the real run again, update PROTOCOL.md and README.md, and stop every program you started. Return under 250 words: what was fixed, what is still open, and what it needs before real people use it from claude.ai.`,
  { label: 'bridge:fixer', phase: 'Fix', model: 'sonnet' })
return { built, found, fixed: fixed ?? 'The fixer did not finish. The bugs above may still be there.' }
