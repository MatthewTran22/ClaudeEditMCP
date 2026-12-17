export const meta = {
  name: 'marketing-team',
  description: 'Marketing team: a strategist makes the plan, three people write it, the strategist checks it. Free channels only',
  whenToUse: 'Once SPEC.md exists (can run beside build-loop). args: { dir: absolute company folder }. Drafts only; the founder posts',
  phases: [
    { title: 'Plan', detail: 'who it is for, what to say, where to say it' },
    { title: 'Write', detail: 'directories, community outreach, blog and web page' },
    { title: 'Check', detail: 'true, allowed and ready to paste' },
  ],
}

const dir = args && args.dir
if (!dir) throw new Error('args.dir is required')
const out = `${dir}\\marketing`
const BASE = `You are on the MARKETING TEAM of a one-person company selling an add-on for AI assistants, launching 2026-12-23. Budget: zero. No ads, no paid creators, no hiring. The founder has never done marketing and will do the posting, so everything must be ready to paste, with the reason in one plain sentence and no marketing jargon. Read ${dir}\\SPEC.md first. Write files into ${out}. Drafts only: do not post, submit, email, sign up or contact anyone. Never invent reviews, numbers or results. The founder always says it is their own product; no fake accounts, no posing as a happy customer.\n\n`

phase('Plan')
const plan = await agent(`${BASE}ROLE: Strategist. Use web search to read how real people talk about this. Decide: the one kind of person to win first, the one sentence to tell them, the biggest reason they would say no and the honest answer, and the 5 to 8 exact places online where they already hang out. Make a day-by-day plan from Dec 23 to Jan 6 that takes the founder under an hour a day. Save plan.md and return it.`,
  { label: 'mkt:strategist', phase: 'Plan' })
if (!plan) throw new Error('The strategist returned nothing')

phase('Write')
const JOBS = [
  { key: 'directory', role: 'Directory specialist. Get us listed where people browse for AI add-ons. Look up the current rules for Claude\'s connector directory, ChatGPT\'s, and the MCP registries, then write each listing ready to paste, plus a checklist of what would get it rejected. Save listings.md.' },
  { key: 'community', role: 'Community outreach. Own Reddit, Discord, Hacker News and similar. Look up each community\'s self-promotion rules and link them. Write a different post for each, written the way that community talks and worth reading even if nobody buys. Find 15 recent threads where someone has this exact problem and draft a helpful reply to each. Write answers to the rude comments we should expect. Posting the same thing everywhere gets accounts and links banned, so plan a steady pace. Save community.md.' },
  { key: 'writer', role: 'Writer. Write 3 blog posts that answer things people really search for or argue about, each useful alone. Write the words for our one web page: what it does, what to type to your AI, how to connect it step by step, the price and common questions. The front-end engineer builds the page, so deliver words, not code. Save blog/*.md and web-page.md.' },
]
const made = await parallel(JOBS.map(j => () =>
  agent(`${BASE}ROLE: ${j.role}\n\nTHE PLAN (follow it):\n${plan}`, { label: `mkt:${j.key}`, phase: 'Write' })
    .then(r => `## ${j.key}\n${r ?? 'NO REPORT'}`)))

phase('Check')
return await agent(`${BASE}ROLE: Strategist, final check. Read every file in ${out}. Compare each claim, price and instruction with SPEC.md and, if it exists, BUILD_REPORT.md; fix or cut anything not true yet. Cut anything that breaks a community's rules. Write START_HERE.md: what to do each day, with links to the exact text to paste. Return a short summary, including anything missing.\n\nNOTES:\n${made.map((m, i) => m ?? `## ${JOBS[i].key}\nFAILED: no work delivered`).join('\n\n')}`,
  { label: 'mkt:strategist', phase: 'Check' })
