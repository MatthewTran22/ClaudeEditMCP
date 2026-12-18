//! What a script sees and changes while it runs: a draft of the project, and the functions that read it.
//! Editing functions are in `edits.rs`. Nothing here holds the desk lock: the draft is a private copy.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use editor_core::apply::By;
use editor_core::words::{ShownWord, clock, ends_sentence, plain, read_clock, shown_words};
use editor_core::{ClipId, ItemId};
use editor_core::{
    Command, Frames, Made, Media, MediaId, MediaKind, Refused, Speech, Ticks, Timeline, TimelineId,
    apply, refused,
};
use editor_desk::{Draft, add, seconds_now};
use editor_engine::{Engine, Open};
use editor_messages::WordsStatus;
use serde_json::{Value, json};

pub type Res<T> = Result<T, Refused>;

pub fn bad(message: impl Into<String>) -> Refused {
    refused("bad_input", message)
}

/// Slow work that starts only after the step is saved.
#[derive(Clone, Debug)]
pub enum Post {
    Export {
        timeline: TimelineId,
        name: String,
        /// 1080p on the short side, unless the person asked for the recording's own size.
        size: editor_messages::ExportSize,
        upscale: bool,
    },
    /// The pictures of this script's looks are drawn with a grid: a line at every tenth, labelled 0.1 to 0.9.
    Grid,
    /// Moments to look at, as one sheet of small pictures.
    Look { shots: Vec<Shot> },
    /// Put a slice (or the whole edit) in front of the person, and wait until it can be played.
    Show {
        timeline: TimelineId,
        slice: Option<editor_core::SliceId>,
    },
    /// Open the reel in the app at the start of this stretch. No preview: the page plays the timeline.
    Reel {
        timeline: TimelineId,
        slice: editor_core::SliceId,
    },
    /// Wait until a job named by an earlier script is over.
    Wait { job: u32 },
    /// Stop a video that is being made.
    Stop { job: u32 },
    /// The person said good: what Claude did so far is theirs, as after "Keep all", so its marks go and
    /// only what comes next is marked (REEL.md).
    Kept,
}

#[derive(Clone, Copy, Debug)]
pub enum Shot {
    File(MediaId, Ticks),
    Edit(TimelineId, Frames),
}

/// A phrase found in a file.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    /// When its first word starts and its last word ends, as heard.
    pub from: Ticks,
    pub to: Ticks,
    pub first: editor_core::WordKey,
    pub last: editor_core::WordKey,
}

pub struct Session {
    pub engine: Arc<Engine>,
    pub open: Open,
    pub draft: Draft,
    pub by: By,
    pub made: Made,
    /// Name of each command applied, for the receipt.
    pub commands: Vec<String>,
    pub words: HashMap<MediaId, Rc<Vec<ShownWord>>>,
    pub seconds_read: f64,
    pub seconds_changed: f64,
    pub post: Vec<Post>,
    /// Set when words are needed that are not written down yet: (file, from, to). The door waits for them.
    pub waiting: Option<(MediaId, Ticks, Ticks)>,
    pub title: String,
    /// What the script wrote with `log`.
    pub log: Vec<String>,
    /// The script called `undo()`: the door takes back Claude's last step once it ends.
    pub undo_wanted: bool,
    /// What was read with `words` in this project, before and during this script.
    pub reads: crate::store::Reads,
    /// `reads` has grown: the door writes it down.
    pub reads_grew: bool,
    /// The clip a script last added or trimmed: a phrase said twice is taken nearest to it.
    pub working: Option<ClipId>,
}

/// One script may not make more changes than this, or more edits. A loop that never stops would fill the
/// history and the project.
pub const MOST_CHANGES: usize = 2000;
pub const MOST_NEW_EDITS: usize = 20;
/// No number given to a command is more than this: seconds, percent or parts of a frame. A day is 86 400.
const MOST_NUMBER: f64 = 100_000.0;

impl Session {
    pub fn new(engine: &Arc<Engine>, draft: Draft) -> Session {
        let by = By {
            time: seconds_now(),
            ..By::CLAUDE
        };
        Session {
            engine: engine.clone(),
            open: engine.open(),
            draft,
            by,
            made: Made::default(),
            commands: Vec::new(),
            words: HashMap::new(),
            seconds_read: 0.0,
            seconds_changed: 0.0,
            post: Vec::new(),
            waiting: None,
            title: String::new(),
            log: Vec::new(),
            undo_wanted: false,
            reads: crate::store::read_reads(engine.open().desk.folder()),
            reads_grew: false,
            working: None,
        }
    }

    /// True once the script has changed anything.
    pub fn changed(&self) -> bool {
        !self.commands.is_empty()
    }

    pub fn apply(&mut self, command: Command) -> Res<Made> {
        if self.undo_wanted {
            return Err(bad(
                "undo() takes back the last step, so it must be a script of its own. Run the changes in another script.",
            ));
        }
        if self.commands.len() >= MOST_CHANGES {
            return Err(refused(
                "too_many_changes",
                format!(
                    "One script may make at most {MOST_CHANGES} changes. Do the rest in another script, or fewer, larger ones."
                ),
            ));
        }
        if matches!(command, Command::NewTimeline { .. })
            && self.commands.iter().filter(|c| *c == "NewTimeline").count() >= MOST_NEW_EDITS
        {
            return Err(refused(
                "too_many_edits",
                format!(
                    "One script may make at most {MOST_NEW_EDITS} new edits. Use timeline(\"name\") with the same name to go on with one."
                ),
            ));
        }
        let name = format!("{command:?}");
        self.commands
            .push(name.split([' ', '{', '(']).next().unwrap_or("").to_string());
        let made = apply(
            &mut self.draft.project,
            &self.draft.library,
            self.by,
            &command,
        )?;
        add(&mut self.made, made.clone());
        Ok(made)
    }

    /// The function a script calls. `args` are the arguments as JSON.
    ///
    /// A command that refuses leaves the draft as it was before it, even if it had already changed part of
    /// it: a script may catch the refusal and go on, and then the half change would be saved with the step.
    pub fn call(&mut self, name: &str, args: &[Value]) -> Res<Value> {
        let before = (
            self.draft.project.clone(),
            self.made.clone(),
            self.commands.len(),
            self.post.len(),
            self.seconds_changed,
        );
        let answer = self.call_inner(name, args);
        if answer.is_err() {
            let (project, made, commands, post, seconds_changed) = before;
            self.draft.project = project;
            self.made = made;
            self.commands.truncate(commands);
            self.post.truncate(post);
            self.seconds_changed = seconds_changed;
        }
        answer
    }

    fn call_inner(&mut self, name: &str, args: &[Value]) -> Res<Value> {
        let arg = |n: usize| args.get(n).unwrap_or(&Value::Null);
        too_big(name, args)?;
        // undo() takes effect when the script ends: what is read after it would be from before it.
        if self.undo_wanted
            && (matches!(name, "project" | "history" | "look")
                || matches!(name, "t.check" | "t.clips" | "t.items" | "t.look" | "t.show" | "t.slices"))
        {
            return Err(bad(
                "undo() takes back the last step when this script ends, so what is read after it is still from before it. Read in the next script.",
            ));
        }
        // look(.., {grid:true}): the pictures get a 10 x 10 grid, so a box can be read off one of them.
        if matches!(name, "look" | "t.look")
            && args.iter().any(|a| a.get("grid").and_then(Value::as_bool) == Some(true))
            && !self.post.iter().any(|p| matches!(p, Post::Grid))
        {
            self.post.push(Post::Grid);
        }
        match name {
            "project" => Ok(self.project_text()),
            "outline" => self.outline(media_id(arg(0))?, arg(1)),
            "words" => self.words_text(media_id(arg(0))?, arg(1), arg(2), arg(3)),
            "loud" => self.loud(media_id(arg(0))?, arg(1), arg(2), arg(3)),
            "skim" => self.skim(media_id(arg(0))?, arg(1), arg(2)),
            "character" => self.character_make(arg(0)),
            "characters" => Ok(self.characters_text()),
            "remove_character" => self.character_remove(arg(0), arg(1)),
            "remove_edit" => {
                // The bin, as for the person: it can be brought back with restore("t7").
                let mut gone = Vec::new();
                for id in match arg(0) {
                    Value::Array(list) => list.clone(),
                    one => vec![one.clone()],
                } {
                    let timeline = timeline_id(&id)?;
                    self.apply(Command::DeleteTimeline { timeline })?;
                    gone.push(format!("t{}", timeline.0));
                }
                let restore: Vec<String> = gone.iter().map(|t| format!("restore(\"{t}\")")).collect();
                Ok(json!(format!(
                    "{} moved to the bin. Nothing is deleted for good: {} brings it back, and so can the person.",
                    gone.join(", "),
                    restore.join(" or ")
                )))
            }
            "stop" => {
                let job = id_number(arg(0), 'j')?;
                self.post.push(Post::Stop { job });
                Ok(json!(format!("j{job} is stopped after this script is saved.")))
            }
            "find" => self.find_text(media_id(arg(0))?, arg(1), arg(2)),
            "guide" => crate::help::guide(arg(0)),
            "sounds" => Ok(self.sounds(arg(0))),
            "history" => Ok(self.history()),
            "jobs" => Ok(self.jobs()),
            "wait_for" => {
                self.post.push(Post::Wait {
                    job: id_number(arg(0), 'j')?,
                });
                Ok(Value::Null)
            }
            "look" => self.look(arg(0), arg(1)),
            "person_asked" => {
                self.by.person_asked = arg(0).as_bool().unwrap_or(true);
                Ok(Value::Null)
            }
            "restore" => {
                // Edits come back from the bin; a clip that was removed comes back to its edit.
                if arg(0).as_str().is_some_and(|s| s.starts_with('c')) {
                    self.apply(Command::BringBack {
                        clips: vec![clip_id(arg(0))?],
                    })?;
                    return Ok(json!("clip brought back"));
                }
                self.apply(Command::RestoreTimeline {
                    timeline: timeline_id(arg(0))?,
                })?;
                Ok(json!("brought back from the bin"))
            }
            "undo" => {
                if self.changed() {
                    return Err(bad(
                        "undo() takes back the last step, so it must be a script of its own: it cannot come after changes.",
                    ));
                }
                self.undo_wanted = true;
                Ok(json!(
                    "Your last step is taken back when the script ends, if it was yours."
                ))
            }
            "fix_words" => self.fix_words(media_id(arg(0))?, arg(1), arg(2)),
            "timeline" => self.timeline_open(arg(0), arg(1)),
            "log" => {
                self.log.push(arg(0).as_str().unwrap_or("").to_string());
                Ok(Value::Null)
            }
            "set_title" => {
                self.title = arg(0).as_str().unwrap_or("").chars().take(60).collect();
                Ok(Value::Null)
            }
            _ => match name.strip_prefix("t.") {
                Some(method) => self.timeline_call(method, timeline_id(arg(0))?, &args[1..]),
                None => Err(refused(
                    "no_such_command",
                    format!("There is no command {name}. Use search to find the right one."),
                )),
            },
        }
    }

    // ---- Looking things up ----

    pub fn media(&self, id: MediaId) -> Res<&Media> {
        self.draft.project.media(id).ok_or_else(|| {
            refused(
                "no_such_media",
                format!("There is no file m{}. project() lists them.", id.0),
            )
        })
    }

    pub fn timeline(&self, id: TimelineId) -> Res<Arc<Timeline>> {
        self.draft
            .project
            .timeline(id)
            .cloned()
            .ok_or_else(|| refused("no_such_timeline", format!("There is no edit t{}.", id.0)))
    }

    pub fn speech(&self, id: MediaId) -> Option<Arc<Speech>> {
        self.draft.library.speech.get(&id).cloned()
    }

    /// Whether the words of a stretch are written down. If not, says what the door must wait for.
    pub fn need_words(&mut self, id: MediaId, from: Ticks, to: Ticks) -> Res<()> {
        let media = self.media(id)?;
        if !media.kind.has_sound() {
            return Ok(());
        }
        let length = media.kind.length().unwrap_or(to);
        let to = to.min(length);
        let name = media.name.clone();
        let covered = self
            .speech(id)
            .is_some_and(|s| s.finished || covers(&s, from, to));
        if covered {
            return Ok(());
        }
        // Whisper gave up: waiting is pointless, so say so instead of "try again in a minute".
        if let Some(message) = self.words_failure(id) {
            return Err(refused(
                "words_failed",
                format!(
                    "The words of {name} could not be written down: {message} Ask the person to look at the file in the editor. Cuts by time still work."
                ),
            ));
        }
        // Exactly this stretch is asked for, and it goes on being made if this call ends first.
        let media_room = self.engine.open().media.clone();
        let _ = media_room.ask_words(id, Some(from), Some(to), false);
        let (percent, left) = media_room.words_progress(id, from, to);
        let left = match left {
            Some(s) if s >= 60 => format!(", about {} min left", s.div_ceil(60)),
            Some(s) => format!(", about {s} s left"),
            None => String::new(),
        };
        self.waiting = Some((id, from, to));
        Err(refused(
            "words_not_ready",
            format!(
                "Getting the words of {name} for {} to {}: {percent}%{left}. It carries on by itself. Call again.",
                clock(from),
                clock(to)
            ),
        ))
    }

    /// Which stretches of a file have words, and how to get the rest. Empty when all are there.
    pub fn words_note(&self, id: MediaId) -> String {
        let Ok(media) = self.media(id) else {
            return String::new();
        };
        if !media.kind.has_sound() {
            return String::new();
        }
        let length = media.kind.length().unwrap_or(Ticks::ZERO);
        match self.speech(id) {
            Some(s) if s.finished => String::new(),
            Some(s) if !s.heard.is_empty() => format!(
                "Words are made for {} of {}. The rest has no words yet: ask for a stretch with words(m, from, to), then try again.",
                s.heard_stretches()
                    .iter()
                    .map(|h| format!("{} to {}", clock(h.from), clock(h.to)))
                    .collect::<Vec<_>>()
                    .join(", "),
                clock(length)
            ),
            _ => "No words are made for this file yet: ask for a stretch with words(m, from, to), then try again.".to_string(),
        }
    }

    /// What the media part says went wrong with the words of a file, without any file path.
    fn words_failure(&self, id: MediaId) -> Option<String> {
        // Words that are all there stay good, even if a later try to listen again failed.
        if self.speech(id).is_some_and(|s| s.finished) {
            return None;
        }
        let statuses = self.engine.open().media.statuses();
        statuses
            .into_iter()
            .find(|s| s.id == id)
            .and_then(|s| match s.words {
                WordsStatus::Failed { message } => Some(without_paths(&message)),
                _ => None,
            })
    }

    /// Every word of a file with spelling fixes, made once.
    pub fn all_words(&mut self, id: MediaId) -> Res<Rc<Vec<ShownWord>>> {
        if let Some(known) = self.words.get(&id) {
            return Ok(known.clone());
        }
        let media = self.media(id)?;
        let end = media.kind.length().unwrap_or(Ticks::ZERO);
        let list = match self.speech(id) {
            Some(speech) => shown_words(media, &speech, Ticks::ZERO, Ticks(i64::MAX / 2)),
            None => Vec::new(),
        };
        let list = Rc::new(list);
        let _ = end;
        self.words.insert(id, list.clone());
        Ok(list)
    }

    /// Where a phrase is said in a file: the words it starts and ends with, and when they are heard.
    pub fn find_hits(&mut self, id: MediaId, phrase: &str) -> Res<Vec<Hit>> {
        let words = self.all_words(id)?;
        let wanted: String = phrase.split_whitespace().map(plain).collect();
        if wanted.is_empty() {
            return Err(bad("Give some words to look for."));
        }
        Ok(said_runs(&words, &wanted)
            .into_iter()
            .map(|(a, b)| Hit {
                from: words[a].start,
                to: words[b].end,
                first: words[a].key,
                last: words[b].key,
            })
            .collect())
    }

    /// The same, as times only.
    pub fn find_phrase(&mut self, id: MediaId, phrase: &str) -> Res<Vec<(Ticks, Ticks)>> {
        Ok(self
            .find_hits(id, phrase)?
            .into_iter()
            .map(|h| (h.from, h.to))
            .collect())
    }

    // ---- What Claude asks to read ----

    fn project_text(&self) -> Value {
        let project = &self.draft.project;
        let window = if self.engine.is_seen() {
            "open"
        } else {
            "closed (working from the tray)"
        };
        // The app's own sounds are not the person's files: they are named in sounds(), and used by name.
        let files: Vec<String> = project
            .media
            .iter()
            .filter(|m| !self.is_library_sound(m))
            .map(|m| self.media_line(m))
            .collect();
        let the_one = self.the_edit();
        let edits: Vec<String> = project
            .timelines
            .iter()
            .filter(|t| Some(t.id) == the_one)
            .flat_map(|t| [Some(timeline_line(t)), crate::reel::reel_line(t)])
            .flatten()
            .collect();
        let older: Vec<String> = project
            .timelines
            .iter()
            .filter(|t| Some(t.id) != the_one)
            .map(|t| format!("t{} \"{}\"", t.id.0, t.name))
            .collect();
        let mut out = vec![format!("window: {window}")];
        if files.is_empty() {
            out.push("files: none yet. Ask the person to add videos, pictures or sounds in the editor: drag them in, or use Add files, or paste. You cannot add files yourself.".into());
        } else {
            out.push("files:".into());
            out.extend(files);
        }
        out.push("the edit (the project has one):".into());
        out.extend(edits);
        if !older.is_empty() {
            out.push(format!(
                "older edits, in the bin or to be binned (remove_edit moves one to the bin; nothing else works on them): {}",
                older.join(", ")
            ));
        }
        out.push("open it: const t = timeline(). A name is only for the first call of a new project, when it names the edit.".to_string());
        out.extend(self.slices_in_project());
        out.extend(self.watching_line());
        out.extend(self.next_line());
        json!(out)
    }

    /// One of the app's own sounds, which a script put in the project by name.
    fn is_library_sound(&self, m: &Media) -> bool {
        // The same file as well as the same fingerprint: the fingerprint can differ if the file was relinked.
        self.draft
            .library
            .sounds
            .iter()
            .any(|s| s.media.fingerprint == m.fingerprint || s.media.path == m.path)
    }

    fn media_line(&self, m: &Media) -> String {
        let kind = match &m.kind {
            MediaKind::Video {
                length,
                width,
                height,
                has_sound,
                ..
            } => format!(
                "video {} {width}x{height}{}",
                clock(*length),
                if *has_sound { "" } else { " no sound" }
            ),
            MediaKind::Image { width, height } => format!("picture {width}x{height}"),
            MediaKind::Loop { length, .. } => format!("gif {}", clock(*length)),
            MediaKind::Sound { length } => format!("sound {}", clock(*length)),
        };
        // The app's own sound effects have no speech, and Whisper does not listen to them.
        let library_sound = self.is_library_sound(m);
        let words = match (m.kind.has_sound() && !library_sound, self.speech(m.id)) {
            (false, _) => String::new(),
            (true, _) if self.words_failure(m.id).is_some() => format!(
                ", words: FAILED. {}",
                self.words_failure(m.id).unwrap_or_default()
            ),
            (true, None) => ", words: not made yet (words(m, from, to) makes the words of a stretch)".to_string(),
            (true, Some(s)) if s.finished => format!(", words: {}", s.words.len()),
            (true, Some(s)) if s.heard.is_empty() => ", words: not made yet (words(m, from, to) makes the words of a stretch)".to_string(),
            (true, Some(s)) => format!(
                ", words: {} of {} (the rest: words(m, from, to))",
                s.heard_stretches()
                    .iter()
                    .map(|h| format!("{}-{}", clock(h.from), clock(h.to)))
                    .collect::<Vec<_>>()
                    .join(", "),
                clock(m.kind.length().unwrap_or(Ticks::ZERO))
            ),
        };
        let missing = if self.is_missing(m.id) {
            ", MISSING or changed since it was added: the person must find it again in the editor before an export that uses it"
        } else {
            ""
        };
        format!("m{} {} | {kind}{words}{missing}", m.id.0, m.name)
    }

    /// Plain words for a file that is gone or changed, with no folder in them.
    pub(crate) fn missing_message(&self, id: MediaId) -> Refused {
        let name = self
            .media(id)
            .map_or_else(|_| format!("m{}", id.0), |m| m.name.clone());
        refused(
            "file_missing",
            format!(
                "{name} (m{}) is MISSING or changed since it was added. The person must find it again in the editor first.",
                id.0
            ),
        )
    }

    /// The file is gone, or is not the one that was added any more.
    pub(crate) fn is_missing(&self, id: MediaId) -> bool {
        self.engine
            .open()
            .media
            .statuses()
            .iter()
            .any(|s| s.id == id && s.missing)
    }

    /// One line for every stretch of the file: how much is said, and how it starts.
    fn outline(&mut self, id: MediaId, opts: &Value) -> Res<Value> {
        let media = self.media(id)?.clone();
        let length = media
            .kind
            .length()
            .ok_or_else(|| bad(format!("{} is a picture: it has no words.", media.name)))?;
        let story = opts.get("story").and_then(Value::as_bool) == Some(true);
        let step = opts
            .get("step")
            .and_then(Value::as_f64)
            .unwrap_or(if story { crate::story::STORY_STEP } else { 120.0 })
            .max(20.0);
        // Asking for the story is the request for the words of the whole recording (and says the wait).
        if story && self.words_failure(id).is_none() {
            self.need_words(id, Ticks::ZERO, length)?;
        }
        let words = self.all_words(id)?;
        let heard = self.speech(id).map_or(0.0, |s| heard_seconds(&s));
        if let Some(message) = self.words_failure(id) {
            return Ok(json!([format!(
                "The words of {} could not be written down: {message} Cuts by time still work.",
                media.name
            )]));
        }
        if story {
            self.seconds_read += length.seconds();
            return Ok(json!(crate::story::outline_lines(&words, length.seconds(), step)));
        }
        let mut lines = Vec::new();
        let mut from = 0.0;
        while from < length.seconds() {
            let to = from + step;
            let a = words.partition_point(|w| w.start.seconds() < from);
            let b = words.partition_point(|w| w.start.seconds() < to);
            let part = &words[a..b];
            // Laughter and shouting are the best clue to a good moment that we have without hearing it.
            let fun = part.iter().filter(|w| is_fun(&w.text)).count();
            let start: Vec<&str> = part.iter().take(9).map(|w| w.text.as_str()).collect();
            lines.push(format!(
                "{} | {} words{} | {}",
                clock(Ticks::from_seconds(from)),
                part.len(),
                if fun > 2 {
                    format!(", fun {fun}")
                } else {
                    String::new()
                },
                start.join(" ")
            ));
            from = to;
        }
        self.seconds_read += length.seconds();
        if heard + 1.0 < length.seconds() {
            lines.push(format!(
                "(only {}% of the words are written down so far)",
                (heard / length.seconds() * 100.0) as u32
            ));
        }
        Ok(json!(lines))
    }

    /// `loud(m, from, to, {most})`: the loudest moments of a stretch, to a tenth of a second.
    fn loud(&mut self, id: MediaId, from: &Value, to: &Value, opts: &Value) -> Res<Value> {
        let (from, to) = (ticks(from)?, ticks(to)?);
        if to <= from {
            return Err(bad("loud(m, from, to): `to` must be after `from`."));
        }
        if (to - from).seconds() > crate::story::MOST_SKIM {
            return Err(refused("too_much", "Look for loud moments in at most 3 hours at a time."));
        }
        let most = opts.get("most").and_then(Value::as_u64).unwrap_or(8).clamp(1, 30) as usize;
        self.need_words(id, from, to)?;
        let speech = self
            .speech(id)
            .ok_or_else(|| bad("No words are made for this file yet."))?;
        if speech.loudness.is_empty() {
            return Err(bad(
                "No loudness is known for this file. Use words(m, from, to) and find(): a yell often has !, or the same word twice.",
            ));
        }
        let words = self.all_words(id)?;
        let found = crate::loud::peaks(&speech.loudness, from.seconds(), to.seconds(), most);
        self.seconds_read += (to - from).seconds() / 10.0;
        if found.is_empty() {
            return Ok(json!(
                "No moment is clearly louder than the rest of this stretch. A push or a hit then lands on the words: words(m, from, to)."
            ));
        }
        let usual = found[0].usual;
        let mut lines = vec![format!(
            "usual level {usual} (0 to 100). The {} loudest moments, at least 3 s apart, to a tenth of a second (a hit lands on the time, a little before the words):",
            found.len()
        )];
        lines.extend(found.iter().map(|p| crate::loud::line(p, &words)));
        Ok(json!(lines.join("\n")))
    }

    /// Every word of a short stretch with its time to a tenth of a second and its level.
    fn each_word(&mut self, id: MediaId, from: Ticks, to: Ticks) -> Res<Value> {
        if (to - from).seconds() > 120.0 {
            return Err(refused(
                "too_much",
                "each_word is for a short stretch, at most 2 minutes: words(m, from, to, {each_word:true}). loud(m, from, to) finds the loud moments of a longer one.",
            ));
        }
        self.need_words(id, from, to)?;
        let speech = self.speech(id);
        let words = self.all_words(id)?;
        let a = words.partition_point(|w| w.start < from);
        let b = words.partition_point(|w| w.start < to);
        let level = |w: &ShownWord| -> Option<u32> {
            let loud = &speech.as_ref()?.loudness;
            let (x, y) = ((w.start.seconds() * 100.0) as usize, (w.end.seconds() * 100.0) as usize);
            let part = loud.get(x..y.min(loud.len()))?;
            (!part.is_empty()).then(|| part.iter().map(|l| u32::from(*l)).sum::<u32>() / part.len() as u32)
        };
        let lines: Vec<String> = words[a..b]
            .iter()
            .take(400)
            .map(|w| match level(w) {
                Some(l) => format!("{} {} ({l})", crate::loud::precise(w.start.seconds()), w.text),
                None => format!("{} {}", crate::loud::precise(w.start.seconds()), w.text),
            })
            .collect();
        Ok(json!(lines.join("\n")))
    }

    fn words_text(&mut self, id: MediaId, from: &Value, to: &Value, opts: &Value) -> Res<Value> {
        let (from, to) = (ticks(from)?, ticks(to)?);
        if to <= from {
            return Err(bad("words(m, from, to): `to` must be after `from`."));
        }
        if opts.get("each_word").and_then(Value::as_bool) == Some(true) {
            return self.each_word(id, from, to);
        }
        if (to - from).seconds() > 2400.0 {
            return Err(refused(
                "too_much",
                "Read at most 40 minutes of words at a time. Use outline(m) to choose where.",
            ));
        }
        self.need_words(id, from, to)?;
        let length = self.media(id)?.kind.length().unwrap_or(to);
        crate::store::add_read(
            &mut self.reads,
            id.0,
            from.seconds(),
            to.min(length).seconds(),
        );
        self.reads_grew = true;
        let words = self.all_words(id)?;
        let a = words.partition_point(|w| w.start < from);
        let b = words.partition_point(|w| w.start < to);
        self.seconds_read += (to - from).seconds();
        let mut lines: Vec<String> = Vec::new();
        let mut line = String::new();
        let mut count = 0;
        for (n, w) in words[a..b].iter().enumerate() {
            let gap = n > 0 && (w.start - words[a + n - 1].end).seconds() > 1.5;
            if gap && !line.is_empty() {
                lines.push(line.trim_end().to_string());
                line.clear();
                count = 0;
            }
            if line.is_empty() {
                line = format!("[{}] ", clock(w.start));
            }
            line.push_str(&w.text);
            line.push(' ');
            count += 1;
            if ends_sentence(&w.text) || count >= 30 {
                lines.push(line.trim_end().to_string());
                line.clear();
                count = 0;
            }
        }
        if !line.is_empty() {
            lines.push(line.trim_end().to_string());
        }
        // One plain text, so that .replace and .includes work in a script.
        Ok(json!(lines.join("\n")))
    }

    /// One sentence a minute, for the parts of a long recording that the outline does not make clear.
    fn skim(&mut self, id: MediaId, from: &Value, to: &Value) -> Res<Value> {
        let (from, to) = (ticks(from)?, ticks(to)?);
        if to <= from {
            return Err(bad("skim(m, from, to): `to` must be after `from`."));
        }
        if (to - from).seconds() > crate::story::MOST_SKIM {
            return Err(refused(
                "too_much",
                "Skim at most 3 hours at a time. Use outline(m, {story:true}) to choose where.",
            ));
        }
        self.need_words(id, from, to)?;
        let words = self.all_words(id)?;
        Ok(json!(crate::story::skim_text(&words, from, to)))
    }

    fn find_text(&mut self, id: MediaId, phrase: &Value, opts: &Value) -> Res<Value> {
        let phrase = phrase
            .as_str()
            .ok_or_else(|| bad("find(m, \"words\"): give the words as text."))?;
        // Only the words that exist are searched. Nothing is made for a search.
        let note = self.words_note(id);
        let mut found = self.find_phrase(id, phrase)?;
        if let Some(near) = opts.get("near") {
            let near = ticks(near)?;
            found.sort_by_key(|(from, _)| (from.0 - near.0).abs());
        }
        let most = opts.get("most").and_then(Value::as_u64).unwrap_or(8) as usize;
        let around = opts.get("around").and_then(Value::as_u64).unwrap_or(6) as usize;
        let words = self.all_words(id)?;
        let lines: Vec<String> = found
            .iter()
            .take(most)
            .map(|(from, _)| {
                let at = words.partition_point(|w| w.start < *from);
                let part: Vec<&str> = words
                    [at.saturating_sub(around)..(at + around * 2).min(words.len())]
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect();
                format!("{} | {}", clock(*from), part.join(" "))
            })
            .collect();
        Ok(if lines.is_empty() {
            json!(format!(
                "\"{phrase}\" is not said in the words that exist. {note}"
            ).trim_end().to_string())
        } else if note.is_empty() {
            json!(lines)
        } else {
            let mut lines = lines;
            lines.push(format!("Searched only the words that exist. {note}"));
            json!(lines)
        })
    }

    fn sounds(&self, query: &Value) -> Value {
        let words: Vec<String> = query
            .as_str()
            .unwrap_or("")
            .split_whitespace()
            .map(plain)
            .collect();
        let list = self.draft.library.sounds.iter();
        let fits = |s: &&editor_core::LibrarySound| {
            let text = plain(&format!("{} {}", s.name, s.good_for));
            words.iter().all(|w| text.contains(w.as_str()))
        };
        // A question gets the best twelve. No question lists the whole library, shortly: name and what it is for.
        let everything = words.is_empty();
        let found: Vec<String> = list
            .filter(fits)
            .take(if everything { 100 } else { 12 })
            .map(|s| {
                format!(
                    "{} | {} | hit at {:.1}s",
                    s.name,
                    s.good_for,
                    s.hit.seconds()
                )
            })
            .collect();
        if found.is_empty() {
            json!("No sound fits. Try one word, or sounds() for the whole library.")
        } else {
            json!(found)
        }
    }

    fn history(&self) -> Value {
        let history = self.open.desk.history();
        let lines: Vec<String> = history
            .steps
            .iter()
            .rev()
            .take(12)
            .map(|s| {
                let undone = if s.number > history.now {
                    " (undone)"
                } else {
                    ""
                };
                format!("s{} {:?} {}{undone}", s.number, s.by, s.title)
            })
            .collect();
        json!(lines)
    }

    fn jobs(&self) -> Value {
        let lines: Vec<String> = self.open.media.jobs().iter().map(job_line).collect();
        if lines.is_empty() {
            json!("No jobs.")
        } else {
            json!(lines)
        }
    }

    fn look(&mut self, what: &Value, times: &Value) -> Res<Value> {
        let times: Vec<&Value> = match times {
            Value::Array(list) => list.iter().collect(),
            Value::Null => Vec::new(),
            one => vec![one],
        };
        if times.is_empty() || times.len() > 12 {
            return Err(bad("look(m or t, [times]): between 1 and 12 moments."));
        }
        let id = what.as_str().unwrap_or("");
        if id.starts_with('m') {
            let media = media_id(what)?;
            if self.is_missing(media) {
                return Err(self.missing_message(media));
            }
        }
        for time in times {
            if id.starts_with('m') {
                let media = media_id(what)?;
                self.post.push(Post::Look {
                    shots: vec![Shot::File(media, ticks(time)?)],
                });
            } else {
                let t = self.timeline(timeline_id(what)?)?;
                let frame = Frames::from_seconds(ticks(time)?.seconds(), t.rate);
                self.post.push(Post::Look {
                    shots: vec![Shot::Edit(t.id, frame)],
                });
            }
        }
        self.seconds_read += 1.0;
        Ok(json!("Pictures follow the answer."))
    }

    fn fix_words(&mut self, media: MediaId, heard: &Value, text: &Value) -> Res<Value> {
        let (heard, text) = (heard.as_str().unwrap_or(""), text.as_str().unwrap_or(""));
        // Fixed where the words exist. Nothing is made for it.
        let note = self.words_note(media);
        let made = self.apply(Command::FixEverywhere {
            media,
            heard: heard.into(),
            text: text.into(),
        })?;
        self.words.remove(&media);
        let first = made.notes.first().cloned().unwrap_or_default();
        Ok(json!(if note.is_empty() {
            first
        } else {
            format!("{first} Fixed in the words that exist. {note}").trim().to_string()
        }))
    }

    // ---- Opening an edit ----

    /// The project's one edit: with several (an old project), the one that was added to last. The newest
    /// clip or thing is the sign of that, since ids only grow.
    pub fn the_edit(&self) -> Option<TimelineId> {
        self.draft
            .project
            .timelines
            .iter()
            .max_by_key(|t| {
                let newest = t
                    .main
                    .iter()
                    .map(|c| c.id.0)
                    .chain(t.items.iter().map(|i| i.id.0))
                    .max()
                    .unwrap_or(0);
                (newest, t.id.0)
            })
            .map(|t| t.id)
    }

    /// `timeline()` gives the project's one edit. A name is for making the first one only.
    fn timeline_open(&mut self, name: &Value, opts: &Value) -> Res<Value> {
        let name = name.as_str().unwrap_or("").trim().to_string();
        let lower = name.to_lowercase();
        let edit = self.the_edit();
        let named = |t: &Timeline| t.name.to_lowercase() == lower || format!("t{}", t.id.0) == lower;
        let current = edit.and_then(|id| self.draft.project.timeline(id).cloned());
        let id = match current {
            _ if name.is_empty() && edit.is_some() => edit.unwrap_or(TimelineId(0)),
            Some(t) if !name.is_empty() && named(&t) => t.id,
            Some(t) => {
                // An older edit of a project from before there was one edit: only the bin is open to it.
                if let Some(old) = self.draft.project.timelines.iter().find(|x| x.id != t.id && named(x)) {
                    return Err(bad(format!(
                        "t{} \"{}\" is an older edit of this project. The project has one edit, \"{}\": use timeline(). The older one can only be moved to the bin: remove_edit(\"t{}\").",
                        old.id.0, old.name, t.name, old.id.0
                    )));
                }
                let blank = t.main.is_empty()
                    && t.items.is_empty()
                    && t.slices.is_empty()
                    && t.raw.is_empty()
                    && t.story.is_none();
                if !blank {
                    return Err(bad(
                        "This project has one edit. Change it; the person goes back with undo. timeline() gives it.",
                    ));
                }
                // The empty edit every project starts with becomes the named one.
                self.apply(Command::RenameTimeline {
                    timeline: t.id,
                    name: name.clone(),
                })?;
                t.id
            }
            None => {
                let made = self.apply(Command::NewTimeline {
                    name: if name.is_empty() { "Edit".into() } else { name.clone() },
                    shape: None,
                })?;
                *made
                    .timelines
                    .first()
                    .ok_or_else(|| refused("not_made", "The edit was not made."))?
            }
        };
        self.change_timeline(id, opts)?;
        let t = self.timeline(id)?;
        Ok(json!({ "id": format!("t{}", id.0), "name": t.name }))
    }

    /// Shape, fit, volume and captions from the options of `timeline()` and `t.settings()`.
    pub fn change_timeline(&mut self, id: TimelineId, opts: &Value) -> Res<()> {
        let t = self.timeline(id)?;
        let mut change = editor_core::TimelineChange::default();
        if let Some(text) = opts.get("shape").and_then(Value::as_str) {
            let (shape, fit) = shape_from(text)?;
            change.shape = Some(shape);
            change.fit = fit;
        }
        if let Some(fit) = opts.get("fit").and_then(Value::as_str) {
            change.fit = Some(if fit == "whole" {
                editor_core::Fit::Whole
            } else {
                editor_core::Fit::Fill
            });
        }
        change.volume = opts
            .get("volume")
            .and_then(Value::as_u64)
            .map(|v| v.min(200) as u16);
        // `timeline(name, {captions: true})` and `t.captions({on, look, words, place})` say the same thing.
        let mut style = t.captions.clone();
        let mut styled = false;
        if let Some(on) = opts
            .get("captions")
            .or_else(|| opts.get("on"))
            .and_then(Value::as_bool)
        {
            style.on = on;
            styled = true;
        }
        if let Some(text) = opts.get("look").and_then(Value::as_str) {
            style.look = match text {
                "clean" => editor_core::CaptionLook::Clean,
                "bold" => editor_core::CaptionLook::Bold,
                "highlight" => editor_core::CaptionLook::HighlightWord,
                other => {
                    return Err(bad(format!(
                        "captions look \"{other}\" does not exist: use clean, bold or highlight."
                    )));
                }
            };
            styled = true;
        }
        if let Some(n) = opts.get("words").and_then(Value::as_u64) {
            style.words = n.clamp(1, 7) as u8;
            styled = true;
        }
        if let Some(text) = opts.get("place").and_then(Value::as_str) {
            style.place = match text {
                "low" => editor_core::CaptionPlace::Low,
                "middle" => editor_core::CaptionPlace::Middle,
                "high" => editor_core::CaptionPlace::High,
                other => {
                    return Err(bad(format!(
                        "captions place \"{other}\" does not exist: use low, middle or high."
                    )));
                }
            };
            styled = true;
        }
        if styled {
            change.captions = Some(style);
        }
        if change != editor_core::TimelineChange::default() {
            self.apply(Command::ChangeTimeline {
                timeline: id,
                to: change,
            })?;
        }
        Ok(())
    }
}

// ---- Reading what a script wrote ----

/// How long a job has left, in plain words.
pub fn left_text(seconds: Option<u32>) -> String {
    match seconds {
        Some(s) if s >= 60 => format!(", about {} min left", s.div_ceil(60)),
        Some(s) => format!(", about {s} s left"),
        None => String::new(),
    }
}

/// One line of `jobs()`. A stopped video says Cancelled, never Failed.
pub fn job_line(j: &editor_messages::Job) -> String {
    use editor_messages::JobState;
    match &j.state {
        JobState::Failed { message } if message.to_lowercase().contains("cancel") => {
            format!("j{} {} Cancelled", j.id.0, j.title)
        }
        JobState::Failed { message } => {
            format!("j{} {} {}% Failed: {}", j.id.0, j.title, j.percent, short(message))
        }
        // Plain words, and only the file's name: Claude is never told where it is kept.
        JobState::Done { file, length } => format!(
            "j{} {} done: {} ({:.0}s)",
            j.id.0,
            j.title,
            crate::door::file_name(file.clone()),
            length.map_or(0.0, |l| l.seconds())
        ),
        JobState::Waiting => format!("j{} {} waiting", j.id.0, j.title),
        JobState::Running => format!(
            "j{} {} still running, {}%{}; call wait_for(\"j{}\") again",
            j.id.0,
            j.title,
            j.percent,
            left_text(j.seconds_left),
            j.id.0
        ),
        JobState::Paused => format!("j{} {} paused at {}%", j.id.0, j.title, j.percent),
        JobState::Cancelled => format!("j{} {} Cancelled", j.id.0, j.title),
    }
}

pub fn timeline_line(t: &Timeline) -> String {
    let layout = editor_core::lay_out(t);
    format!(
        "t{} {} | {:?} | {} | {} clips, {} things",
        t.id.0,
        t.name,
        t.shape,
        clock(Ticks::from_seconds(layout.length.seconds(t.rate))),
        layout.clips.len(),
        t.items.len()
    )
}

/// A message may name a place on the disk, with the person's user name in it, and a folder may have
/// spaces. So from the first path on, nothing is kept.
pub(crate) fn without_paths(message: &str) -> String {
    let chars: Vec<char> = message.chars().collect();
    let slash = |c: char| c == '\\' || c == '/';
    let start = (0..chars.len()).find(|&i| {
        ((i == 0 || !chars[i - 1].is_alphanumeric())
            && chars[i].is_ascii_alphabetic()
            && chars.get(i + 1) == Some(&':')
            && chars.get(i + 2).is_some_and(|c| slash(*c)))
            || ((i == 0 || chars[i - 1].is_whitespace() || "(\"'".contains(chars[i - 1]))
                && slash(chars[i])
                && chars
                    .get(i + 1)
                    .is_some_and(|c| slash(*c) || c.is_alphanumeric()))
    });
    match start {
        Some(i) => format!(
            "{}(a place on this computer).",
            chars[..i].iter().collect::<String>()
        ),
        None => message.to_string(),
    }
}

/// What goes to Claude from a failure that someone else wrote: no place on the disk, and not a page long
/// (a failed caption may carry the whole text it could not draw).
pub(crate) fn short(message: &str) -> String {
    let clean = without_paths(message);
    if clean.chars().count() > 300 {
        format!("{}...", clean.chars().take(300).collect::<String>())
    } else {
        clean
    }
}

fn covers(speech: &Speech, from: Ticks, to: Ticks) -> bool {
    let mut at = from;
    for span in &speech.heard {
        if span.from <= at && span.to > at {
            at = span.to;
        }
    }
    at >= to
}

fn heard_seconds(speech: &Speech) -> f64 {
    speech.heard.iter().map(|s| (s.to - s.from).seconds()).sum()
}

fn is_fun(word: &str) -> bool {
    let p = plain(word);
    p.starts_with("haha")
        || p.starts_with("lol")
        || p.starts_with("lmao")
        || p.starts_with("laugh")
        || word.contains('!')
}

// ---- Reading names and times out of what a script passed in ----

/// A number no video has: 1e15 seconds, or a million percent. Refused, so no edit grows to an absurd length.
fn too_big(name: &str, args: &[Value]) -> Res<()> {
    fn walk(v: &Value) -> Option<f64> {
        match v {
            Value::Number(n) => n.as_f64().filter(|x| x.abs() > MOST_NUMBER),
            Value::Array(list) => list.iter().find_map(walk),
            Value::Object(map) => map.values().find_map(walk),
            _ => None,
        }
    }
    match args.iter().find_map(walk) {
        Some(n) => Err(refused(
            "number_too_big",
            format!(
                "{name}: {n} is too big. Times are in seconds (a day is 86400), sizes in parts of the frame or percent."
            ),
        )),
        None => Ok(()),
    }
}

pub fn id_number(v: &Value, letter: char) -> Res<u32> {
    match v {
        Value::Number(n) => n
            .as_u64()
            .map(|n| n as u32)
            .ok_or_else(|| bad("An id is a whole number.")),
        Value::String(s) => {
            let text = s.trim().trim_start_matches(letter);
            text.parse()
                .map_err(|_| bad(format!("\"{s}\" is not an id like {letter}1.")))
        }
        // `t.add` and others also take what they gave back, which is an object with an id.
        Value::Object(o) => id_number(o.get("id").unwrap_or(&Value::Null), letter),
        _ => Err(bad(format!("Expected an id like {letter}1."))),
    }
}

pub fn media_id(v: &Value) -> Res<MediaId> {
    id_number(v, 'm').map(MediaId)
}

pub fn timeline_id(v: &Value) -> Res<TimelineId> {
    id_number(v, 't').map(TimelineId)
}

pub fn clip_id(v: &Value) -> Res<ClipId> {
    id_number(v, 'c').map(ClipId)
}

pub fn item_id(v: &Value) -> Res<ItemId> {
    id_number(v, 'i').map(ItemId)
}

/// A time in a file: seconds, or "1:02:03".
pub fn ticks(v: &Value) -> Res<Ticks> {
    match v {
        Value::Number(n) => n
            .as_f64()
            .filter(|s| *s >= 0.0)
            .map(Ticks::from_seconds)
            .ok_or_else(|| bad("A time cannot be below zero.")),
        Value::String(s) => read_clock(s).ok_or_else(|| {
            bad(format!(
                "\"{s}\" is not a time. Use seconds or \"1:02:03\"."
            ))
        }),
        _ => Err(bad("Expected a time in seconds or \"1:02:03\".")),
    }
}

/// True for "1:02:03" or "62.5", which are times, and false for words.
pub fn looks_like_time(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || c == ':' || c == '.')
}

pub fn shape_from(text: &str) -> Res<(editor_core::Shape, Option<editor_core::Fit>)> {
    use editor_core::{Fit, Shape};
    match text {
        "wide" | "16:9" | "original" => Ok((Shape::Wide, None)),
        "tall" | "9:16" | "tall_crop" => Ok((Shape::Tall, Some(Fit::Fill))),
        "tall_fit" => Ok((Shape::Tall, Some(Fit::Whole))),
        "square" | "1:1" => Ok((Shape::Square, None)),
        "portrait" | "4:5" => Ok((Shape::Portrait, None)),
        other => Err(bad(format!(
            "Unknown shape \"{other}\". Use wide, tall, tall_fit, square or portrait."
        ))),
    }
}

/// Where words in a row say `wanted`, as the first and last word. Letters and digits are compared
/// without the spaces between words, because the writing down may join or split them: "maybe $500" is
/// found as "maybe$500".
fn said_runs(words: &[ShownWord], wanted: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for start in 0..words.len() {
        let mut so_far = String::new();
        for (end, word) in words.iter().enumerate().skip(start) {
            let p = plain(&word.text);
            if p.is_empty() {
                // A dash or a dot alone is passed over, but never starts a run.
                if end == start {
                    break;
                }
                continue;
            }
            so_far.push_str(&p);
            if so_far == wanted {
                found.push((start, end));
                break;
            }
            if !wanted.starts_with(&so_far) {
                break;
            }
        }
    }
    found
}

#[cfg(test)]
mod said_runs_tests {
    use super::*;

    fn said(texts: &[&str]) -> Vec<ShownWord> {
        texts
            .iter()
            .enumerate()
            .map(|(i, t)| ShownWord {
                key: editor_core::WordKey(i as u32),
                start: Ticks(i as i64),
                end: Ticks(i as i64 + 1),
                text: t.to_string(),
                fixed: false,
            })
            .collect()
    }

    #[test]
    fn words_are_found_however_they_were_split() {
        let words = said(&["Well,", "maybe$500", "or", "may", "be", "-", "$500."]);
        assert_eq!(said_runs(&words, "maybe500"), vec![(1, 1), (3, 6)]);
        assert_eq!(said_runs(&words, "or"), vec![(2, 2)]);
        // "maybe" alone is "may be", not the start of "maybe$500".
        assert_eq!(said_runs(&words, "maybe"), vec![(3, 4)]);
    }
}
