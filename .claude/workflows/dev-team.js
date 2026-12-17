export const meta = {
  name: 'dev-team',
  description: 'Dev team: specialist engineers build the app in parallel, or fix the bugs the test teams send back',
  whenToUse: 'After SPEC.md exists. args: { dir: absolute company folder }. To fix bugs: { dir, bugs: [...] } as returned by qa-team',
  phases: [
    { title: 'Architect', detail: 'scaffold, then give each specialist their own files' },
    { title: 'Build', detail: 'specialists build in parallel' },
    { title: 'Fix', detail: 'each bug goes to the specialist who owns that code' },
    { title: 'Integrate', detail: 'wire up, build, run the tests' },
  ],
}

const dir = args && args.dir
if (!dir) throw new Error('args.dir is required')
const bugs = (args && args.bugs) || null

// The founder's choice. It overrides anything the spec says.
const STACK = `STACK, fixed by the founder and above anything in the spec: everything is Rust. No TypeScript, no Node, no npm.
- Desktop app: Tauri 2, Windows first. Interface: Leptos, built with Trunk. JavaScript only where the browser leaves no other way, such as controlling video playback.
- A core crate holds the project, the edit list, undo and every edit operation, and knows nothing about windows. The app, Claude's tools and the tests all go through it. It comes with a small command line program that runs every operation, so testers can use it without a screen.
- Video: ffmpeg run as a separate program. Footage stays on the customer's computer.
- Cloud: one small axum server with SQLite through sqlx, for accounts, Stripe, and the MCP endpoint (rmcp 3.x) that passes Claude's calls to the signed-in desktop app.
- A Cargo workspace with one crate per specialist, so each can check their own with cargo check -p and cargo test -p while others are mid-edit. Look up each crate's current API in ~/.cargo/registry or docs.rs; do not write it from memory.
- Windows paths here are very long: set CARGO_TARGET_DIR to a short folder under the user's temp directory. This machine's Rust default is the gnu toolchain; Tauri wants msvc, and Visual Studio 2022 is installed.
- The founder is learning Rust and will read this later. Prefer the simplest form that works: few generics, no macros of our own, no unsafe, no unwrap outside tests, clear names, short comments that say why.`

const CREW = {
  frontend: 'Front-end engineer, in Leptos. The editor window, matching the chosen design in DESIGN.md closely: timeline, preview, media, details panel, keyboard shortcuts. It must stay smooth with a 30 minute video.',
  engine: 'Video engine engineer. Core crate, cutting, captions, zooms, waveforms, thumbnails, speech to text, preview and export.',
  backend: 'Cloud engineer. Accounts, device sign-in, Claude\'s MCP tools, and passing calls to the right desktop app, including when it is closed or drops out.',
  payments: 'Payments engineer, Stripe only. Checkout, webhooks, credits ledger, refunds. Money must never be lost or counted twice.',
  security: 'Security engineer. Sign-in and OAuth for Claude, per-user isolation, device tokens, input validation, rate limits, Tauri permissions, webhook signature checks.',
  platform: 'Desktop and platform engineer. Tauri shell, file access, installer, updates, server setup, database migrations, logging, test tooling.',
}
const KEYS = Object.keys(CREW)

const BASE = `You are on the DEV TEAM of a small agent-run company. Read ${dir}\\SPEC.md and ${dir}\\DESIGN.md first. The app lives in ${dir}\\app. Keep the code small and plain. Use test modes and fakes only: never spend money, create accounts, deploy, or contact a real person. No real secrets in files; use an example env file. This is Windows with Git Bash and PowerShell; cargo, rustc and Docker are installed.\n\n${STACK}\n\n`

if (!bugs) {
  const PLAN = {
    type: 'object',
    properties: {
      modules: {
        type: 'array',
        items: {
          type: 'object',
          properties: {
            owner: { type: 'string', enum: KEYS },
            files: { type: 'array', items: { type: 'string' }, description: 'paths relative to app, owned only by this specialist' },
            contract: { type: 'string', description: 'exports, types and behavior' },
          },
          required: ['owner', 'files', 'contract'],
        },
      },
    },
    required: ['modules'],
  }
  phase('Architect')
  const plan = await agent(`${BASE}ROLE: Architect. Scaffold the workspace so cargo check passes with stubs, including a README with run steps. Then divide the work between these specialists, at most one module each, with no file owned twice:\n${KEYS.map(k => `- ${k}: ${CREW[k]}`).join('\n')}\nLeave out a specialist the product does not need. Save the split to ${dir}\\OWNERS.json as {"owner": ["file", ...]} and return it.`,
    { label: 'dev:architect', phase: 'Architect', schema: PLAN })
  if (!plan) throw new Error('The architect returned no plan')

  phase('Build')
  const built = await parallel(plan.modules.map(m => () =>
    agent(`${BASE}ROLE: ${CREW[m.owner]}\nEdit ONLY these files: ${m.files.join(', ')}\nContract:\n${m.contract}\n\nBuild it fully, with tests in your own files. Return what you built and what the integrator must know.`,
      { label: `dev:${m.owner}`, phase: 'Build' }).then(r => `## ${m.owner}\n${r ?? 'NO REPORT: this module may be unfinished'}`)))

  phase('Integrate')
  const report = await agent(`${BASE}ROLE: Integrator. Reports:\n${built.map((b, i) => b ?? `## ${plan.modules[i].owner}\nFAILED: this module may be unfinished`).join('\n\n')}\n\nWire the modules together, run cargo fmt, cargo clippy -D warnings and cargo test, build the release binary, start it and call every MCP tool with the rmcp client. Write ${dir}\\BUILD_REPORT.md: what works, what is faked, how to run the release binary with its own port and database file, what the founder must supply. Also write ${dir}\\HOW_IT_WORKS.md: a short plain-language tour of the code for a founder new to Rust, following one request from the AI through the files. Return the build report, including anything that fails.`,
    { label: 'dev:integrator', phase: 'Integrate' })
  return { mode: 'build', report }
}

if (!bugs.length) return { mode: 'fix', report: 'No bugs to fix.' }

phase('Fix')
const ownerOf = b => (KEYS.includes(b.owner) ? b.owner : 'backend')
const queues = KEYS.map(k => ({ owner: k, bugs: bugs.filter(b => ownerOf(b) === k) })).filter(q => q.bugs.length)
log(`${bugs.length} bugs sent back to ${queues.length} engineers: ${queues.map(q => `${q.owner} ${q.bugs.length}`).join(', ')}`)
const fixes = await parallel(queues.map(q => () =>
  agent(`${BASE}ROLE: ${CREW[q.owner]}\nThe test teams sent these bugs back to you. Others are fixing their own files at the same time, so edit only the files listed under "${q.owner}" in ${dir}\\OWNERS.json, plus new test files named after the bug. For each bug: reproduce it, find the cause, fix it, add a test that fails without the fix. If the cause is in someone else's file, leave it and say which file and what change. If it does not reproduce, say so.\n\nBUGS:\n${JSON.stringify(q.bugs, null, 1)}`,
    { label: `dev:${q.owner}`, phase: 'Fix' }).then(r => `## ${q.owner}\n${r ?? 'NO REPORT: assume these bugs are not fixed'}`)))

phase('Integrate')
const report = await agent(`${BASE}ROLE: Integrator. Engineers fixed bugs in parallel:\n${fixes.map((f, i) => f ?? `## ${queues[i].owner}\nFAILED: assume these bugs are not fixed`).join('\n\n')}\n\nMake any change they left for another file, run all tests and start the app. Update ${dir}\\BUILD_REPORT.md. Return one line per bug: fixed, not fixed or not reproducible.`,
  { label: 'dev:integrator', phase: 'Integrate' })
return { mode: 'fix', report }
