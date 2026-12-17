export const meta = {
  name: 'product-team',
  description: 'Product team: turns the founder\'s video editor idea into one clear spec at company/SPEC.md',
  whenToUse: 'After the founder picks an idea. Never pick one for them. args: { idea: string, dir: absolute company folder }',
  phases: [
    { title: 'Draft', detail: 'five specialists in parallel' },
    { title: 'Merge', detail: 'product lead writes SPEC.md' },
  ],
}

const idea = args && args.idea
const dir = args && args.dir
if (!idea || !dir) throw new Error('args.idea and args.dir are required')

const BASE = `You are on the PRODUCT TEAM of a tiny agent-run company. Today is 2026-12-16 and the founder wants a first version by 2026-12-23. Customers are regular people, not companies or programmers.

THE FOUNDER'S IDEA AND DECISIONS (these are fixed):
${idea}

READ FIRST: ${dir}\\VIDEO_RESEARCH.md (what is possible, what creators hate, rivals, rules, costs) and ${dir}\\VIDEO_VERSIONS.md. That research assumed a web tool with uploads; the founder has since chosen a desktop app, so update its conclusions where that changes things. Plain words. Say clearly what is confirmed and what is a guess.

`
const ROLES = [
  { key: 'pm', prompt: 'ROLE: Product manager. Define version 1: who it is for first, the 4 things they do from install to posted video, what is in, what is out, and what "good enough to launch" means as a checklist. It must stand on its own as a normal video editor (import, trim, split, move, undo, captions, preview, export) with Claude as the fast way to do the work. Be ruthless: list what to cut first if time runs short. Name the riskiest assumption and how to test it this week.' },
  { key: 'agent-ux', prompt: 'ROLE: Agent UX designer. Design how Claude works the editor. The tools Claude calls: name, description written for the model, inputs, outputs, errors. Learn from our test: a fresh Claude edited a clip well from a timed transcript plus a sheet of frames, but it could not see its own result, had no word-level times, had no way to aim a zoom, and the export rule did not cover a person who had already said yes. Also design what the person sees while Claude edits, how Claude learns what the person changed by hand, and how both can work without overwriting each other. Every Claude edit must be one undo step.' },
  { key: 'pricing', prompt: 'ROLE: Pricing analyst. Use web search for current prices. Decide the free part, the price, and what exactly is paid for, now that footage stays on the customer\'s computer and our costs are mostly speech to text and a small server. Reviews of rivals are full of anger about surprise renewals and paying for failed exports: turn that into rules. Payment is Stripe on our website, tied to the account. Work out margins.' },
  { key: 'architect', prompt: 'ROLE: Technical planner. Use web search and official docs. Plan a Tauri 2 desktop app, all Rust, interface in Leptos, plus a small Rust cloud server for accounts, Stripe and the Claude connection. Solve the main problem in detail: Claude\'s connectors call from Anthropic\'s servers and cannot reach a program on someone\'s computer, so describe how our cloud server passes Claude\'s tool calls to the signed-in desktop app and what happens when the app is closed, asleep or open twice. Cover smooth video preview inside Tauri on Windows, speech to text on the computer against a paid service, ffmpeg bundling and its licence, installers, the warning Windows shows for unsigned apps and what signing costs and how long it takes, and what a Mac version needs. Say exactly what leaves the customer\'s computer. State what is realistic by Dec 23 and what is not.' },
  { key: 'editor', prompt: 'ROLE: Video editing expert. You have cut thousands of talking videos. List what makes software feel like a real editor and not a toy: timeline behaviour, snapping, trimming edges, ripple delete, zooming the timeline, waveforms, thumbnails, playhead scrubbing, keyboard shortcuts people already know, undo, track layout, inspector, caption editing, export choices. For each: how it must behave, and whether version 1 can live without it. Say where beginners get lost in CapCut, Premiere and Resolve, and what to do instead. Use web search for real complaints.' },
]
phase('Draft')
const drafts = await parallel(ROLES.map(r => () =>
  agent(BASE + r.prompt, { label: `product:${r.key}`, phase: 'Draft' })))

phase('Merge')
const summary = await agent(`${BASE}ROLE: Product lead. Merge these drafts into one decisive spec at ${dir}\\SPEC.md. Settle every conflict; where you had to choose for the founder, put it in a short list called "Choices to check with the founder". Sections: what it is in 5 lines; who for; a customer's first 10 minutes; every screen and what is on it; editor behaviour; how Claude and the person share the edit; Claude's tools in full; accounts and the cloud; what leaves the computer; pricing; how it is built; not in version 1; what to cut first; launch checklist; risks. Designers and engineers will work only from this file, so it must be complete. Return a summary of at most 15 lines, including the choices to check and an honest view of Dec 23.\n\nDRAFTS:\n${drafts.map((d, i) => `## ${ROLES[i].key}\n${d ?? 'NO REPORT'}`).join('\n\n')}`,
  { label: 'product:lead', phase: 'Merge' })
if (!summary) throw new Error('The product lead returned nothing, so there may be no spec')
return summary
