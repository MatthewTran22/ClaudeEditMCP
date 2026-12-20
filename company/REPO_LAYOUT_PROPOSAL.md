# Folder layout: what to learn from Anthropic's Rattle repository

Written 18 December 2026 by the lead. Study only: nothing was moved, renamed, deleted or built. PRODUCT_DECISIONS.md beats this file.

## The recommendation, first

**Copy Rattle's habits, not its folders.** What makes Rattle easy for an agent is not where the code sits. It is three small things: one short front-door file that every agent reads, a "which guide for which job" table, and skills that teach a job step by step. We can add all three **now, without moving one file**, in about half a day, with almost no risk to the 23 December date.

Moving code folders (for example lifting `company/app` to the top) breaks the release script, the test scripts, the office viewer, every workflow brief and every open worktree, and buys little. **Do not do it before 23 December.** After that date, the one move worth making is to take the whole project **out of the synced (OneDrive) Desktop folder**, which fixes a real problem (paths too long for Windows, OneDrive touching build files) rather than a cosmetic one.

| Tier | What | When | Effort | Risk |
|---|---|---|---|---|
| **A** | Front-door file, rules in one place, a docs index, one skill for "build and test" | **Now** | Half a day | Very low |
| B | Tidy the notes: research papers into their own folder, old plans marked "history" | After 23 Dec | 1 to 2 hours | Low (briefs name these files) |
| C | Move code folders, rename crates | Not before 23 Dec; maybe never | 1 to 2 days, plus fixing | High |

---

## 1. What Rattle does that helps agents

Read on 18 December 2026 from GitHub pages, raw files and the GitHub folder listing service. Quotes are word for word.

| # | Lesson | Evidence |
|---|---|---|
| 1 | **One tiny front door.** `CLAUDE.md` is 11 bytes and only says `@AGENTS.md`. `AGENTS.md` is about 14 lines (642 bytes). Every tool, Claude or not, lands on the same text. | `CLAUDE.md` = `@AGENTS.md`; `AGENTS.md` size 642 in the folder listing |
| 2 | **The front door is a router, not a manual.** `AGENTS.md` is one table: "this kind of work goes to that guide". It holds no long rules. | Table: `.rt` files, `specs/`, `proofs/` go to `skills/rattle/SKILL.md`; `.antt` files go to `skills/antt/SKILL.md`. It says "read the matching skill before you write any." |
| 3 | **It warns about the one expensive trap up front.** Building the compiler takes hours, so the front door says check first. | "Check for `rattle/build/rattle` before you start that." (also: "which takes hours") |
| 4 | **Skills teach a job, in a fixed shape.** Two skills, each one `SKILL.md` of about 16 KB (200 to 240 lines): short intro, "the loop" (numbered steps), one whole worked example, rules, "habits that fail", "what to copy", "where to read more". Long detail is pushed into `references/` beside it. | `skills/rattle/SKILL.md` (15,928 bytes) plus `references/errors.md`, `large.md`, `lemmas.md`; `skills/antt/SKILL.md` (15,793 bytes) has "Common errors" and "Habits to drop" tables |
| 5 | **A docs index that names the reader.** `antt/docs/README.md` is one table of about 45 rows, file and what it is for, often saying who should read it and when. | e.g. `slow-checks.md` is for "whoever writes AnTT proofs" |
| 6 | **Each part explains itself in its own folder.** Each top folder has a README with its build commands and a map of its subfolders; library crates have a README too. | `rattle/README.md` maps `compiler/`, `library/`, `tests/`, `examples/`, `docs/`, `tools/`; `rattle/library/heap/README.md` (about 60 lines: "Big ideas", "Limits") |
| 7 | **The same shape everywhere.** Every Rattle crate has `src/`, `specs/`, `proofs/`, `tests/`, so an agent who learned one crate knows them all. | `rattle/README.md`: "Each crate keeps its specifications in `specs/` and its proofs in `proofs/`." `library/heap` has exactly `BUILD.bazel README.md proofs specs src tests` |
| 8 | **Honest about status and limits.** The top README says what is not done and not safe. | "Research preview. Not maintained and not accepting contributions." GUIDE.md ends with "What is missing" |

What it does **not** do, which matters just as much: there are **no instruction files in subfolders** that I found (no `CLAUDE.md`/`AGENTS.md` below the top; `antt/crates/antt-core` has no README either), no `.claude/` folder, no generated code maps. The top is shallow (3 code folders, 5 files); code sits 3 to 4 folders deep (`rattle/library/heap/src`).

### What I could not read

- The full file tree: GitHub's "whole tree" answer was over 10 MB and was refused, so I listed folders one by one. I checked the top, `skills/`, `rattle/`, `rattle/docs`, `rattle/library`, `rattle/library/heap`, `rattle/tests`, `antt/`, `antt/crates`, `antt/crates/antt-core`, `antt/docs`, `x86-model/`. A subfolder instruction file somewhere else could exist; I did not see one.
- `AGENTS.md` and the skills were read through a summarising reader, not byte for byte, so line counts are close, not exact.
- I did not read `antt/devloop.sh` (41 KB), `THREAT_MODEL*.md`, `REFERENCE.md`, `BY_HAND.md` or the `references/` files themselves.

---

## 2. What does NOT carry over

| Rattle does | Why copying it would be pretending |
|---|---|
| Three top folders for three separate research products (language, proof checker, x86 model) | We ship **one** desktop program. Splitting into look-alike top folders adds nothing. |
| Bazel builds, `BUILD.bazel` in every folder | We use Cargo and Trunk on Windows. Bazel would be weeks of work for no user benefit. |
| `specs/` and `proofs/` in every crate | Those are mathematical proofs. We have tests; ours already sit in `src/` and `tests/` the Rust way. |
| Linux only, "x86-64 Linux with no glibc" | We are Windows only, and our hardest problems (long paths, synced folders, sound) are Windows problems Rattle never has. |
| Huge reference docs (some over 100 KB) for outside researchers | Our readers are our own agents and a founder who wants short plain words. Our long docs already cost every agent tokens. |
| "Not maintained, not accepting contributions" | We are a product with a date. We need "what is current", not "what is frozen". |
| A team of humans and agents writing proofs | We run a standing team of ten agent roles with owners per folder (`OWNERS.json`). That is ours and it works; Rattle has nothing like it to copy. |

The honest summary: **Rattle's folder names fit Rattle. Its agent habits fit anyone.**

---

## 3. Where a fresh agent gets lost in our repository today

### Our layout now

| Place | What is there |
|---|---|
| top | `company/` (the product and all docs), `bridge/` (server for Claude on the web, its own Cargo workspace), `editor/` and `lab/` (older demos, each its own Cargo workspace), `highlight/` (Python, a one-off video), `office/` (the team viewer), `saved/` (old snapshots), `tools/` (git-ignored), `get-vod.ps1`, `.claude/` |
| `company/` | 20 Markdown docs at one level (about 520 KB together; SPEC.md alone is 966 lines), `MODULES.json`, `OWNERS.json`, `verdicts.json`, plus `app/`, `architecture/`, `design/`, `team/`, `tests/` |
| `company/app` | the real editor: 9 crates in `crates/`, 7 in `ui/`, `memcheck/` (20 measuring scripts), `requests/`, `build-page.ps1`/`.sh`, `.cargo/config.toml`, `.tools/` |
| `company/team` | 6 role notes (`core.md`, `player.md`, `timeline.md`, ...): the best "how to work here" text we have |
| `.claude/` | 14 workflow scripts, `launch.json`, 8 worktrees |

### Problems, worst first

| # | Problem | Evidence |
|---|---|---|
| 1 | **No front door at all.** There is no `CLAUDE.md` or `AGENTS.md` anywhere in the project. A fresh agent starts with nothing unless the orchestrator's brief tells it everything. | `git ls-files` finds only 4 READMEs: `bridge/`, `lab/`, `company/app/requests/`, `company/tests/sameness/` |
| 2 | **Standing rules live only in briefs and scattered notes.** Offline builds, our own build folder, `-j 4`, one build at a time, never `cargo fmt --all`, never play sound, test with a fresh home and a copy project, stop only your own processes: each is written in one or two places, differently. | `team/integrator.md` line 8 (offline, target folder, one build); `team/core.md` line 15 (never `cargo fmt --all`); `workflows/slices.js` and `editor-screen.js` repeat the sound and fmt rules in their own words; `team/player.md` warns the shared build folder can hold someone else's page |
| 3 | **"Which doc wins" is said four different ways.** ARCHITECTURE.md says it beats SPEC.md; REEL.md says it beats SLICES.md and ARCHITECTURE.md; the slices workflow says SLICES.md beats ARCHITECTURE.md. Only "PRODUCT_DECISIONS.md beats all" is the same everywhere. | Opening lines of `ARCHITECTURE.md`, `REEL.md`, `SLICES.md`; `workflows/slices.js` line 11 |
| 4 | **Living docs and old research sit side by side.** A newcomer cannot tell that `CLERK.md`, `IDEAS.md`, `VIDEO_VERSIONS.md`, `VIDEO_RESEARCH.md`, `letters-research.md` are background, and that `HOW_IT_WORKS.md` is partly out of date (it says the full editor screen is "On hold in this step"). | `company/` top; `HOW_IT_WORKS.md` folder map |
| 5 | **`company/MEMORY.md` is about RAM, not agent memory.** Agents also have an auto-memory file called `MEMORY.md`. Same name, different meaning. | `company/MEMORY.md` opens "Memory: where it went, what was cut" |
| 6 | **Folder names and crate names differ.** `ui/shell` is the crate `editor-ui`; everything else is `editor-<folder>`. An agent running `cargo test -p editor-ui-shell` fails. | `ui/shell/Cargo.toml` `name = "editor-ui"` |
| 7 | **Old demos still matter in hidden ways.** `release.ps1` takes Whisper from the old `editor/tools` folder by default. Delete or move `editor/` and releases quietly lose Whisper. | `crates/desktop/release.ps1`: `$Tools = "$PSScriptRoot\..\..\..\..\editor\tools"` |
| 8 | **Four Cargo workspaces** (`company/app`, `bridge`, `editor`, `lab`). Only one is the product. | four `Cargo.toml` files at those roots |
| 9 | **Worktrees pile up.** 8 worktrees under `.claude/worktrees`, all branches already merged into `editor-reel`; one (`player`) still has 2 changed files. | `git worktree list`; `git branch --no-merged editor-reel` is empty |

What already works and should stay: `ARCHITECTURE.md` has a clear parts table with owners and "must not"; `OWNERS.json` says who owns which folder; the team notes are short and full of real traps. Those are exactly the kind of thing Rattle's README and skills hold. We just never put a front door in front of them.

---

## 4. Recommended changes

### Tier A: no file moves (do now)

| Change | Benefit | Risk | Effort |
|---|---|---|---|
| **A1. Root `AGENTS.md`, about 40 lines, and a root `CLAUDE.md` that only says `@AGENTS.md`** (Rattle's exact trick). Contents: what this is in 3 lines; "PRODUCT_DECISIONS.md beats every other doc"; a routing table (working on crate X: read team note Y and ARCHITECTURE.md section Z); the standing rules in one list; the 4 commands (test, clippy, page build, release). | Every agent, in every worktree once merged, starts with the rules instead of waiting for a brief. Briefs get shorter. | Tiny. It is loaded into every agent, so it must stay short; a long one wastes tokens. | 1 to 2 hours |
| **A2. The standing rules, written once, in AGENTS.md.** Offline builds; your own `CARGO_TARGET_DIR`; `-j 4`; one build at a time, keep it under about 3 to 4 GB; format single files with `rustfmt`, never `cargo fmt --all`; never play sound, headless with `--mute-audio`; test on a copy project with a fresh `--home` and your own ports; stop only processes the job started; use a secondary display for any visible window; commit only your own files, no push. Workflow briefs then say "follow AGENTS.md" instead of retyping. | One source of truth; no more drift between briefs. | Briefs still carry old copies until each workflow is next edited. | Inside A1 |
| **A3. One project skill, `.claude/skills/build-and-test/SKILL.md`**, in Rattle's shape: the loop (build page, build engine, run tests, start a test server with its own home, check in headless Chrome), one worked example, "traps" (taken from the team notes: shared build folder, worktree-only failures, generated schema files never committed), "where to read more". | The part of every brief that is repeated becomes a skill agents load when they need it, not always. | Must be kept true when scripts change; the integrator owns it. | 2 hours |
| **A4. `company/README.md` as a docs index**: one table, file, "live" or "background", who should read it and when (Rattle's `antt/docs/README.md` shape). Also says plainly: `MEMORY.md` here means RAM. | A newcomer sees in 30 seconds which 5 docs matter. | None. | 30 minutes |
| **A5. One line on top of the stale docs**: "History, 16 Dec: kept for reference, REEL.md replaces it" on SLICES.md, SPEC.md parts, HOW_IT_WORKS.md's "on hold" line fixed. | Stops agents building from an old plan. | Editing a doc other agents read: one line only. | 15 minutes |

Not recommended even in Tier A: a `CLAUDE.md` in every crate. Rattle does not do it, and our team notes already hold that knowledge. A short README per crate is fine later, but the routing table in AGENTS.md pointing at `team/*.md` does the same job today.

### Tier B: small safe moves, docs only (after 23 Dec)

| Change | Benefit | Risk (what breaks) | Effort |
|---|---|---|---|
| B1. Move background papers (`CLERK.md`, `IDEAS.md`, `VIDEO_VERSIONS.md`, `VIDEO_RESEARCH.md`, `letters-research.md`, `IMPORT_SPEED.md`, `TOOLS_TEST.md`, `COSTS.md`, `FIELD_NOTES.md`) into `company/research/` | The top of `company/` shows only live docs | Links inside docs, a comment in `crates/claude/src/tools_tests.rs`, and the `highlight`, `build-app`, `build-mcp-app` and `product-team` workflows that name these paths need updating; `office/` reads `company/verdicts.json` (leave that one) | 1 hour |
| B2. Rename `company/MEMORY.md` to `company/research/RAM.md` | Ends the name clash | `memcheck/scenario.sh` comment and BUILD_REPORT mention it | 10 minutes |
| B3. Move `editor/`, `lab/`, `highlight/`, `saved/` into `old/` | Top shows only what is alive | **`release.ps1` loses Whisper** (point `-Tools` somewhere first); `lab/README.md` uses `../editor/tools`; `launch.json` "editor" entry | 30 minutes plus a release test |
| B4. Remove the 8 finished worktrees | Less clutter, less disk | `player` has 2 changed files: look first | 10 minutes |

Why not now: the workflow briefs and other agents working this week name these files by path. A move mid-week breaks a running brief for a small gain.

### Tier C: real restructuring of code folders (not before 23 Dec)

| Change | Benefit | What breaks |
|---|---|---|
| C1. Lift `company/app` to the top (`crates/`, `ui/` at the root) | Shorter paths; looks like a normal Rust repo | `release.ps1` (`$Out` and `$Tools` count folders up); `build-page.ps1`/`.sh` stay inside but every caller path changes; `company/tests/sameness/run.mjs` (`'../../app'`); `OWNERS.json` (`"bridge": ["../../bridge"]` and every folder); `MODULES.json`; every workflow BASE string ("App workspace: ${root}/company/app"); every team note and ARCHITECTURE.md path; `.cargo/config.toml` moves with it; the worktree checkouts would all fight a giant rename at merge |
| C2. Rename crates so folder = name (`ui/shell` to `editor-ui-shell`) | No more wrong `-p` names | Every `Cargo.toml` that depends on `editor-ui`, clippy commands in `team/integrator.md`, the wasm file name Trunk makes (`editor-ui_bg.wasm`, which `team/player.md` tells agents to grep) |
| C3. Move the project out of a synced Desktop folder (e.g. `C:\dev\editor`) | **The only Tier C move with a real benefit**: today the build folder must live in Temp because "Paths in this folder are too long for Windows" (`.cargo/config.toml`), and a cloud-synced folder syncs a project folder full of video and build output | Agent memory is keyed to the project path and must be copied to the new key; `office/server.mjs` finds agent logs by that same key; `.claude/launch.json`; every absolute path in briefs; all 8 worktrees must be removed first and re-made |

Merging the four Cargo workspaces into one is not recommended at all: `bridge` deploys to Vercel on its own, and `editor`/`lab` are old.

---

## 5. Before and after (Tier A, the recommendation)

Only new files are marked `+`. Nothing moves.

```
claude-video-editor/
+ AGENTS.md                 the front door: what this is, rules, routing table, 4 commands
+ CLAUDE.md                 one line: @AGENTS.md
  .claude/
    workflows/              (briefs shrink over time to "follow AGENTS.md")
+   skills/
+     build-and-test/
+       SKILL.md            the loop, one worked example, traps, where to read more
  company/
+   README.md               docs index: file, live or background, who reads it when
    PRODUCT_DECISIONS.md      beats every other doc (unchanged)
    REEL.md  ARCHITECTURE.md  DESIGN.md  ...   (one "History" line on stale ones)
    app/  architecture/  design/  team/  tests/   (unchanged)
  bridge/  office/  editor/  lab/  highlight/  saved/  get-vod.ps1   (unchanged)
```

After Tier B (later), `company/` would also have `research/` holding the nine background papers, and the old demos would sit in `old/`, with `release.ps1 -Tools` pointed at a real tools folder first.

---

## 6. Timing

| When | What | Why |
|---|---|---|
| **Now (before 23 Dec)** | Tier A: A1, A2, A4, A5 today; A3 when the integrator next has a gap | No paths change, so nothing running can break. It pays back on the very next agent started. |
| After 23 Dec, first week | Tier B, then decide on C3 (leave the synced folder) | Docs moves need the briefs updated at the same time, which is calm-week work. Leaving a synced folder is the real fix for long paths. |
| Only if there is a clear need | C1, C2 | High cost, almost no gain for the product. A good front door makes the current folders easy enough to find. |

---

## 7. Questions only the founder can answer

1. **Can we mark SPEC.md, SLICES.md and HOW_IT_WORKS.md as "history" where REEL.md replaced them?** You decide which plans are still alive; agents should not guess.
2. **After 23 December, may we move the project out of the synced Desktop folder** (for example to `C:\dev\editor`)? It fixes long paths and the sync service touching files, but agent memory and the office viewer must be moved with it.
3. **Are `editor/`, `lab/`, `highlight/` and `saved/` finished?** If yes, after 23 December they go into `old/` (Whisper for releases gets its own folder first).
