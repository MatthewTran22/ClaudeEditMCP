export const meta = {
  name: 'highlight',
  description: 'A small crew makes one best-of highlight video from a long stream, with zooms, sound effects and animated text, and writes down everything the editor could not do',
  whenToUse: 'args: { root: absolute session folder, video: absolute path }',
  phases: [
    { title: 'Plan', detail: 'story editor and sound person in parallel' },
    { title: 'Edit', detail: 'one editor puts it all together' },
    { title: 'Review', detail: 'a tough viewer, then one round of fixes' },
  ],
}
const { root, video } = args || {}
const TMP = String((args && args.tmp) || (typeof process !== 'undefined' && process.env && (process.env.TEMP || process.env.TMPDIR)) || '/tmp').split('\\').join('/').replace(/\/$/, '') // scratch folder for builds; override with args.tmp
if (!root || !video) throw new Error('args.root and args.video are required')
const work = `${root}\\highlight`
const TOOL = `node "${(args && args.tool) || TMP + '/edclip/tool.cjs'}"`
const BASE = `A founder is building a video editor that Claude operates. To find its weak points, a small crew makes a real video with the current rough version: a best-of highlights video, 3 to 5 minutes, from a 2 h 31 min stream by Neuro-sama, an AI streamer playing an airline pilot: ${video} (640x360, 30 fps; the stream shows its own captions on screen, has chat at the top right, and music plays throughout). He wants the whole package: tight cuts, zoom-ins for drama and comedy, extra sound effects, animated text. It should feel like a good YouTube highlights editor made it: fast, funny, with every effect serving a joke and none used just because it is there.

THE EDITOR'S TOOLS, its MCP tools called from Bash: ${TOOL} (lists them) or ${TOOL} <tool> '<json>' (pictures are saved and the path printed; open them with Read). The video is already open in it and five clips the founder liked are in it. Do not delete or change those five.
Work in ${work}. Never change the original video, ${root}\\editor, ${root}\\saved or ${root}\\company\\app, or stop any program you did not start. The founder watches token use: read once, take few pictures, keep answers short. Be honest about what is not good.

`
const PLAN = {
  type: 'object',
  properties: {
    title: { type: 'string' },
    beats: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          name: { type: 'string' },
          start: { type: 'number', description: 'seconds in the original' },
          end: { type: 'number' },
          words: { type: 'string', description: 'what is said, first to last word' },
          cuts_inside: { type: 'string', description: 'stretches to remove, in seconds, or "none"' },
          joke: { type: 'string', description: 'why it is funny and the exact word or moment it lands' },
          effects: { type: 'string', description: 'zooms, sounds, text and animation, each tied to a word or a time, and only where it helps the joke' },
        },
        required: ['name', 'start', 'end', 'words', 'cuts_inside', 'joke', 'effects'],
      },
    },
    trouble: { type: 'string', description: 'where the editor tools got in the way' },
  },
  required: ['title', 'beats', 'trouble'],
}
phase('Plan')
const [plan, sounds] = await parallel([
  () => agent(`${BASE}ROLE: Story editor. Read the whole stream with read_words (six calls). Pick 8 to 12 moments and put them in an order that works as a video: the funniest within the first 10 seconds as a cold open, variety, running jokes that pay off (the handbrake, the engine, barrel rolls, the window), a strong last line. Moments must make sense to someone who never saw the stream. Some can be one line long. The five liked clips may be used, tightened. Give exact times, using search_words to confirm. Look at a few moments where the picture matters, such as costume or lighting changes and alerts. Plan effects like a comedian: a slow push-in before a punchline, a snap zoom on one, silence before a line, a short text label, a deadpan freeze. About 2 to 4 effects per moment, none on some.`,
    { label: 'video:story', phase: 'Plan', schema: PLAN }),
  () => agent(`${BASE}ROLE: Sound person. Build a small kit of about 14 comedy and drama sounds in ${work}\\sounds as 48 kHz wav, trimmed tight and at matching loudness: whoosh, snap zoom hit, deep boom, record scratch, ding, sad trombone or similar fail sound, cricket silence, airplane seatbelt chime, alarm, cash register, vinyl stop, drum roll with hit, dramatic sting, heartbeat or riser, and one light comedy music bed and one fake-solemn one if you find good ones. The founder allowed downloading sounds from the internet. Use only sounds that are clearly free to use in a posted video without paying: CC0 or public domain first, or a free licence that allows it. No ripped meme sounds or famous songs, no sign-ups, no installers, only audio files or zips of audio, each download in its own new folder. If you cannot find a good one quickly, make it with ffmpeg. Check each by its shape and length, since you cannot hear: say so. Write ${work}\\sounds\\CREDITS.md with file, source page, licence and whether credit is required. Return the list: file, length, what it sounds like, and how sure you are.`,
    { label: 'video:sound', phase: 'Plan' }),
])
if (!plan || !plan.beats.length) throw new Error('The story editor returned no plan')

phase('Edit')
const EDIT = `ROLE: Editor. You are very good with ffmpeg. The rough editor can only cut and join, so make the rest with your own script, and keep a list of everything you had to do outside it. Make ${work}\\best-of.mp4: 1920x1080, 30 fps, h264 (h264_nvenc works here), sound at about -14 LUFS without clipping.
- Cuts land cleanly between words with tiny sound fades, and the sound never jumps in loudness.
- Zooms move smoothly with easing, aim at the face or the thing being joked about, and keep the stream's own captions readable when the words matter. Work at a larger size while zooming so it does not jitter. The source is small, so stay under about 1.8x.
- Sounds hit on the exact frame of the moment. Turn the stream down a little under important ones.
- Text labels: one good bold font, short, animated with pop or slide, never covering the stream's captions, the face or each other. A short animated title and small transitions between moments are welcome. No emoji.
- Build it in pieces you can redo one at a time. Keep the script as ${work}\\make.py or similar, so a change takes one run.
Check your work with small picture sheets, especially at each effect and join, and measure sound and length.`
const draft = await agent(`${BASE}${EDIT}\n\nTHE PLAN:\n${JSON.stringify(plan, null, 1)}\n\nSOUNDS in ${work}\\sounds:\n${sounds ?? 'The sound person did not report. Look in the folder, and make what is missing with ffmpeg.'}\n\nReturn under 350 words: what you made, how to rebuild it, what was hard, and the list of things the rough editor could not do.`,
  { label: 'video:editor', phase: 'Edit' })
if (!draft) throw new Error('The editor returned nothing')

phase('Review')
const review = await agent(`${BASE}ROLE: Tough viewer. You watch hundreds of highlight videos and click away when bored. Review ${work}\\best-of.mp4. Change nothing. Look at sheets of frames across the whole video and closely around every effect and join. Turn its sound into words with Whisper (${root}\\editor\\tools\\whisper\\whisper-cli.exe, model ${root}\\editor\\tools\\models\\turbo.bin, on a 16 kHz mono wav) to check that lines are whole and jokes have their setup. Measure loudness, silences and whether effect sounds bury words. Check text for overlap, spelling and time on screen. Ask: does it open strong, does each moment make sense to a stranger, where does it drag, which effects feel cheap. Return at most 12 fixes, worst first, each with the time in the video and exactly what to change.\n\nPLAN:\n${JSON.stringify(plan.beats.map(b => ({ name: b.name, joke: b.joke, effects: b.effects })), null, 1)}`,
  { label: 'video:viewer', phase: 'Review' })
const final = await agent(`${BASE}${EDIT}\n\nA first version and its script are in ${work}. Fix what the viewer found, rebuild, and check every changed spot. Then write ${root}\\company\\FIELD_NOTES.md for the engineers building the real editor, under 600 words: each thing that was missing, clumsy, slow or went wrong while making this video, what the editor must be able to do instead, both by hand and through Claude's tools, worst first, with the real case from this video. Plain facts, no padding.\n\nEDITOR'S NOTES:\n${draft}\n\nSTORY EDITOR'S TROUBLE:\n${plan.trouble}\n\nVIEWER:\n${review ?? 'No report. Review it yourself.'}\n\nReturn under 300 words: the final length, each moment with its time in the video, what is still weak, and which sounds need credit if posted.`,
  { label: 'video:final', phase: 'Review' })
return { title: plan.title, beats: plan.beats.map(b => `${b.name}: ${b.start}-${b.end}`), review, final: final ?? `The last round did not finish. The first version is in ${work}. ${draft}` }
