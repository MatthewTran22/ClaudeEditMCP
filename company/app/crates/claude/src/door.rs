//! The one door. Every script, from MCP, the command line or the bridge, goes through `run_script_as`.
//! The check for access before a video is made (`Permit`) is here, and nowhere else.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use editor_core::change::Author;
use editor_core::{Refused, lay_out, refused};
use editor_desk::seconds_now;
use editor_messages::{AssistantState, ExportOrder, ExportSize, JobId, JobState};

use crate::host::{Post, Session, Shot as WantedShot};
use crate::{Claude, Outcome, Receipt, lock, sandbox, store};

/// A call from the web must be over in 240 seconds, so the answer comes within this.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(200);
/// Most letters in one answer, about 10,000 tokens. Longer is cut short.
pub const LONGEST_ANSWER: usize = 40_000;
/// How long a new Claude waits for the person to press Allow before it is told to try again.
pub const ADMIT_WAIT: Duration = Duration::from_secs(60);
const TRIES: u32 = 3;

/// What goes back to Claude.
#[derive(Clone, Debug)]
pub struct Answer {
    /// Short. Includes the new step and what was left alone.
    pub text: String,
    /// JPEG sheets, only when the script asked for them.
    pub pictures: Vec<Vec<u8>>,
    pub receipt: Receipt,
}

impl Answer {
    pub fn failed(&self) -> bool {
        matches!(self.receipt.outcome, Outcome::Failed(_))
    }
}

/// Asked before a video is made, by a way in that looks after access. The bridge is one.
pub trait Permit: Send + Sync {
    /// One id for each video, in the same order. `Err` holds the sentence for Claude.
    fn ask(&self, videos: &[Wanted]) -> Result<Vec<String>, String>;
    /// How it ended, for these ids: true when the video was made. Called exactly once for every id that `ask` gave.
    fn done(&self, jobs: &[String], made: bool);
}

/// A video a script wants made.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub name: String,
    /// What it is made of, from `edit_fingerprint`. The same edit again is the same video.
    pub edit: String,
}

/// What a video is made of, without any name or id: the same edit renamed, or a copy of it, gives the
/// same fingerprint, so that making it again is not counted as a new video. A changed cut, effect,
/// file or size gives a new one.
pub fn edit_fingerprint(
    project: &editor_core::Project,
    t: &editor_core::Timeline,
    size: ExportSize,
) -> String {
    use editor_core::{Anchor, ClipId, End, ItemId, TimelineId};
    let mut t = t.clone();
    // Ids become places, so a copy, whose ids are new, looks the same.
    let place: std::collections::HashMap<ClipId, u32> = t
        .main
        .iter()
        .enumerate()
        .map(|(n, c)| (c.id, n as u32))
        .collect();
    let anchor = |a: &mut Anchor| {
        if let Anchor::Moment { clip, .. } = a {
            *clip = ClipId(place.get(clip).copied().unwrap_or(u32::MAX));
        }
    };
    t.id = TimelineId(0);
    t.name.clear();
    t.slices.clear();
    for (n, clip) in t.main.iter_mut().enumerate() {
        clip.id = ClipId(n as u32);
        clip.slice = None;
        clip.by_hand.clear();
    }
    for (n, item) in t.items.iter_mut().enumerate() {
        item.id = ItemId(n as u32);
        item.by_hand.clear();
        anchor(&mut item.start);
        if let End::At(a) = &mut item.end {
            anchor(a);
        }
    }
    // The files themselves, and the spelling fixes that change the captions.
    let mut files: Vec<_> = t
        .main
        .iter()
        .filter_map(|c| c.media())
        .chain(t.items.iter().flat_map(|i| i.what.media()))
        .collect();
    files.sort();
    files.dedup();
    let files: Vec<_> = files
        .iter()
        .filter_map(|id| project.media(*id))
        .map(|m| (m.id, &m.fingerprint, &m.word_fixes))
        .collect();
    let text = serde_json::to_string(&(&t, files, size)).unwrap_or_default();
    // FNV-1a: the same on every computer and in every version, unlike Rust's own hasher.
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// Who sends a script.
#[derive(Clone)]
pub struct Who {
    /// Stays the same for the same connection. The person's "Allow" is remembered under it.
    pub id: String,
    /// What it calls itself. Shown as a name, never trusted.
    pub name: String,
    /// Needs no "Allow": the person's own command line, which holds a secret from a file only they can read.
    pub trusted: bool,
    pub permit: Option<Arc<dyn Permit>>,
    /// The MCP session of this call. A session not seen before is a new visit.
    pub visit: Option<String>,
}

impl Who {
    pub fn mcp(name: &str) -> Who {
        let name: String = name.chars().filter(|c| !c.is_control()).take(60).collect();
        Who {
            id: format!("mcp:{name}"),
            name,
            trusted: false,
            permit: None,
            visit: None,
        }
    }

    pub fn in_visit(mut self, session: Option<String>) -> Who {
        self.visit = session;
        self
    }

    pub fn cli() -> Who {
        Who {
            id: "editor-do".into(),
            name: "editor-do (command line)".into(),
            trusted: true,
            permit: None,
            visit: None,
        }
    }

    pub fn bridge(permit: Arc<dyn Permit>) -> Who {
        Who {
            id: "bridge".into(),
            name: "Claude on the web, through the bridge".into(),
            trusted: false,
            permit: Some(permit),
            visit: None,
        }
    }
}

/// The local door: for tests and the command line.
pub fn run_script(claude: &Claude, script: &str) -> Answer {
    run_script_as(claude, &Who::cli(), script)
}

/// Runs a script on a draft, and commits it as one step. If the person changed something meanwhile, it
/// runs again on the new project, at most three times. Blocks, so never call it from async code directly.
pub fn run_script_as(claude: &Claude, who: &Who, script: &str) -> Answer {
    let began = Instant::now();
    let mut report = Report::default();
    let result = admit_and_run(claude, who, script, began, &mut report);
    // A video was permitted, and the script ended without starting it: give the permit back.
    if result.is_err() {
        release(who, &mut report);
    }
    let (mut text, pictures, outcome) = match result {
        Ok((text, pictures)) => (
            text,
            pictures,
            if report.step.is_some() {
                Outcome::Changed
            } else {
                Outcome::OnlyRead
            },
        ),
        Err(problem) => {
            // The one place where every failure leaves: no place on the disk, nothing a program printed.
            let problem = Refused {
                message: crate::clean::failure_for_claude(&problem.code, &problem.message),
                ..problem
            };
            (
            // The code word is for scripts; a refused connection is only the sentence.
            if matches!(problem.code.as_str(), "removed" | "not_allowed") {
                format!("{}\nNothing was changed.", problem.message)
            } else {
                format!("{}\nNothing was changed.", problem)
            },
            Vec::new(),
            Outcome::Failed(problem),
            )
        }
    };
    // And what is left of a program's voice in an answer that did not fail (a picture that was not made).
    text = crate::clean::answer_for_claude(&text);
    if text.chars().count() > LONGEST_ANSWER {
        text = text.chars().take(LONGEST_ANSWER).collect::<String>()
            + "\n(cut short: the answer was too long. Return less, or read a shorter stretch.)";
    }
    let receipt = Receipt {
        time: seconds_now(),
        who: who.id.clone(),
        script: script.chars().take(20_000).collect(),
        outcome: outcome.clone(),
        step: report.step,
        commands: std::mem::take(&mut report.commands),
        seconds_read: report.seconds_read,
        seconds_changed: report.seconds_changed,
        seconds_exported: report.seconds_exported,
        videos: report.videos,
        answer_length: text.chars().count(),
    };
    store::write_receipt(&claude.folder, &receipt);
    match &outcome {
        Outcome::Failed(_) => claude.set_state(if claude.is_paused() {
            AssistantState::Paused
        } else {
            AssistantState::Failed
        }),
        Outcome::Changed => {
            // Said to the person in the window, so in words, not in seconds alone.
            let result = if report.videos > 0 {
                format!("Started {} video(s)", report.videos)
            } else if report.seconds_changed >= 0.5 {
                format!("Changed {:.0} s of the edit", report.seconds_changed)
            } else {
                "Changed the edit".to_string()
            };
            claude.set_result(Some(result));
            keep_state(claude);
        }
        Outcome::OnlyRead => keep_state(claude),
    }
    Answer {
        text,
        pictures,
        receipt,
    }
}

fn keep_state(claude: &Claude) {
    claude.set_state(if claude.is_paused() {
        AssistantState::Paused
    } else {
        AssistantState::Connected
    });
}

/// What the receipt needs, filled in as the script goes.
#[derive(Default)]
struct Report {
    step: Option<u64>,
    commands: Vec<String>,
    seconds_read: f64,
    seconds_changed: f64,
    seconds_exported: f64,
    videos: u32,
    /// The videos the permit allowed, and the ids it gave for them, until a video starts or the script ends.
    permitted: Vec<Wanted>,
    held: Vec<String>,
}

/// Settles what the permit allowed but no video was started for.
fn release(who: &Who, report: &mut Report) {
    report.permitted.clear();
    let held = std::mem::take(&mut report.held);
    if let Some(permit) = &who.permit
        && !held.is_empty()
    {
        permit.done(&held, false);
    }
}

fn admit_and_run(
    claude: &Claude,
    who: &Who,
    script: &str,
    began: Instant,
    report: &mut Report,
) -> Result<(String, Vec<Vec<u8>>), Refused> {
    claude.admit(who, ADMIT_WAIT)?;
    // One script at a time. A second one waits its turn, but not for ever.
    let _turn = loop {
        match claude.script_line.try_lock() {
            Ok(turn) => break turn,
            Err(std::sync::TryLockError::Poisoned(p)) => break p.into_inner(),
            Err(std::sync::TryLockError::WouldBlock)
                if began.elapsed() < Duration::from_secs(60) =>
            {
                std::thread::sleep(Duration::from_millis(20))
            }
            Err(_) => {
                return Err(refused(
                    "busy",
                    "Another script is still running. Try again in a moment.",
                ));
            }
        }
    };
    claude.abort.store(false, Ordering::Relaxed);
    claude.set_state(AssistantState::Working {
        doing: "running a script".into(),
    });
    let open = claude.engine.open();
    let mut tries = 0;
    let mut waits = 0;
    loop {
        // Wait a little longer than a drag can last, so a page that died mid-drag
        // costs one slow script instead of a refusal.
        if !open
            .desk
            .wait_for_hand(editor_desk::DRAG_EXPIRES + Duration::from_secs(1))
        {
            return Err(refused(
                "person_is_editing",
                "The person is dragging something in the editor. Try again in a few seconds.",
            ));
        }
        let note = person_note(claude);
        let draft = open.desk.draft();
        let session = Rc::new(RefCell::new(Session::new(&claude.engine, draft)));
        let ran = sandbox::run(&session, script, claude.abort.clone());
        let session = Rc::try_unwrap(session)
            .map_err(|_| refused("internal", "The script did not end cleanly."))?
            .into_inner();
        if session.reads_grew {
            // Reading counts even when the script then fails: the person's words were still read.
            crate::store::write_reads(open.desk.folder(), &session.reads);
        }
        report.commands = session.commands.clone();
        report.seconds_read = session.seconds_read;
        let text = match ran {
            Ok(text) => text,
            Err(problem) if problem.code == "words_not_ready" && waits < 6 => {
                waits += 1;
                // "If words are still being heard, execute waits and runs the script again."
                let left = ANSWER_WITHIN
                    .saturating_sub(began.elapsed())
                    .min(Duration::from_secs(150));
                match session.waiting {
                    Some((media, from, to)) if open.media.wait_for_words(media, from, to, left) => {
                        continue;
                    }
                    _ => return Err(problem),
                }
            }
            Err(problem) => return Err(problem),
        };
        let mut text = (if note.is_empty() {
            String::new()
        } else {
            format!("{note}\n")
        }) + &session
            .log
            .iter()
            .map(|l| format!("{l}\n"))
            .collect::<String>()
            + &text;
        let changed = session.changed();
        let wants_export: Vec<Wanted> = session
            .post
            .iter()
            .filter_map(|p| {
                let Post::Export {
                    timeline,
                    name,
                    size,
                    upscale: _,
                } = p
                else {
                    return None;
                };
                let t = session.draft.project.timeline(*timeline)?;
                Some(Wanted {
                    name: name.clone(),
                    edit: edit_fingerprint(&session.draft.project, t, *size),
                })
            })
            .collect();
        if (changed || session.undo_wanted || !wants_export.is_empty()) && claude.is_paused() {
            return Err(refused(
                "paused",
                "The person paused Claude. Nothing was changed. Reading still works.",
            ));
        }
        if report.permitted != wants_export {
            // A second run that wants other videos: what the first one was allowed is given back first.
            release(who, report);
            if !wants_export.is_empty() {
                let longest = export_seconds(&session);
                check_limits(claude, wants_export.len(), &longest)?;
                if let Some(permit) = &who.permit {
                    report.held = permit
                        .ask(&wants_export)
                        .map_err(|sentence| refused("no_access", sentence))?;
                }
                report.permitted = wants_export.clone();
            }
        }
        claude.set_state(AssistantState::Working {
            doing: if changed {
                "editing".into()
            } else {
                "looking".into()
            },
        });
        if let Some(hook) = lock(&claude.before_commit).clone() {
            hook(tries + 1);
        }
        let posts = session.post.clone();
        let (made, step_title, draft, seconds_changed) = (
            session.made.clone(),
            title_of(&session),
            session.draft,
            session.seconds_changed,
        );
        let mut seen = lock(&claude.seen_step);
        if changed {
            check_change_budget(claude, report.commands.len())?;
            match open.desk.commit(draft, &step_title, made.clone()) {
                Ok(done) => {
                    lock(&claude.changes).push((seconds_now(), report.commands.len()));
                    report.step = Some(done.step);
                    report.seconds_changed = seconds_changed;
                    text.push_str(&format!(
                        "\nstep s{} ({} things)",
                        done.step,
                        report.commands.len()
                    ));
                    // There is one edit, and the app shows it.
                    text.push_str(if claude.engine.is_seen() {
                        "\nThe person sees this in the app now: it shows the project's one edit. If they do not like it, undo takes the step back."
                    } else {
                        "\nThe app window is closed: the person sees this when they open it. It shows the project's one edit; undo takes the step back."
                    });
                    *seen = done.step;
                }
                Err(problem) if problem.code == "moved_on" => {
                    drop(seen);
                    tries += 1;
                    if tries >= TRIES {
                        return Err(refused(
                            "person_is_editing",
                            "The person kept changing the project while the script ran. Nothing was changed. Try again in a moment.",
                        ));
                    }
                    continue;
                }
                Err(problem) => return Err(problem),
            }
        }
        drop(seen);
        if session.undo_wanted {
            text.push_str(&take_back_own_step(&open));
        }
        *lock(&claude.seen_step) = open.desk.now().step;
        if !made.left_alone.is_empty() {
            text.push_str(&format!(
                "\nleft alone, because the person set it by hand: {}",
                made.left_alone.join("; ")
            ));
        }
        if !made.notes.is_empty() {
            text.push_str(&format!("\n{}", once_each(&made.notes).join("; ")));
        }
        if let editor_messages::SaveState::Failed { message } = open.desk.wait_until_saved() {
            text.push_str(&format!(
                "\nWARNING: the project could not be saved to disk: {message}"
            ));
        }
        if open.desk.now().project.media.is_empty() {
            text.push_str("\nThere are no files in the project yet. Ask the person to add videos, pictures or sounds in the editor.");
        }
        // From here every video is settled one by one, by its own id.
        report.permitted.clear();
        let mut ids = std::mem::take(&mut report.held).into_iter();
        let (extra, pictures) = after_saved(claude, who, &open, &posts, began, report, &mut ids);
        text.push_str(&extra);
        return Ok((text, pictures));
    }
}

fn title_of(session: &Session) -> String {
    if session.title.is_empty() {
        format!(
            "Claude: {} change{}",
            session.commands.len(),
            if session.commands.len() == 1 { "" } else { "s" }
        )
    } else {
        format!("Claude: {}", session.title)
    }
}

/// Tells Claude what the person did since Claude last looked, so that it does not undo it by mistake.
fn person_note(claude: &Claude) -> String {
    let history = claude.engine.open().desk.history();
    let seen = *lock(&claude.seen_step);
    let mine: Vec<&str> = history
        .steps
        .iter()
        .filter(|s| s.number > seen && s.number <= history.now && s.by == Author::Person)
        .map(|s| s.title.as_str())
        .collect();
    if mine.is_empty() {
        return String::new();
    }
    let shown: Vec<&str> = mine.iter().rev().take(5).copied().collect();
    format!(
        "The person changed {} thing{} since you last looked: {}",
        mine.len(),
        if mine.len() == 1 { "" } else { "s" },
        shown.join(", ")
    )
}

/// Claude may take back its own last step, never the person's.
fn take_back_own_step(open: &editor_engine::Open) -> String {
    let history = open.desk.history();
    let Some(step) = history.steps.iter().find(|s| s.number == history.now) else {
        return "\nNothing to undo.".into();
    };
    if step.by != Author::Claude {
        return format!(
            "\nNot undone: the last step, s{} \"{}\", is the person's, and you cannot undo the person's steps.",
            step.number, step.title
        );
    }
    match open.desk.undo() {
        Ok(()) => format!(
            "\nTook back s{} \"{}\". history() marks it (undone); the person can redo it.",
            step.number, step.title
        ),
        Err(problem) => format!("\n{problem}"),
    }
}

/// How long each video this script asks for will be, in seconds.
fn export_seconds(session: &Session) -> Vec<f64> {
    session
        .post
        .iter()
        .filter_map(|p| match p {
            Post::Export { timeline, .. } => session
                .draft
                .project
                .timeline(*timeline)
                .map(|t| lay_out(t).length.seconds(t.rate)),
            _ => None,
        })
        .collect()
}

/// No real video is longer than this. A mistake in a script (a text for a million hours) must not become a file.
const LONGEST_VIDEO: f64 = 6.0 * 3600.0;
/// Temporary sound files of an export, per second of video, with room to spare.
const TEMP_BYTES_PER_SECOND: f64 = 600_000.0;

/// Most changes Claude may save in one hour. One script is limited too, but a loop of scripts would fill the
/// project and make every later call slow.
pub const MOST_CHANGES_PER_HOUR: usize = 6000;

/// Refuses a script whose changes would take the hour over the limit. Nothing has been committed yet.
fn check_change_budget(claude: &Claude, new: usize) -> Result<(), Refused> {
    let now = seconds_now();
    let mut recent = lock(&claude.changes);
    recent.retain(|(t, _)| *t + 3600 > now);
    let used: usize = recent.iter().map(|(_, n)| n).sum();
    if used + new > MOST_CHANGES_PER_HOUR {
        let wait = recent
            .first()
            .map_or(0, |(t, _)| (*t + 3600).saturating_sub(now) / 60 + 1);
        return Err(refused(
            "too_many_changes_per_hour",
            format!(
                "{used} changes were saved in the last hour, and the limit is {MOST_CHANGES_PER_HOUR}. This script makes {new} more. Nothing was changed. Use fewer, larger changes (t.add with leave_out and pauses, one t.reframe for all clips), or wait about {wait} minutes."
            ),
        ));
    }
    Ok(())
}

/// Videos per hour and the disk, before anything is made.
fn check_limits(claude: &Claude, videos: usize, lengths: &[f64]) -> Result<(), Refused> {
    if let Some(long) = lengths.iter().copied().find(|l| *l > LONGEST_VIDEO) {
        return Err(refused(
            "video_too_long",
            format!(
                "The edit is {:.0} hours long. No video is made longer than {:.0} hours. Look at t.check(): something is placed far too late or for far too long.",
                long / 3600.0,
                LONGEST_VIDEO / 3600.0
            ),
        ));
    }
    let settings = lock(&claude.settings).clone();
    let now = seconds_now();
    let mut recent = lock(&claude.exports);
    recent.retain(|t| *t + 3600 > now);
    if recent.len() + videos > settings.videos_per_hour as usize {
        let wait = recent
            .first()
            .map_or(0, |t| (*t + 3600).saturating_sub(now) / 60 + 1);
        return Err(refused(
            "video_limit",
            format!(
                "{} videos were made in the last hour, and the limit is {}. Nothing was changed. Wait about {wait} minutes, or ask the person to raise videos_per_hour in the Claude settings of the editor.",
                recent.len(),
                settings.videos_per_hour
            ),
        ));
    }
    let folder: PathBuf = claude.engine.open().desk.folder().to_path_buf();
    let needed = lengths.iter().sum::<f64>() * TEMP_BYTES_PER_SECOND;
    if let Ok(free) = fs4::available_space(&folder)
        && (free as f64) < settings.min_free_gb as f64 * 1e9 + needed
    {
        return Err(refused(
            "disk_low",
            format!(
                "The disk has only {:.1} GB free, and this video needs about {:.1} GB for its temporary files. No video is made. The person must free some space first.",
                free as f64 / 1e9,
                needed / 1e9 + settings.min_free_gb as f64
            ),
        ));
    }
    Ok(())
}

/// Pictures and videos start only now, from the project as it is saved.
fn after_saved(
    claude: &Claude,
    who: &Who,
    open: &editor_engine::Open,
    posts: &[Post],
    began: Instant,
    report: &mut Report,
    ids: &mut std::vec::IntoIter<String>,
) -> (String, Vec<Vec<u8>>) {
    let mut text = String::new();
    let mut pictures = Vec::new();
    let shots: Vec<editor_media::Shot> = posts
        .iter()
        .flat_map(|p| match p {
            Post::Look { shots } => shots.clone(),
            _ => Vec::new(),
        })
        .map(|s| match s {
            WantedShot::File(media, at) => editor_media::Shot::File { media, at },
            WantedShot::Edit(timeline, at) => editor_media::Shot::Edit { timeline, at },
        })
        .collect();
    if !shots.is_empty() {
        let grid = posts.iter().any(|p| matches!(p, Post::Grid));
        match open.media.sheet_with_grid(&shots, 960, grid) {
            Ok(jpeg) => pictures.push(jpeg),
            Err(problem) => text.push_str(&format!(
                "\npictures: {}",
                crate::host::short(&crate::clean::for_claude(&problem.code, &problem.message))
            )),
        }
    }
    for post in posts {
        match post {
            Post::Export {
                timeline,
                name,
                size,
                upscale,
            } => {
                let length = open
                    .desk
                    .now()
                    .project
                    .timeline(*timeline)
                    .map_or(0.0, |t| lay_out(t).length.seconds(t.rate));
                let order = ExportOrder {
                    timelines: vec![*timeline],
                    name: name.clone(),
                    folder: open
                        .desk
                        .folder()
                        .join("exports")
                        .to_string_lossy()
                        .to_string(),
                    size: *size,
                    without_missing: false,
                    stretch: None,
                    upscale: *upscale,
                };
                // The id that the permit gave to this video, matched by place, never by its name.
                let jobs: Vec<String> = ids.next().into_iter().collect();
                match open.media.export(&order) {
                    Ok(job) => {
                        lock(&claude.exports).push(seconds_now());
                        lock(&claude.started_jobs).push(job);
                        report.videos += 1;
                        report.seconds_exported += length;
                        text.push_str(&follow_job(open, job, began, &jobs, who));
                    }
                    Err(problem) => {
                        if let Some(permit) = &who.permit
                            && !jobs.is_empty()
                        {
                            permit.done(&jobs, false);
                        }
                        text.push_str(&format!(
                            "\nThe video \"{name}\" was not started: {}\nThe edit itself is saved.",
                            crate::host::short(&problem.message)
                        ));
                    }
                }
            }
            Post::Wait { job } => text.push_str(&follow_job(open, JobId(*job), began, &[], who)),
            Post::Stop { job } => text.push_str(&stop_job(claude, open, JobId(*job))),
            Post::Show { timeline, slice } => {
                text.push_str(&crate::slices::show(claude, open, *timeline, *slice, began))
            }
            Post::Reel { timeline, slice } => {
                text.push_str(&crate::reel::show(claude, open, *timeline, *slice))
            }
            Post::Kept => open.desk.keep_all(),
            Post::Look { .. } | Post::Grid => {}
        }
    }
    (text, pictures)
}

fn follow_job(
    open: &editor_engine::Open,
    job: JobId,
    began: Instant,
    ids: &[String],
    who: &Who,
) -> String {
    let left = ANSWER_WITHIN.saturating_sub(began.elapsed());
    let finished = open.media.wait_for_job(job, left);
    let tell = |made: bool| {
        if let Some(permit) = &who.permit
            && !ids.is_empty()
        {
            permit.done(ids, made);
        }
    };
    match finished.map(|j| j.state) {
        Some(JobState::Done { file, length }) => {
            tell(true);
            format!(
                "\nj{} finished: {} {}",
                job.0,
                file_name(file),
                length
                    .map(|l| format!("({:.0}s)", l.seconds()))
                    .unwrap_or_default()
            )
        }
        Some(JobState::Failed { message }) if message.to_lowercase().contains("cancel") => {
            tell(false);
            format!("\nj{} Cancelled.", job.0)
        }
        Some(JobState::Failed { message }) => {
            tell(false);
            format!("\nj{} failed: {}", job.0, crate::host::short(&message))
        }
        Some(JobState::Cancelled) => {
            tell(false);
            format!("\nj{} Cancelled.", job.0)
        }
        // Still going: it goes on, and a later script can wait for it.
        _ => {
            // Whoever pays for it must still hear how it ends.
            if let Some(permit) = who.permit.clone().filter(|_| !ids.is_empty()) {
                let (media, ids) = (open.media.clone(), ids.to_vec());
                std::thread::spawn(move || {
                    let made = matches!(
                        media
                            .wait_for_job(job, Duration::from_secs(35 * 60))
                            .map(|j| j.state),
                        Some(JobState::Done { .. })
                    );
                    permit.done(&ids, made);
                });
            }
            let percent = open
                .media
                .jobs()
                .iter()
                .find(|j| j.id == job)
                .map_or(0, |j| j.percent);
            let left = open
                .media
                .jobs()
                .iter()
                .find(|j| j.id == job)
                .map_or(String::new(), |j| crate::host::left_text(j.seconds_left));
            format!(
                "\nj{} is still running, {percent}%{left}. It goes on. Call wait_for(\"j{}\") again in a later script.",
                job.0, job.0
            )
        }
    }
}

/// What `stop("j1")` does. Only a video that Claude itself started is stopped; the person's own are theirs.
pub(crate) fn stop_words(job: u32, mine: bool, state: Option<&JobState>) -> Option<String> {
    match state {
        None => Some(format!("There is no video j{job}. jobs() lists them.")),
        Some(JobState::Done { .. } | JobState::Failed { .. } | JobState::Cancelled) => {
            Some(format!("j{job} is already over: nothing to stop. jobs() says how it ended."))
        }
        Some(_) if !mine => Some(format!(
            "j{job} was not started by you, so you cannot stop it. The person can stop it in the editor."
        )),
        Some(_) => None,
    }
}

fn stop_job(claude: &Claude, open: &editor_engine::Open, job: JobId) -> String {
    let state = open
        .media
        .jobs()
        .into_iter()
        .find(|j| j.id == job)
        .map(|j| j.state);
    let mine = lock(&claude.started_jobs).contains(&job);
    if let Some(sentence) = stop_words(job.0, mine, state.as_ref()) {
        return format!("\n{sentence}");
    }
    open.media.cancel(job);
    match open.media.wait_for_job(job, Duration::from_secs(5)) {
        Some(_) => format!("\nj{} stopped: Cancelled.", job.0),
        None => format!("\nj{} is being stopped. jobs() says when it is Cancelled.", job.0),
    }
}

/// `search` goes through the same gate as scripts, because what it says (names of files) is the person's.
pub fn search_as(claude: &Claude, who: &Who, query: &str) -> Result<String, Refused> {
    claude.admit(who, ADMIT_WAIT)?;
    Ok(crate::help::search(query))
}

/// Claude is told the name of a finished video, never where it is kept.
pub(crate) fn file_name(file: Option<String>) -> String {
    let file = file.unwrap_or_default();
    std::path::Path::new(&file)
        .file_name()
        .map_or(file.clone(), |n| n.to_string_lossy().to_string())
}

/// The same note many times ("No pauses were shortened." for each moment) is one note with a count.
fn once_each(notes: &[String]) -> Vec<String> {
    let mut counted: Vec<(&String, usize)> = Vec::new();
    for note in notes {
        match counted.iter_mut().find(|c| c.0 == note) {
            Some(c) => c.1 += 1,
            None => counted.push((note, 1)),
        }
    }
    counted
        .into_iter()
        .map(|(note, n)| {
            if n > 1 {
                format!("{note} (x{n})")
            } else {
                note.clone()
            }
        })
        .collect()
}
