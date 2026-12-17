export const meta = {
  name: 'design-team',
  description: 'Design team: a UX designer lays out the app, then four UI designers each make a different clickable look, each torn apart by a critic and fixed',
  whenToUse: 'After SPEC.md exists. args: { dir: absolute company folder }. The founder picks the look',
  phases: [
    { title: 'Layout', detail: 'UX designer' },
    { title: 'Looks', detail: 'four designers, four directions' },
    { title: 'Critique', detail: 'a slop critic per look' },
    { title: 'Polish', detail: 'designers fix what the critic found' },
  ],
}

const dir = args && args.dir
if (!dir) throw new Error('args.dir is required')
if (!args.go) return { paused: 'The founder is watching usage. Run again with go: true to start the 13 designers.' }
const design = `${dir}\\design`

const BASE = `You are on the DESIGN TEAM for a desktop video editor (Tauri, Windows first) that a person uses normally and that Claude can also operate. Read ${dir}\\SPEC.md. The founder saw the first prototype and said: "it does not look like a video editor at all", "it should look pleasing to the human eye", "it should give the feel of a normal video editor", "very slopped". He named CapCut as the kind of app he means. Use the conventions all editors share, but design our own look: never copy CapCut's or anyone's branding, icons, colors or exact layout.

WHAT EVERY SCREEN MUST FEEL LIKE: real software someone uses for hours. Media on one side, a big preview, details for the selected thing, and a timeline across the bottom with a ruler, playhead, video clips with thumbnails, a caption track and a sound track with a waveform.

`
const SHOOT = `Take screenshots with Bash and look at them with the Read tool:
"/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" --headless --disable-gpu --hide-scrollbars --allow-file-access-from-files --user-data-dir="$(cygpath -w "$(mktemp -d)")" --window-size=1440,900 --virtual-time-budget=4000 --screenshot="<absolute Windows path>.png" "file:///<path>/index.html"
Add #working or #export to the address for the other states.`

phase('Layout')
const ux = await agent(`${BASE}ROLE: UX designer. Write ${design}\\UX.md: the window layout with sizes at 1440x900 and 1100x700; what is in every panel; the states (empty start, editing, Claude working, Claude finished and the person reviewing, exporting, signed out, app offline); what each click, drag and key does on the timeline; and above all how Claude's edits show up. A person must see at a glance what Claude cut, play it, bring one piece back with one click, and undo the whole thing. Cut pieces should be findable on the timeline without cluttering it. No chat box in the app, because the chat is Claude. Include real words for every label and button: short, plain, no jargon. Also write the sample project all designers will use: one fitness coach's talking video, with clip names, times, about 14 spoken lines, what Claude cut and why, so the looks can be compared fairly. Return the whole document.`,
  { label: 'design:ux', phase: 'Layout' })
if (!ux) throw new Error('The UX designer returned nothing')

const LOOKS = [
  { name: 'Edit bay', brief: 'Serious and calm, like a professional suite. Neutral dark grays with no blue tint, tight spacing, small crisp type. Color appears only where it means something: clips, the playhead, Claude\'s changes. Confidence through precision.' },
  { name: 'Daylight', brief: 'A light editor, which is rare. Bright, warm and clear, made for someone scared of editing software. Larger controls, generous preview, strong clip colors on a pale timeline. Friendly without being childish or beige.' },
  { name: 'Hardware', brief: 'Feels like a beautiful physical machine: an old tape deck or studio mixer. Solid controls with real weight, a satisfying transport bar, printed labels, one bold signal color. Tactile, never retro costume, and still quick to use.' },
  { name: 'Screening room', brief: 'The video is the star. Near-black surroundings, the biggest preview of all, panels that step back until needed, a slim elegant timeline that expands. Feels like a cinema, with great typography and very few visible controls.' },
]
const CHECKS = {
  type: 'object',
  properties: {
    verdict: { type: 'string', description: 'in one sentence, would a stranger believe this is real, shipping software?' },
    problems: { type: 'array', items: { type: 'object', properties: { where: { type: 'string' }, problem: { type: 'string' }, fix: { type: 'string' } }, required: ['where', 'problem', 'fix'] } },
  },
  required: ['verdict', 'problems'],
}
const looks = await pipeline(LOOKS,
  (l, _, i) => agent(`${BASE}ROLE: UI designer. Load the frontend-design skill first if you have it. Design one look, "${l.name}": ${l.brief}\n\nBuild it as a clickable mock in ${design}\\look-${i + 1}\\index.html: plain HTML, CSS and a little JavaScript in that one file, no libraries, no build step, no downloads; web fonts from Google Fonts are fine. Draw your own icons as one consistent SVG set. For pictures in the preview, media bin and clip thumbnails use the photos in ${design}\\photos (refer to them as ../photos/<file>); look at them first. They are stand-ins for footage, so never draw a cartoon person.\n\nIt must work: play moves the playhead along the timeline and the time and captions follow; clips can be selected, and the details panel follows; clicking something Claude cut brings it back; undo works; the timeline zooms. #working shows Claude in the middle of editing, #export shows the export window. It must hold up at 1440x900 and 1100x700 with nothing overlapping or cut off. Follow the UX document, and improve it where your look needs it.\n\nNOT ALLOWED, because it reads as AI-made: purple or blue gradients, glowing edges, glass cards, everything in rounded boxes, emoji, big empty areas, oversized headings, the same gap everywhere, fake statistics, marketing words inside the app, tiny gray text nobody can read.\n\n${SHOOT}\nLook at your own work at both sizes and in all three states, and fix it until you would put it in your portfolio. Return a short note on the idea behind it and anything that does not work.\n\nUX DOCUMENT:\n${ux}`,
    { label: `design:look-${i + 1}`, phase: 'Looks' }),
  (note, l, i) => note && agent(`${BASE}ROLE: Design critic. You are known for spotting lazy, generic, AI-looking design, and you use video editors every day. Review ${design}\\look-${i + 1}\\index.html, called "${l.name}": ${l.brief}\n${SHOOT}\nLook at it at 1440x900 and 1100x700 in all three states, zoom into details, and read the code for dead controls. Compare it with real editors you know. Judge: does it look like a real editor at first glance; is it pleasing; is the eye led to the preview and timeline; spacing, alignment, type, contrast; do the timeline details ring true (ruler, waveform, thumbnails, handles); is it obvious what Claude changed; what looks fake, empty or off. List at most 12 problems, worst first, each with an exact fix. Do not edit anything. Do not compare it with the other looks.`,
    { label: `design:critic-${i + 1}`, phase: 'Critique', schema: CHECKS }).then(c => ({ note, c })),
  (r, l, i) => r && agent(`${BASE}ROLE: UI designer finishing "${l.name}" in ${design}\\look-${i + 1}\\index.html: ${l.brief}\nA critic who uses editors daily reviewed it. Fix every problem unless the fix would hurt the look, then take it one step further on your own. Check both sizes and all three states again, and click through it in your head against the code.\n${SHOOT}\nSave final screenshots at 1440x900 as ${design}\\look-${i + 1}\\editing.png, working.png and export.png. Return 3 plain sentences for the founder: the idea, what it is best at, and what is weak or fake in the mock.\n\nCRITIC:\n${JSON.stringify(r.c ?? { verdict: 'The critic did not report. Review it yourself.', problems: [] }, null, 1)}`,
    { label: `design:polish-${i + 1}`, phase: 'Polish' }).then(text => ({ look: i + 1, name: l.name, text, verdict_before_fixes: r.c && r.c.verdict })))
return { looks: looks.filter(Boolean), failed: LOOKS.filter((l, i) => !looks[i]).map(l => l.name) }
