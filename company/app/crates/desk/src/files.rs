//! The project folder: what is in it and how it is read.
//!
//! ```text
//! project.json    the project as it was after one line of the log
//! steps.jsonl     one line for each step, only ever added to
//! words/m3.json   what is said in each file      facts.json   what else is known about them
//! pasted/         pictures from the clipboard    cache/       safe to delete
//! ```

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use editor_core::change::{Step, play};
use editor_core::{Facts, Library, MediaId, Project, Refused, Speech, refused};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::changes_between;

pub const PROJECT: &str = "project.json";
pub const LOG: &str = "steps.jsonl";
pub const FACTS: &str = "facts.json";
/// Exists while the project is open. Found at the start, it means the app did not close properly.
/// Opening writes the whole project again when this many steps came after the project file.
const COMPACT_AFTER: u64 = 50;
pub const RUNNING: &str = "running";

#[derive(Clone, Serialize, Deserialize)]
pub struct Saved {
    pub project: Arc<Project>,
    pub now: u64,
    pub kept: u64,
    /// The last line of the log that is already in here.
    pub line: u64,
}

#[derive(Serialize, Deserialize)]
pub struct Line {
    pub line: u64,
    pub what: LogLine,
}

#[derive(Serialize, Deserialize)]
pub enum LogLine {
    Step(Box<Step>),
    NowAt(u64),
    KeptUpTo(u64),
}

pub struct Opened {
    /// The project file is missing, or the log is long: write the whole project again and shorten the log.
    pub compact: bool,
    /// What the last ending of the app left behind, if it was a bad one.
    pub bad_ending: Option<BadEnding>,
    pub project: Project,
    pub library: Library,
    pub steps: Vec<Step>,
    pub now: u64,
    pub kept: u64,
    pub last_line: u64,
}

/// What was found when the project was opened after the app stopped in the middle of something.
pub struct BadEnding {
    /// The log ended in half a step. It was cut off.
    pub half_step: bool,
}

pub fn lock(folder: &Path) -> Result<File, Refused> {
    let file = File::create(folder.join("lock")).map_err(|e| {
        refused(
            "cannot_open",
            format!("Can't use {}: {e}", folder.display()),
        )
    })?;
    file.try_lock().map_err(|_| {
        refused(
            "open_elsewhere",
            "This project is already open in another window.",
        )
    })?;
    Ok(file)
}

pub fn read(folder: &Path, name: &str) -> Result<Opened, Refused> {
    let path = folder.join(PROJECT);
    let saved = if path.exists() {
        let text = std::fs::read_to_string(&path)
            .map_err(|e| refused("cannot_open", format!("Can't read the project: {e}")))?;
        serde_json::from_str(&text)
            .map_err(|e| refused("cannot_open", format!("The project file is damaged: {e}")))?
    } else {
        Saved {
            project: Arc::new(Project::new(name)),
            now: 0,
            kept: 0,
            line: 0,
        }
    };
    let mut opened = Opened {
        compact: !path.exists(),
        bad_ending: None,
        project: Arc::unwrap_or_clone(saved.project),
        library: Library::default(),
        steps: Vec::new(),
        now: saved.now,
        kept: saved.kept,
        last_line: saved.line,
    };
    let half_step = read_log(folder, &mut opened, saved.line);
    opened.compact |= opened.last_line.saturating_sub(saved.line) >= COMPACT_AFTER;
    // A crash while writing the project leaves a half file beside it. The whole one is still there.
    let half_file = std::fs::remove_file(folder.join(PROJECT).with_extension("new")).is_ok();
    let running = std::fs::remove_file(folder.join(RUNNING)).is_ok();
    // A project that never had a single step has nothing to lose, so saying it closed badly only worries.
    let nothing_yet = !path.exists() && opened.steps.is_empty();
    if (half_step || half_file || running) && !nothing_yet {
        opened.bad_ending = Some(BadEnding { half_step });
    }
    opened.library = Library {
        speech: read_words(folder, &opened.project),
        facts: read_json::<HashMap<MediaId, Facts>>(&folder.join(FACTS)).unwrap_or_default(),
        ..Library::default()
    };
    Ok(opened)
}

/// Reads the log up to the last whole line. Whatever comes after is cut off the file, because the next
/// step is added to its end and must not be glued to half of an older one. True when something was cut.
fn read_log(folder: &Path, opened: &mut Opened, already_in: u64) -> bool {
    let path = folder.join(LOG);
    // Bytes, not text: a crash can cut a letter in half, and a whole log must not be lost for that.
    let log = std::fs::read(&path).unwrap_or_default();
    let (mut good, mut lacks_newline) = (0, false);
    for piece in log.split_inclusive(|b| *b == b'\n') {
        let Ok(line) = serde_json::from_slice::<Line>(piece.trim_ascii_end()) else {
            break;
        };
        read_line(opened, line, already_in);
        good += piece.len();
        lacks_newline = !piece.ends_with(b"\n");
    }
    let half_step = good < log.len();
    // Failing to repair is not fatal: the same half line is found, and skipped, at the next start.
    if half_step && let Ok(file) = std::fs::OpenOptions::new().write(true).open(&path) {
        let _ = file.set_len(good as u64);
    }
    if lacks_newline && let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(&path) {
        let _ = std::io::Write::write_all(&mut file, b"\n");
    }
    half_step
}

fn read_line(opened: &mut Opened, line: Line, already_in: u64) {
    let is_new = line.line > already_in;
    match line.what {
        LogLine::Step(step) => {
            opened.steps.retain(|s| s.number <= step.on_top_of);
            if is_new {
                play(&mut opened.project, &step.changes);
                opened.project.next_id = opened.project.next_id.max(step.next_id);
                opened.now = step.number;
            }
            opened.steps.push(*step);
        }
        LogLine::NowAt(to) if is_new => {
            play(
                &mut opened.project,
                &changes_between(&opened.steps, opened.now, to),
            );
            opened.now = to;
        }
        LogLine::KeptUpTo(step) if is_new => opened.kept = step,
        _ => {}
    }
    opened.last_line = opened.last_line.max(line.line);
}

fn read_words(folder: &Path, project: &Project) -> HashMap<MediaId, Arc<Speech>> {
    let read =
        |id: MediaId| read_json::<Speech>(&folder.join(words_file(id))).map(|s| (id, Arc::new(s)));
    project.media.iter().filter_map(|m| read(m.id)).collect()
}

pub fn words_file(media: MediaId) -> String {
    format!("words/m{}.json", media.0)
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}
