export const meta = {
  name: 'build-loop',
  description: 'Dev team builds, QA team tests it, bugs go back to the dev team, repeat until clean',
  whenToUse: 'After SPEC.md exists. args: { dir: absolute company folder, teams: absolute folder holding these workflow files, rounds?: max test rounds, default 3 }',
  phases: [{ title: 'Loop', detail: 'build, test, send bugs back, test again' }],
}

const dir = args && args.dir
if (!dir) throw new Error('args.dir is required')
const teams = args.teams
if (!teams) throw new Error('args.teams is required')
const team = name => ({ scriptPath: `${teams}\\${name}.js` }) // by file, since new names are not always registered yet
const rounds = (args && args.rounds) || 3

phase('Loop')
const build = await workflow(team('dev-team'), { dir })
let open = [], missing = [], report = build.report
for (let round = 1; round <= rounds; round++) {
  const qa = await workflow(team('qa-team'), { dir, recheck: open })
  missing = qa.missing
  open = qa.bugs
  const serious = open.filter(b => b.severity !== 'minor')
  log(`Round ${round}: ${open.length} bugs, ${serious.length} serious`)
  if (!serious.length && !missing.length) return { clean: true, round, open, missing, report }
  if (round < rounds && open.length) report = (await workflow(team('dev-team'), { dir, bugs: open })).report
}
log('Stopped at the round limit. The bugs listed as open are not fixed.')
return { clean: false, round: rounds, open, missing, report }
