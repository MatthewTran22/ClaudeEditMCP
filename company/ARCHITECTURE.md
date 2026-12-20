# Architecture

For the engineers. PRODUCT_DECISIONS.md beats this file. This file beats `architecture/ENGINE.md`, `architecture/EDITING.md`, `design/UX.md` and SPEC.md. DESIGN.md decides how things look. Where this file is silent, those notes still hold: ENGINE.md for measured numbers and traps, EDITING.md for how Claude's script looks, UX.md for what every click does.

The types are not repeated here. Read them: `crates/core/src/project.rs`, `command.rs` and `crates/messages/src/`. Together they are about 1,100 lines, and everything else follows from them.

## 1. In short

- One program. The **engine** (Rust) holds the project and does all the work. The **page** (Rust, as wasm) draws it.
- The page is served by the engine from 127.0.0.1. The window and a normal browser load the same page from the same server, so there is **one way to talk and one thing to test**.
- Every change is a `Command`, applied by one function. The window, Claude's script and the command line all use it.
- A change is never sent as "what to do" but as "what is different now". That one list does undo, redo, saving, updating the page and telling Claude what the person did.

## 2. The parts

```
                 editor-claude (private: search, execute, MCP, command line)
                        |                     |
                 editor-desktop ------> editor-engine  (joins the parts, serves the page)
                   (the window)          /    |    \
                              editor-media    |     editor-playback (sound mixer, drawn words)
                                  |    \______|________/
                              editor-desk  (the open project: lock, history, saving)
                                  |
                            editor-messages  (what page and engine say to each other)
                                  |
                              editor-core  (project, commands, layout, captions, layers)

 page:  editor-ui (shell) -> ui-panels -> ui-timeline, ui-player -> ui-state, ui-kit -> messages, core
```

Arrows point at what a part needs. Nothing points back up.

| Folder | Owner | Holds | Must not |
|---|---|---|---|
| `crates/core` | core | Types, `apply`, `lay_out`, `captions`, `layers_at`, `check`, `review`, finding words | Touch files, threads, clocks or the screen |
| `crates/messages` | integrator | `Request`, `Reply`, `Event`, addresses of media | Hold logic |
| `crates/desk` | core | `Desk`: the one lock, drafts, history, the saving thread | Run programs; know about Claude's scripts |
| `crates/playback` | player | `sound::mix`, `text::draw` | Know where sound comes from (it asks `SoundFiles`) |
| `crates/media` | player | `MediaRoom`: import, background work, words, cache, export | Change the project, except through `Desk` |
| `crates/engine` | integrator | `Engine::answer`, the server, importing as one step, `editor-dev` | Contain editing rules |
| `crates/desktop` | integrator | The window, tray, file windows, clipboard | Contain anything a browser test cannot reach |
| `crates/claude` | core | Two tools, the door, receipts, connections | Be needed by anything |
| `ui/state` | integrator | `Editor`: all signals, following the engine, dropped and pasted files, `placing` (what a click or a drop adds) | Draw |
| `ui/kit` | left | Colors, buttons, icons, times | Know about the project |
| `ui/timeline` | timeline | Lower half of the window, `actions`, keys | |
| `ui/player` | player | `Stage`: the picture, and sound | |
| `ui/panels` | left (`src/left`), right (`src/right`) | Everything else on screen | Draw inside `Stage` |
| `ui/shell` | right | Puts the parts side by side, `index.html` | |

`crates/claude` can be deleted and the rest still builds (checked).

## 3. How data flows

### A click: the person presses Split
1. `ui/timeline/actions.rs` finds the clip and the moment under the playhead and calls `editor().edit("Split", [Command::Split ..])`.
2. `POST /api` with `Request::Edit`. The server hands it to a thread that may wait, which calls `Engine::answer`, then `Desk::edit`.
3. `Desk` takes the lock, applies the commands to a draft, compares draft and original, stores the result as a `Step`, and swaps the draft in. EDITING.md measured 0.3 ms with 1,000 clips.
4. Still under the lock it queues one line for the saving thread and sends `Event::Changed` to every open page. So everybody sees changes in the same order.
5. The page plays the changes on its own copy. `timeline`, `layout` and `captions` follow by themselves, and what uses them is redrawn.

### A drag
1. `begin_drag()`, so Claude waits.
2. On each move, `preview_drag(commands)` applies the whole change to a copy **in the page** and shows it. The engine is not asked.
3. On release, `finish_drag(title, commands)` sends the same commands once: one undo step. The copy stays on screen until the answer comes, so nothing jumps.
4. Esc: `finish_drag` with no commands.

### A Claude edit
1. A way in (the local MCP address, the command line, and the connection to the bridge, whose code is taken over from `bridge/helper` as it is) receives a script, checks that its connection is allowed, and calls `door::run_script`. Ways in never run anything themselves.
2. The door waits for the person's hand (5 s at most), takes `desk.draft()`, and runs the script on it **without the lock**, with the same `apply` and `By::CLAUDE`.
3. `desk.commit(draft)`. If the person changed anything meanwhile it answers `moved_on`, and the script runs again on the new project, at most three times. This is why scripts get no clock and no random numbers.
4. Committed: one step, one `Event::Changed`, like any other. The page asks for `Request::Review` and marks what changed in yellow.
5. The door waits until the step is on the disk, then does pictures and exports, then answers within 200 s. Slower work goes on and the answer names the job.
6. It writes a `Receipt`, also for a failure.

### An export
1. `Request::Export` reaches `MediaRoom::export`. It keeps the project as it is at that moment (`Desk::now`, a few pointers). Later edits do not touch it.
2. For every frame, `layers_at` gives the list of pictures. ffmpeg decodes, the graphics card draws, ffmpeg encodes. Sound comes from `sound::mix` and words from `text::draw`: **the same code the preview uses**.
3. It writes to a temporary name, checks the length, then renames. It never overwrites.
4. Progress goes out as `Event::Jobs`.

### Playing
1. The page works out `layers_at` itself for every frame, from its own copy of the project. The engine is only asked for video parts, finished sound and drawn words.
2. The sound is the clock. Two players take turns on Main (ENGINE.md section 1).

## 4. Threads, and what may never block

| Thread | Does | Never |
|---|---|---|
| Page | Draws. A screen frame is 16 ms | Compute over all clips or words on each mouse move |
| tokio | Serves requests | Call `Engine::answer`, `desk`, ffmpeg or file code directly. Use `spawn_blocking` |
| Threads that may wait | `Engine::answer`, mixing, stills | |
| `saving` | All writing of the project, in order | |
| Media: 3 for ffmpeg, 1 for Whisper, 1 for export | Background work | Hold the desk lock while working |
| A script | Runs on a draft | Hold the lock |

**The lock in `Desk` is for work in memory only.** No file, no program, no script, no waiting while holding it. If you think you need more, take `now()` or `draft()`, let go, and come back with `commit`.

Questions about media (`piece`, `thumbs`, `wave`) answer from what is ready and never wait. "Not ready" is a normal answer (404); the page shows what it has.

## 5. Errors

- One type: `Refused { code, message }`. The code is for programs and never changes. The message is a whole sentence for a person that says what to do.
- A refused edit changes nothing, because only a draft was touched.
- `Editor::edit` and `send` show the message in the tools row. Use `ask` to handle a code yourself, such as `has_your_changes` or `in_use`.
- No `unwrap` or `expect` outside tests. A poisoned lock is taken anyway: the project is only ever swapped whole.
- Nothing fails silently. If it does not matter that something fails, say why in a comment.
- `not_built` is the code for what is not written yet. At the end, none may be left.

## 6. Decisions

| Question | Decision | Why |
|---|---|---|
| Tauri's own messages, or HTTP? | HTTP and a web socket for everything. The page never uses Tauri | Same path in app and browser, so tests without a window test the real thing. The page gets no powers over Windows. ENGINE.md found this faster for video |
| Who may reach the server? | 127.0.0.1 only. A cookie that only the address with a random key hands out. Host and Origin are checked. In the app the port and key are new at every start | Stops web pages and other computers, not a harmful program running as the same person |
| One big answer per file? | At most 4 MB at a time | A browser allows six connections; a player would keep one busy |
| Words: all, or only what is visible? (ENGINE.md against EDITING.md) | The page gets all words, without loudness | 16,539 words are one or two megabytes. Captions, search and the Words panel are then simple and instant. Pictures and waves still come only for what is in view |
| How is a word named? (EDITING.md: by number) | By its start time in hundredths, `WordKey` | Whisper hears the part under the playhead first, so numbers would shift. A fix also survives writing the words down again |
| Gaps in Main? (EDITING.md: none. UX.md: yes) | A gap is a clip with `Source::Gap` | Ripple still needs no code |
| What happens to things on a cut clip? | They stay tied to the cut piece, so they hide, and return with it. A title or picture that reaches past the cut starts at the join. A sound does not | UX.md's behaviour without losing anything |
| Trimming | Hides footage in a cut piece beside the clip; dragging out uses that up first | Every cut mark works the same way |
| Bringing back a cut | The pieces are glued together again if nobody could tell. The person's footage is remembered in `Clip::kept`, so Claude does not cut it again | No seams, and "done by hand wins" |
| Lanes | Seven fixed kinds, up to four rows each. Rows are worked out when things overlap. Mute and hide are for the kind | People never manage lanes |
| Shapes | 16:9, 9:16, 1:1, 4:5 (UX.md), plus `Fit`: fill, or whole with a blurred copy behind (the demo's `tall_fit`) | Both were liked |
| Jumps between two pieces of one shot | `framing` (a little closer), `sound_early` (sound leads), or something on top | The founder's list |
| Transitions | Fades, `Flash`, `Black`. No others | A few that look good |
| Claude's marks | Worked out from the steps since "Keep all", not stored on clips | Nothing to keep in step |
| Deleting | An edit goes to the project's bin. Only the person empties it. The log keeps every step of the last 30 days | Nothing from Claude's side destroys anything |
| Sounds with the app | `Library::sounds`, added by name with `AddLibrarySound` | Claude can add them without any path |
| Paths | `AddMedia`, `RelinkMedia`, `RemoveMedia` and `EmptyBin` refuse Claude in `apply` itself. Claude never sees `Media::path` | A leaked connection can reach nothing else |
| Clips on the timeline: elements or canvas? | One canvas for the lanes, drawing only what is in view. `.c` and `.cut` rules in `timeline.css` are the source of sizes and colors. Rows above, lane names, menus and typing are elements | Measured at 0.5 ms with 3,000 clips, from JavaScript. Rust in the page still has to be measured |
| Fonts | Those of Windows | Nothing may be downloaded, and we ship none |
| Claude's script language | JavaScript in QuickJS, inside our program | Claude knows it best, and it was tested. **The founder should still say yes**: it is not our code being JavaScript, but it is JavaScript |
| A face to zoom to | Not found automatically. Claude looks at a still and gives the point | Needs a model we may not download |

## 7. Working on it

```
cargo check -p <crate>            cargo test -p <crate>
./build-page.sh --dist <folder>   cargo run -p editor-engine -- --port <yours> --home <temp folder> --web <folder>
cargo check -p editor-ui --target wasm32-unknown-unknown
```

- `app/.cargo/config.toml` already sets the build folder and 4 jobs. Nothing to set by hand.
- Open the address with `?key=dev` once; it sets the cookie. With curl: `-b editor_<port>=dev`.
- `cargo run -p editor-claude -- ...` is the same server with Claude in it.
- Give your own `--dist` and `--home`, so that nobody builds over you. The `wasm-bindgen` program is in `app/.tools`; `build-page` finds it.
- Windows you open: `EDITOR_TITLE="TEST, not the app"` and `EDITOR_HOME=<temp folder>`.

| Ports | |
|---|---|
| 4330 | The shared development server |
| 4331 core, 4332 media, 4333 playback, 4334 claude, 4335 timeline, 4336 panels, 4337 and 4338 desktop | Your own |
| 4339 | Controlling a test browser, one at a time |
| 4340 | Claude's local MCP address in the app. Tests use 4341 to 4349, which is why it must be changeable |

**Whose file is it?** See OWNERS.json. Never edit another's file. If you need something, write `app/requests/<you>-to-<owner>.md`: what, and the exact signature. Owners look there before they finish, and only add to shared types: a new field, a new variant. They do not rename or remove. Until then, work around it in your own files.

Everything that others build against was written for real, so start from what is there. What is missing says `not_built` or "For the ... engineer".

## 8. What is already true

Run and seen: the window opens with the page in it and closes cleanly; the same page in a headless browser; a change made outside appears in the open page, and Undo in the page takes it back; importing the 2 h 31 min stream takes 0.2 s; parts of files, a still, and the refusal of strangers.
Tested: 4,000 random edits undone and redone exactly; 1,000 cuts brought back without a seam; trimming in and out; reopening with undo intact; two copies cannot open one project.

Not built or not tried: playing, the timeline's lanes, pictures and waves, words, export, sound, drawn words, scripts and MCP, file windows, the clipboard, dropped files, the tray, shortening pauses, most warnings, some rows in Changes, a release build, and stopping the app in the middle of a save. `layers_at` compiles but nobody has looked at its pictures.

## 9. Order of work

Claude's side comes first (PRODUCT_DECISIONS.md, "MCP first").
1. Word times, the sound mixer, drawn words, export, the sounds that come with the app, scripts and MCP, the tray. At the end of this, a fresh Claude can remake a video like `highlight/best-of.mp4`.
2. Playing, the timeline, the panels.
3. Cut first if time runs short: "Show before", source view, dragging files with a live ghost, fine trim.
