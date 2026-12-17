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
    pub project: Project,
    pub library: Library,
    pub steps: Vec<Step>,
    pub now: u64,
    pub kept: u64,
    pub last_line: u64,
}

pub fn lock(folder: &Path) -> Result<File, Refused> {
    let file = File::create(folder.join("lock")).map_err(|e| refused("cannot_open", format!("Can't use {}: {e}", folder.display())))?;
    file.try_lock().map_err(|_| refused("open_elsewhere", "This project is already open in another window."))?;
    Ok(file)
}

pub fn read(folder: &Path, name: &str) -> Result<Opened, Refused> {
    let path = folder.join(PROJECT);
    let saved = if path.exists() {
        let text = std::fs::read_to_string(&path).map_err(|e| refused("cannot_open", format!("Can't read the project: {e}")))?;
        serde_json::from_str(&text).map_err(|e| refused("cannot_open", format!("The project file is damaged: {e}")))?
    } else {
        Saved { project: Arc::new(Project::new(name)), now: 0, kept: 0, line: 0 }
    };
    let mut opened = Opened {
        project: Arc::unwrap_or_clone(saved.project),
        library: Library::default(),
        steps: Vec::new(),
        now: saved.now,
        kept: saved.kept,
        last_line: saved.line,
    };
    let log = std::fs::read_to_string(folder.join(LOG)).unwrap_or_default();
    for text in log.lines() {
        // A crash can leave half a line at the end. Nothing after it can be trusted.
        let Ok(line) = serde_json::from_str::<Line>(text) else { break };
        read_line(&mut opened, line, saved.line);
    }
    opened.library = Library { speech: read_words(folder, &opened.project), facts: read_json::<HashMap<MediaId, Facts>>(&folder.join(FACTS)).unwrap_or_default(), ..Library::default() };
    Ok(opened)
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
            play(&mut opened.project, &changes_between(&opened.steps, opened.now, to));
            opened.now = to;
        }
        LogLine::KeptUpTo(step) if is_new => opened.kept = step,
        _ => {}
    }
    opened.last_line = opened.last_line.max(line.line);
}

fn read_words(folder: &Path, project: &Project) -> HashMap<MediaId, Arc<Speech>> {
    let read = |id: MediaId| read_json::<Speech>(&folder.join(words_file(id))).map(|s| (id, Arc::new(s)));
    project.media.iter().filter_map(|m| read(m.id)).collect()
}

pub fn words_file(media: MediaId) -> String {
    format!("words/m{}.json", media.0)
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}
