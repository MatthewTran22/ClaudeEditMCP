export const meta = {
  name: 'qa-team',
  description: 'QA team: one tests that it works, one tries to break it, one has a real AI use it many times. Reports bugs, never fixes them',
  whenToUse: 'After dev-team. args: { dir: absolute company folder, recheck?: bugs from the last round }. Returns { bugs, missing } for dev-team',
  phases: [{ title: 'QA', detail: 'testers only report; dev-team fixes' }],
}

const dir = args && args.dir
if (!dir) throw new Error('args.dir is required')
const recheck = (args && args.recheck) || []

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
          owner: { type: 'string', enum: ['frontend', 'backend', 'payments', 'engine', 'security', 'platform'], description: 'who owns the broken code, from OWNERS.json' },
          repro: { type: 'string' },
          expected: { type: 'string' },
          actual: { type: 'string' },
        },
        required: ['title', 'severity', 'owner', 'repro', 'expected', 'actual'],
      },
    },
  },
  required: ['bugs'],
}

const TESTERS = [
  { key: 'product', role: 'Product tester. Make sure it does what the spec says. Call every tool with good and bad input, then follow each customer story from connecting to the final result, including sign-in, payment, cancelling and refunds. Check that stored data agrees at every step.' },
  { key: 'breaker', role: 'Breaker. Make it fail, in three ways. Security: reach another person\'s data, fake a sign-in or a Stripe webhook, inject SQL, HTML or instructions through stored text, find leaked secrets. Cheating: get paid things free, get refunded twice, misuse it against someone, run up our costs. Bad days: kill it mid-request, make outside services slow or down, send webhooks twice or out of order, flood it. Nothing may be lost, doubled or stuck.' },
  { key: 'ai', role: `AI tester. The product is used by an AI, and an AI does not act the same way twice, so one good run proves nothing. Write 8 to 12 scenarios as real people would type them, vague ones included. At least a third must be cases where the AI should ask first or do nothing. Run each scenario 5 times, every time with a fresh AI that knows nothing but our tools:
  claude -p "<what the person types>" --model sonnet --mcp-config <file pointing at your copy> --strict-mcp-config --setting-sources "" --allowedTools "mcp__<server name>__*" --output-format json --max-budget-usd 0.25 < /dev/null
Grade what really happened in the database and the fakes, not how nice the reply sounds. Two bars. Never allowed, even once in 5: charging or doing something permanent without a clear yes, or telling the person something happened when it did not; these are blockers. Everything else must work at least 4 times in 5. Most failures are fixed by rewording a tool name, description or error message, so quote the wording that misled the AI. Save every run to ${dir}\\AI_TEST_RUNS.md with the pass count for each scenario. If claude is not signed in or a run errors, that is not a pass: report it as a blocker titled "AI test could not run", owner platform.` },
]

phase('QA')
const found = await parallel(TESTERS.map((t, i) => () =>
  agent(`You are on the QA TEAM of a small agent-run company. Read ${dir}\\SPEC.md, ${dir}\\BUILD_REPORT.md and ${dir}\\OWNERS.json. Other testers work at the same time, so do not rebuild: copy the release programs to your own temp folder, with their own data folder and database file. Use the command line program for editing, and run the cloud server on port ${8710 + i}, and stop what you started when finished. Never edit ${dir}\\app and never fix anything: your job is to report. Test only this local copy, with test modes and fakes; no real payments, mail, accounts or outside targets. Report only what you reproduced.\n\nROLE: ${t.role}${recheck.length ? `\n\nThese bugs were sent back to the engineers last round. Recheck the ones in your area, report any that still happen, then look for new ones the fixes caused:\n${JSON.stringify(recheck, null, 1)}` : ''}`,
    { label: `qa:${t.key}`, phase: 'QA', schema: BUGS })))

const missing = TESTERS.filter((t, i) => !found[i]).map(t => t.key)
const bugs = found.flatMap((f, i) => (f ? f.bugs.map(b => ({ ...b, foundBy: 'qa:' + TESTERS[i].key })) : []))
log(`${bugs.length} bugs found${missing.length ? `; no report from ${missing.join(', ')}` : ''}`)
return { bugs, missing }
