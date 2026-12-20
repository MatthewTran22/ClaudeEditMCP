export const meta = {
  name: 'build-mcp-app',
  description: 'Builds the app in two steps on the chief architect\'s foundation: first everything Claude needs through MCP, then the full editor screen. Tests and fixes after each',
  whenToUse: 'args: { root, video, step: "mcp" or "editor" }',
  phases: [{ title: 'Build' }, { title: 'Review' }, { title: 'Integrate' }, { title: 'Test' }, { title: 'Fix' }],
}
// The chief architect's hand-out, from company/MODULES.json
const modules = [
 {
  "owner": "core",
  "files": [
   "crates/core",
   "crates/desk"
  ],
  "contract": "READ company/ARCHITECTURE.md sections 1 to 8 first. Working already, with tests: types, `apply(draft, library, by, command)`, `lay_out`, `captions`, `layers_at`, `compare`/`play`/`reversed`, and `Desk` (edit, edit_with, draft, commit, undo, redo, go_to, review, keep_all, undo_all_by_claude, undo_change, heard, learn, saving thread, folder lock). Keep these signatures: everyone builds on them. You may add fields and variants, never rename or remove.\n\nBUILD, in this order:\n1. `Command::ShortenPauses` (now refuses with `not_built`), following PRODUCT_DECISIONS 'cuts that feel natural': only between finished sentences, leave 0.3 to 0.5 s, keep a pause if cutting it leaves a piece under about 2 s, gentle by default. Cut at the quietest 10 ms (`Speech::loudness`, `quiet`).\n2. `words.rs`: helpers Claude and the Words panel need: find a phrase near a time, the safe cut place between two words, cut by first and last words, an outline of a long file (one short line per 2 minutes), and the words a timeline will say with / at cuts.\n3. `check`: the missing `WarningKind`s (MidSentence, JumpCut, Soft, Overlap). Keep it small.\n4. `review::rows`: rows for added, moved, sped up or reframed clips, warnings, `also`; a person's later change clears Claude's mark; `redo_change` for a new timeline must bring back its contents.\n5. Saving: a crash at any byte of a save opens at the last whole step (test it by cutting the log and project.json.new at every byte); `Snapshot::reopened` text after a bad ending; one call that puts everything back to a given step, for 'before this Claude connected'; bin entries older than 30 days may go.\n6. Look at `layers_at` numbers by test: zoom keeps the frame full, shake shows no edge, fades reach 0 and 1.\n\nDONE when cargo test passes for both crates including EDITING.md section 13 tests 1 to 5, no `not_built` is left, and one cut on a timeline with 1,000 clips is under 2 ms in release."
 },
 {
  "owner": "media",
  "files": [
   "crates/media"
  ],
  "contract": "READ company/ARCHITECTURE.md, then ENGINE.md sections 2 to 9. Working already: `probe`, `still`, `Tools`, and the public signatures of `MediaRoom`, which the server, the page and Claude already call. Fill in the bodies; keep the signatures.\n\nOthers rely on: `start, new_files, statuses, jobs, looking_at, original_plays, original, piece(media, n), thumbs(media, sheet), wave(media, level), still, sheet(&[Shot], width), write_down_words, wait_for_words, export(&ExportOrder) -> JobId, wait_for_job, cancel, pause, stop`, `impl SoundFiles for MediaRoom`, `library_sounds(&Tools)`. Formats of sheets, waves and pieces are in crates/messages/src/address.rs and state.rs. Tell the page through `desk.tell(Event::Media / Event::Jobs)`, at most 4 times a second. Put words in with `desk.heard(media, HeardPart, loudness)`, facts with `desk.learn`. Never hold a lock while a program runs. Questions from the page never wait.\n\nBUILD, in this order (Claude's side first):\n1. One queue: 3 ffmpeg workers, 1 Whisper, order from ENGINE.md section 4. Playing sound in 60 s parts, 48 kHz stereo.\n2. Words with corrected times (ENGINE.md section 6: -dtw, no --vad, offset measured per recording, edges moved out of quiet, 'unsure' under level music). Each word starts at least 10 ms after the one before. Unfinished work resumes after a restart.\n3. Export: ffmpeg decodes, wgpu draws `layers_at`, ffmpeg encodes (h264_nvenc, then h264_mf), sound from `editor_playback::sound::mix`, words from `editor_playback::text::draw`, then -14 LUFS without clipping. Graphics card, then built-in graphics, then plain Rust. `ExportSize::Preview` small and quick. Temporary name, length check, rename, never overwrite, stop when the disk runs low.\n4. `sheet` for Claude, with times written on the pictures; `Shot::Edit` shows everything on top, as exported.\n5. Sounds that come with the app: copy highlight/sounds into crates/media/sounds with list.json (name, good_for, credit, hit, length, fingerprint) and CREDITS.md.\n6. Small pictures, waves in 7 levels, preview pieces with nvenc, the cache and its 20 GB limit, missing files.\n7. `Facts::words_on_picture`: notice captions already on the video.\nOriginal files are only ever read.\n\nDONE when, on the 2 h 31 min stream: a fresh import can be played and cut within 5 s; word times are checked against the sound at 20 places after pauses; a 20 to 30 s export with cuts, a zoom, an image, text, music and a speed change has the right frame count and length and looks right on stills; every started program is gone after `stop()`."
 },
 {
  "owner": "playback",
  "files": [
   "crates/playback",
   "ui/player"
  ],
  "contract": "READ company/ARCHITECTURE.md, then ENGINE.md sections 1, 2, 8 and 9. You own what is seen and heard in the preview, and the two pieces of it that export reuses.\n\nOthers rely on: `sound::mix(project, library, timeline, layout, &dyn SoundFiles, from, samples) -> Vec<f32>` (48 kHz stereo, now silent), `text::draw(&TextPicture) -> Result<Picture, Refused>` (now not_built), `text::to_png`; in the page `Stage` (fills its box) and `play_or_pause()`. Keep them. The server already serves /sound, /text and /media/...\n\nBUILD, in this order (export and Claude need 1 and 2 first):\n1. `mix`: main clips with volume, mute, fades, speed (keeping the pitch), `sound_early`; overlay video sound; music and sound effects with fades; talking turned down under a sound and sound turned down under talking; lane and timeline volume; `even_loudness`; a 30 ms fade at every join that is not seamless (`layout::runs_on`). The same stretch must give the same samples however it is divided into calls. A media file that is not ready is silent.\n2. `draw` with the fonts of Windows (cosmic-text or similar from crates.io): bold, outline, background, highlight of one word, wrapping at `widest`, centred lines. Sizes are parts of the frame height, so preview and export match.\n3. `Stage`: show `layers_at(playhead)` (or `Editor::peek` while an edge is dragged, or `Editor::source`) with two main players that take turns, plus one for each overlay. Easing, zoom, shake and fades with CSS from the layer list; add no movement of your own. Blur, grey, colour and BlurBox layers too.\n4. Playing: finished sound from `address::sound` with 1.5 s in hand is the clock; write `Editor::playhead`; obey `playing, play_speed, play_until, jumps, listening_volume`; after an edit use the new `version`.\n5. Choose the file: `PlayFrom::Unknown` means try the original with five test jumps and send `Request::OriginalPlays`; then original or pieces. While scrubbing, jump to the newest place and never queue old ones. Missing files show 'Missing: name'.\n\nDONE when, in a headless browser on the long stream (port 4333): a jump anywhere shows the right picture within 150 ms (median and worst measured); 40 cuts play with no gap above 60 ms between frames; picture and sound stay within 80 ms; a title, an image, a zoom and music play together; and unit tests prove `mix` gives the same samples in one call or in ten."
 },
 {
  "owner": "claude",
  "files": [
   "crates/claude"
  ],
  "contract": "READ company/ARCHITECTURE.md, PRODUCT_DECISIONS.md from 'Two tools' to the end, EDITING.md sections 9 and 10, TOOLS_TEST.md, and bridge/PROTOCOL.md. This crate is private: nothing may depend on it, and the editor must build with this folder deleted.\n\nWorking already: `start(&Arc<Engine>)`, the `Assistant` status and orders, types `Receipt`, `Outcome`, `door::Answer`, the programs `editor-claude` (app) and `editor-dev-claude` (server). rmcp 3.15 and rquickjs 0.15 compile here.\n\nBUILD:\n1. `door::run_script`: the only door. The steps are written above the function. Draft without the lock, `apply` with `By::CLAUDE` (set `time` and `person_asked`), `desk.commit`, run again on `moved_on` up to three times, one script is one step, a failure changes nothing, a receipt every time in a file. Answer within 200 s; slow work goes on and the answer names the job so a later script can wait for it.\n2. The script functions from EDITING.md section 9, adapted to the real commands, plus what highlight/make.py needed: many moments in any order, move, trim and remove by id, zoom to a point or box at a word, freeze, speed, fades, black, grey, flash, shake, text with a way in and out, sounds of the app (search `Library::sounds`, `AddLibrarySound`, put the hit on a word), music, pictures and video on top, `Cover` for words already on the picture, captions, `sound_early`, reframe, one small `check`. Sandbox: 64 MB, 5 s, no clock, no random numbers, no files. No function takes or returns a path.\n3. `search` (read only, under 400 tokens an answer) and `execute` (the common commands in its description, about 550 tokens, with the rules about natural cuts and what it cannot know: how a line was delivered). Say plainly when there are no files yet, whether the window is open (`engine.window().is_open()`), and what the person changed since last time.\n4. Ways in, each separate from the door: the local MCP address (4340, changeable for tests; check Host and Origin), `editor-do` for the command line, and the connection to our bridge by taking over the code of bridge/helper as it is, not by writing a second one. The connection must be off unless it is set up.\n5. Connections: the first use from a new one waits for 'Allow' in the app (`Connection`, `AssistantOrder::Allow/Remove`); remembered in a file; nothing runs before that. Stop ends a running script. Limits: videos per hour, low disk.\n6. Deleting only moves to the bin.\nUntil media and playback are ready, test with words you make up in a test project.\n\nDONE when: tests cover a failing script, an endless loop, too much memory, a person editing during a script, and a refused path or delete; the 5 clip job on the long stream stays under 40,000 tokens on top of start-up, counted from the answers' lengths; and a fresh client can list the two tools and run the example script over MCP."
 },
 {
  "owner": "timeline",
  "files": [
   "ui/timeline"
  ],
  "contract": "READ company/ARCHITECTURE.md (sections 1, 3 'A drag', 4, 6, 7), DESIGN.md sections 2, 5 and 9, UX.md section 7, and open design/mock/index.html#editing. Match the mock closely; do not redesign. Do not lift its JavaScript.\n\nWorking already: an empty shell `TimelinePart` at the right sizes, `actions::split`, timeline.css lifted from the mock. From `editor()` you get `timeline, layout, captions, marks, view, selection, playhead, snap, library, media, files_over, notice`. Others rely on `TimelinePart` and on the functions in `actions`, which the panels' menus call: keep every action (delete, copy, cut, paste, duplicate, remove left and right, freeze, speed, mute, add text at the playhead, zoom in, out and fit, new edit from selection) as one plain function there.\n\nBUILD:\n1. The lanes on one canvas, drawing only what is in view; a plain Rust function that says what lies under a point (clip, edge, fade corner, volume line, cut mark, empty), with unit tests. Crisp at 125% and 150%.\n2. Every kind of clip as in DESIGN.md section 5: names, small pictures (`address::thumbs`), waves (`address::wave`), captions or their band, volume lines, gaps, missing files, cut marks, joined counts, Claude's yellow marks, rows.\n3. Ruler, playhead, overview strip, edit tabs, tools row with notes, lane names with mute and hide.\n4. Mouse: choose, box, move, reorder, lift to Overlay, copy with Alt, trim, fine trim, fades, volume, stretch on the ruler, scroll and zoom. Use `begin_drag`, `preview_drag(commands)`, `finish_drag(title, commands)`; set `peek` while trimming. One drag is one step. Esc cancels. Snapping within 8 px.\n5. Keys from UX.md 7.4, off while typing. Right-click menus. Paste with `Request::Paste`, copy with `apply::copy` and `Request::Copy`.\n6. Files over the timeline: show where they land and write `Editor::landing`.\nNever use the browser's own drag and drop: it does not work in the app window. Use pointer events, also for things dragged from the panels.\n\nDONE when, in a headless browser on port 4335 with a project of 1,000 clips, 1,000 cut pieces and 500 items: zooming, scrolling and dragging an edge stay under 16 ms a frame (measured in the page, Rust included); each mouse action and key is checked through the saved project; and screenshots at 1440x900 and 1100x700 match the mock."
 },
 {
  "owner": "panels",
  "files": [
   "ui/kit",
   "ui/panels",
   "ui/shell"
  ],
  "contract": "READ company/ARCHITECTURE.md, all of DESIGN.md, UX.md sections 1 to 6, 8 and 9, and the pictures in design/mock. The look is approved: match it closely, do not redesign it.\n\nWorking already: base.css and panels.css lifted from the mock, all 28 icons (`Picture icon=Icon::Undo`), `IconButton`, `times`, and simple shells of `TopBar, LeftPanel, RightPanel, Preview`. The timeline and the player use your kit: keep `Icon`, `Picture`, `IconButton`, `ClaudeMark`, `times`, and add to them. Use `editor_ui_timeline::actions` for anything that a key also does, and `editor_ui_player::{Stage, play_or_pause}` for the picture.\n\nBUILD:\n1. Kit: value field (drag, type, double-click to reset), slider, drop-down, choice, tick box, menu, window, with keyboard focus.\n2. Media: list with status from `Editor::media`, search, filter, how often used, right-click menu, dragging to the timeline with pointer events, `data` for `landing` as `ImportTo::List`. The sounds that come with the app (`Request::Sounds`) appear under the Sound filter.\n3. Words: This edit and Whole file, only lines in view are drawn (16,539 words), click to jump, choose and Delete to cut, Bring back, Add to edit, spelling fixes (`FixWords`, `FixEverywhere`), search.\n4. Text, Captions and Effects tabs: only the few effects that exist (slow push in, snap zoom, zoom and hold, freeze, flash, shake), plus black, black and white, and a blurred box in the same place and style.\n5. Details for each selection as in UX.md section 6. A slider moves with `preview_drag` and ends with `finish_drag`: one step.\n6. Preview frame: shape, handles, snapping lines, aim point, typing in place, source view, play controls, full window, missing file, empty state.\n7. Changes: rows from `Editor::review`, the two pictures at a cut (`address::still`), Play, Bring back, Cut again, Undo all (handle `has_your_changes`), Keep all, Show before (`Request::BeforeClaude` into `Editor::before`). Hidden when `assistant` is None.\n8. Top bar: project menu, History, Claude slot in all its states, 'A new Claude wants to use your editor. Allow?', connections, the export window and progress.\n9. The bin: see and restore deleted edits, empty it after a question.\n10. Panel sizes that can be dragged, and the small layout.\n\nDONE when each state of the mock (editing, working, review, export, empty) is compared with your screenshot at 1440x900 and 1100x700 in a headless browser on port 4336, every control is shown to change the saved project by one step, and typing a letter never triggers a key."
 },
 {
  "owner": "desktop",
  "files": [
   "crates/messages",
   "crates/engine",
   "crates/desktop",
   "ui/state",
   "Cargo.toml",
   "Cargo.lock",
   ".cargo",
   ".gitignore",
   "build-page.sh",
   "build-page.ps1"
  ],
  "contract": "READ company/ARCHITECTURE.md completely: you keep the roads between the parts open. Working already: `Engine::answer` for every `Request`, the server (cookie, Host and Origin checks, parts of files, web socket), importing as one step, `editor-dev`, the page state `Editor` that follows the engine live, and a window that opens and closes cleanly. Everyone builds on `Request`, `Reply`, `Event`, `address` and `Editor`: add to them, never rename or remove. Look in app/requests often and answer quickly; others wait for you.\n\nBUILD, in this order:\n1. Test tooling, first, because four others need it: a small Rust program in crates/engine that drives a headless Edge with its own profile through port 4339 (open, click, drag, key, read text, run a line of script, screenshot), plus a maker of a big test project (1,000 clips, 1,000 cut pieces, 500 items, 16,539 words). The browse tool does not start on this computer. It must close the browser it opened by its process id.\n2. The tray: the app goes on working for Claude with its window closed, shows that it runs, and opens the window when asked (`Window::is_open`, `show`). Opening the program twice shows the window of the first. Closing during an export asks first.\n3. A real `Window` instead of `NoWindow`: file and folder windows, show in folder, open a finished video, clipboard (files copied in Explorer, pictures, our own mark).\n4. Files dragged over the window: Tauri's events become `Event::FilesOver, FilesLeft, FilesDropped` in page pixels, also at 125% and 150%. In a browser, `ui/state/src/files.rs` does the same from the page's events with `upload`, and a pasted picture too. Both go through `Editor::files_over` and `landing`.\n5. A log file in the home folder for the engine and the page (`Request::Log`), limited in size, without the words people say. Window size and panel sizes remembered.\n6. `FindFile` also finds other missing files in the same folder. `Request::OpenProject` and recent projects survive moved folders.\n7. A release folder: editor.exe, WebView2Loader.dll, web/, sounds and tools found beside the program. No installer.\nThe page must never need Tauri.\n\nDONE when: tests start the real server and check a stranger without the cookie, another web page, a path with .., and a missed event (the page loads everything again); a picture pasted and a file dropped end up in the project in app and browser; the release program opens the 2.5 hour project in under 2 s, measured once; and nothing you started is left running."
 }
]
const { root, video, step } = args || {}
const TMP = String((args && args.tmp) || (typeof process !== 'undefined' && process.env && (process.env.TEMP || process.env.TMPDIR)) || '/tmp').split('\\').join('/').replace(/\/$/, '') // scratch folder for builds; override with args.tmp
if (!root || !video ) throw new Error('args.root and args.video are required')
if (step !== 'mcp' && step !== 'editor') throw new Error('args.step must be "mcp" or "editor"')
const dir = `${root}\\company`
const app = `${dir}\\app`
const must = (value, who) => { if (value == null) throw new Error(`${who} returned nothing. Resume the run to try again.`); return value }

const BASE = `You are part of a small agent-run company building a desktop video editor in Rust that a person uses by hand and that Claude can also operate through MCP.

READ FIRST: ${dir}\\PRODUCT_DECISIONS.md. It beats everything else. Then the parts of ${dir}\\SPEC.md that concern you (it is long: read its headings, then only your sections). The working demo is in ${root}\\editor\\src. If ${dir}\\FIELD_NOTES.md exists, read it too: lessons from real edits, which count as requirements.

HOUSE RULES
- Never change, stop or use ${root}\\editor, ${root}\\saved, ${root}\\office, or ports 4317 and 4318. The founder is using them right now. The app lives in ${app}. Use ports 4330 to 4349.
- The long test video is ${video} (2 h 31 min, 640x360). Read it, never change it. Whisper and its models are in ${root}\\editor\\tools: use them from there.
- Local only. No accounts, no uploads, no publishing, no contacting anyone, no spending. Rust libraries from crates.io are fine; download nothing else.
- Stop every program you start, by its own process id. Never kill by name: the founder has ffmpeg, browsers and editors of their own running.
- The founder watches token use. Read only what you need, do not paste long files into your answer, take few screenshots, and stop when the work is done.
- Say plainly what does not work. Never report something as working unless you ran it.

`
const STACK = `TECH, fixed by the founder: everything in Rust. No TypeScript, no Node, no npm. Tauri 2 desktop app, Windows first, interface in Leptos built with Trunk. JavaScript only where the browser leaves no other way. ffmpeg and Whisper run as separate programs.
- Build with the default toolchain, which is gnu. The msvc one cannot link here, because the Visual Studio build tools are not installed, so do not use it. cargo tauri, trunk and the wasm32 target are installed. A small working Tauri window is in ${TMP}/edspike/hello: the release build needs --features tauri/custom-protocol, and WebView2Loader.dll must sit beside the program. Set CARGO_TARGET_DIR to ${TMP}/edbuild, because paths here are too long for Windows otherwise. Others build at the same time, so waiting for a lock is normal; use cargo check -p and cargo test -p on your own crate.
- Look up the current API of each crate in ~/.cargo/registry or docs.rs. Do not write it from memory.
- The founder is learning Rust and will read this code. Simplest form that works: few generics, no macros of our own, no unsafe, no unwrap outside tests, clear names, short comments that say why.

`
const SHOOT = `For screenshots use Bash, then look with the Read tool:
"/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" --headless --disable-gpu --hide-scrollbars --allow-file-access-from-files --user-data-dir="$(cygpath -w "$(mktemp -d)")" --window-size=1440,900 --virtual-time-budget=5000 --screenshot="<absolute Windows path>.png" "<address>"`

const CREW = {
  core: 'Core engineer. The project, every edit command, undo, saving, captions following cuts. The most tested part of the app.',
  media: 'Media engineer. Importing video, images and sound, thumbnails, sound waves, preview copies, speech to text with corrected word times, the cache, and export.',
  playback: 'Playback engineer. Instant seeking, smooth playing across cuts, overlays, text and several sounds in the preview.',
  claude: 'Claude engineer. The MCP server inside the app, all of Claude\'s tools, live on the open project, cheap in tokens.',
  timeline: 'Timeline engineer, in Leptos. The timeline: lanes, clips, trimming, dragging, snapping, zooming, the playhead, selection, keyboard, 1,000 clips at 60 frames a second.',
  panels: 'Interface engineer, in Leptos. Everything else on screen: media list, preview frame and handles, details panel, script, review of Claude\'s changes, export, and the design system from DESIGN.md.',
  desktop: 'Desktop engineer. The Tauri window, menus, file picking, dragging in and pasting files and images, talking between window and engine, a development server that runs the same interface and engine in a normal browser, logging, test tooling.',
}
const KEYS = Object.keys(CREW)
// The chief architect plans and checks on the strongest model. The people doing the work run on cheaper ones.
const WORKER = 'sonnet'
const LEAD = 'opus'
const FIRST = ['core', 'media', 'claude', 'desktop']
// Export needs the sound mixer and drawn text, which are playback's. Its on-screen player waits for the second step.
const SPLIT = { mcp: m => ({ ...m, files: m.files.filter(f => f.startsWith('crates/')), contract: `ONLY the sound mixer, the drawn text and effects, and the picture layers that export and quick previews need. Finish those first, since the media engineer is waiting for them. The on-screen player comes later.\n\n${m.contract}` }), editor: m => ({ ...m, files: m.files.filter(f => !f.startsWith('crates/')) }) }
const building = modules.flatMap(m => m.owner === 'playback' ? [SPLIT[step](m)] : FIRST.includes(m.owner) === (step === 'mcp') ? [m] : [])
const GOAL = step === 'mcp'
  ? `THIS STEP: everything Claude needs through MCP, and nothing more. The timeline and interface engineers and the on-screen player are on hold, so leave their shells alone. The window for now is simple, made by the desktop engineer from the existing interface kit in the approved style: add files by dragging, picking or pasting; see the media; see what Claude is doing, with Stop; a list of finished videos to watch in the window's own video player; what Claude changed, with Bring back; undo. It must also work with the window closed, from the tray.\nPASS TEST: one fresh Claude, using only search and execute, gets "I have this stream in my project, make me a highlight video" and delivers one of 2 to 4 minutes, with moments from across the stream, natural cuts, some zooms, a few sounds and labels, and clean sound.\n\n`
  : `THIS STEP: the full editor screen on top of the working engine: timeline, smooth playback and the whole interface, matching the approved design. Nothing Claude can do may break.\n\n`

phase('Build')
const built = await parallel(building.map(m => () =>
  agent(`${BASE}${STACK}${GOAL}Read ${dir}\\ARCHITECTURE.md${m.owner === 'core' || m.owner === 'claude' || m.owner === 'media' ? '' : `, ${dir}\\DESIGN.md and the mock in ${dir}\\design\\mock`}.\n\nROLE: ${CREW[m.owner]}\nChange ONLY these paths: ${m.files.join(', ')}${step === 'mcp' && m.owner === 'desktop' ? ', and one new page for the simple window inside the interface folder, which only you use' : ''}. Others are building theirs right now. If you need a shared type changed, work around it and report it.\n\nYOUR MODULE, as the architect wrote it (THIS STEP above wins where they differ):\n${m.contract}${m.owner === 'claude' ? `\n\nAlso yours: the connection to our server. It is already written and tested in ${root}\\bridge\\helper, with its messages in ${root}\\bridge\\PROTOCOL.md. Move that code into the app, off by default, and do not write it again. Do not change the bridge folder.` : ''}\n\nBuild it completely, not a sketch, with tests for what matters, and try it on the long video where that applies. Return under 400 words: what works and how you know, what does not, speeds you measured, and what the integrator must do.`,
    { label: `dev:${m.owner}`, phase: 'Build', model: WORKER })))
building.forEach((m, i) => must(built[i], `The ${m.owner} engineer`))

phase('Review')
const VERDICT = { type: 'object', properties: { modules: { type: 'array', items: { type: 'object', properties: { owner: { type: 'string', enum: KEYS }, good: { type: 'boolean' }, send_back: { type: 'string', description: 'exactly what to change and why, or empty' } }, required: ['owner', 'good', 'send_back'] } } }, required: ['modules'] }
const review = must(await agent(`${BASE}${STACK}${GOAL}ROLE: Chief architect, checking work you handed out. You delegate and judge; you do not write code here. Read ${dir}\\ARCHITECTURE.md, then for each module read the parts others depend on and the riskiest code, not everything, and run its tests. Judge: does it do what was asked, does it fit the others, is anything faked or claimed without proof, does it break a rule in PRODUCT_DECISIONS.md, will it hold for a 2.5 hour video. Send a module back only for things that matter, with exact instructions.\n\nREPORTS:\n${building.map((m, i) => `## ${m.owner} (${m.files.join(', ')})\n${built[i]}`).join('\n\n')}`,
  { label: 'dev:architect', phase: 'Review', schema: VERDICT }), 'The chief architect')
const back = review.modules.filter(r => !r.good && r.send_back && building.some(m => m.owner === r.owner))
log(`Chief architect: ${building.length - back.length} modules accepted, ${back.length} sent back`)
const redone = await parallel(back.map(r => () =>
  agent(`${BASE}${STACK}${GOAL}Read ${dir}\\ARCHITECTURE.md.\n\nROLE: ${CREW[r.owner]}\nThe chief architect checked your module and sent it back. Change ONLY these paths: ${building.find(m => m.owner === r.owner).files.join(', ')}. Do what is asked, with tests, and return under 200 words on what changed and what is still open.\n\nFROM THE CHIEF ARCHITECT:\n${r.send_back}`,
    { label: `dev:${r.owner}`, phase: 'Review', model: WORKER }).then(t => `${r.owner}, after being sent back: ${t ?? 'NO REPORT: assume it is not fixed'}`)))

phase('Integrate')
let report = must(await agent(`${BASE}${STACK}${GOAL}Read ${dir}\\ARCHITECTURE.md.\n\nROLE: Integrator. Put the modules together into one working app. Make cargo fmt, cargo clippy -D warnings and all tests pass. Run it through the development server and do a whole job yourself with the long video, through execute${step === 'editor' ? ' and by hand' : ''}: many moments in one video, zooms, text, an image, sounds, undo, check, export. Look at frames of the exported file and read its sound back with Whisper. Build the real Tauri program in release mode, confirm it opens, then close it.\n${SHOOT}\nWrite ${dir}\\BUILD_REPORT.md: how to start the app and the development server, what works, what does not, speeds. And ${dir}\\HOW_IT_WORKS.md: a short tour of the code for a founder new to Rust. Commit only ${app} and these two files to git when tests pass. Return the build report.\n\nENGINEERS:\n${building.map((m, i) => `## ${m.owner}\n${built[i]}`).join('\n\n')}\n\n${redone.map((r, i) => r ?? `${back[i].owner}: the redo failed, assume it is not fixed`).join('\n\n')}`,
  { label: 'dev:integrator', phase: 'Integrate', model: LEAD }), 'The integrator')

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
          owner: { type: 'string', enum: KEYS, description: 'who owns the broken code, from OWNERS.json' },
          repro: { type: 'string' },
          expected: { type: 'string' },
          actual: { type: 'string' },
        },
        required: ['title', 'severity', 'owner', 'repro', 'expected', 'actual'],
      },
    },
    works: { type: 'string', description: 'what you tried that works, in under 120 words' },
  },
  required: ['bugs', 'works'],
}
const TESTERS = [
  { key: 'ai', role: 'AI tester. You are a person\'s Claude and know nothing but our MCP tools: read their names and descriptions, then use only them, with no other commands for the job itself. Do the pass test first and save the video as company\\tests\\highlight-round-N.mp4. Then short ones: "put this image on screen when she says plane", "make it shorter", "undo that". Afterwards, outside the role, check the files with frames and Whisper: every line whole, no choppy cuts, effects on the right moment, sound level. Report wording that misleads, missing abilities, wasted calls and tokens per job.' },
  { key: 'breaker', role: 'Breaker. Try to lose work or destroy something. Through execute: delete or change original files, reach other files, run forever, fill the disk, break the undo, leave half a change behind. Around it: kill the app in the middle of an edit and an export, broken, silent, huge and odd files, a file that was moved, the person and Claude changing things at once.' },
  step === 'mcp'
    ? { key: 'product', role: 'Product tester. Be a person with the simple window: add videos, images and sounds by dragging and pasting, watch what Claude does, stop it, play the result, bring back a cut, undo, close and reopen, use it with the window closed. Check it on the 2.5 hour video. Say what would confuse a normal person and what looks cheap.' }
    : { key: 'product', role: 'Product tester. Edit by hand like a person: trim, split, move, copy, paste an image, overlay, text, sounds, captions, undo, reopen, export, also on the 2.5 hour video, and measure the speed goals. Compare every state with the design pictures and report what looks broken, cheap or unlike a real video editor.' },
]
const rounds = 2
let open = [], missing = [], works = []
for (let round = 1; round <= rounds; round++) {
  phase('Test')
  const found = await parallel(TESTERS.map((t, i) => () =>
    agent(`${BASE}${GOAL}Read ${dir}\\BUILD_REPORT.md and ${dir}\\OWNERS.json.\n\nROLE: ${t.role.replace('round-N', `${step}-round-${round}`)}\n\nTest the built programs with your own data folder, with the development server on port ${4332 + i}. Other testers are working too. Never change ${app} and never fix anything: you report. ${SHOOT}\nReport only what you reproduced, at most 12 bugs, worst first.${open.length ? `\n\nThese were sent back last round. Recheck yours and report any that still happen, then look for new ones:\n${JSON.stringify(open.filter(b => b.foundBy === t.key), null, 1)}` : ''}`,
      { label: `qa:${t.key}`, phase: 'Test', schema: BUGS, model: WORKER })))
  missing = TESTERS.filter((t, i) => !found[i]).map(t => t.key)
  works = found.flatMap((f, i) => (f ? [`${TESTERS[i].key}: ${f.works}`] : []))
  open = found.flatMap((f, i) => (f ? f.bugs.map(b => ({ ...b, foundBy: TESTERS[i].key })) : []))
  log(`Round ${round}: ${open.length} bugs, ${open.filter(b => b.severity !== 'minor').length} serious${missing.length ? `, no report from ${missing.join(', ')}` : ''}`)
  if (!open.length) break
  phase('Fix')
  const queues = KEYS.map(k => ({ owner: k, bugs: open.filter(b => b.owner === k) })).filter(q => q.bugs.length)
  const fixes = await parallel(queues.map(q => () =>
    agent(`${BASE}${STACK}${GOAL}Read ${dir}\\ARCHITECTURE.md.\n\nROLE: ${CREW[q.owner]}\nThe testers sent these back to you. Others are fixing theirs at the same time, so change only the paths listed under "${q.owner}" in ${dir}\\OWNERS.json${q.owner === 'desktop' ? ' and the simple window' : ''}. For each: reproduce it, find the cause, fix it, add a test that fails without the fix. Blockers and majors first; minors only if quick. If the cause is in someone else's code, say where and what to change.\n\nBUGS:\n${JSON.stringify(q.bugs, null, 1)}\n\nReturn one line per bug.`,
      { label: `dev:${q.owner}`, phase: 'Fix', model: WORKER })))
  report = must(await agent(`${BASE}${STACK}${GOAL}ROLE: Integrator. Engineers fixed bugs in parallel. Make the changes they left for others, get fmt, clippy and all tests passing, build the release programs, and do one whole job again through execute. Update ${dir}\\BUILD_REPORT.md with the true state, including what is still broken, and commit ${app} and the report to git. Return the report.\n\n${queues.map((q, i) => `## ${q.owner}\n${fixes[i] ?? 'NO REPORT: assume these bugs are not fixed'}`).join('\n\n')}`,
    { label: 'dev:integrator', phase: 'Fix', model: LEAD }), 'The integrator')
}
return { step, report, works, last_bugs_found: open, missing, note: 'Bugs found in the last round were sent for fixing but not tested again.' }
