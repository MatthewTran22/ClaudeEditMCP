//! One thread that does all the writing, so that no edit ever waits for the disk.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Result, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use editor_core::{Facts, MediaId, Refused, Speech, refused};
use editor_messages::{Event, SaveState};

use crate::files::{FACTS, LOG, Line, LogLine, PROJECT, Saved, words_file};
use crate::{Events, seconds_now};

/// What stays in the log when it is shortened: at least this many lines, and everything from the last 30
/// days. So undo survives closing the app, and whatever Claude did can be taken back for a month.
const KEEP_LINES: usize = 200;
const KEEP_SECONDS: u64 = 30 * 24 * 60 * 60;

enum Job {
    Line(LogLine),
    Whole(Saved),
    Words(MediaId, Arc<Speech>),
    Facts(HashMap<MediaId, Facts>),
    Tell(Sender<()>),
}

pub struct Saver {
    jobs: Option<Sender<Job>>,
    state: Arc<Mutex<SaveState>>,
    thread: Option<JoinHandle<()>>,
}

impl Saver {
    pub fn start(
        folder: &Path,
        last_line: u64,
        events: Events,
    ) -> std::result::Result<Saver, Refused> {
        let (sender, jobs) = channel();
        let state = Arc::new(Mutex::new(SaveState::Saved));
        let writer = Writer {
            folder: folder.to_path_buf(),
            line: last_line,
            state: state.clone(),
            events,
        };
        let thread = std::thread::Builder::new()
            .name("saving".into())
            .spawn(move || writer.run(&jobs));
        let thread =
            thread.map_err(|e| refused("cannot_open", format!("Can't start saving: {e}")))?;
        Ok(Saver {
            jobs: Some(sender),
            state,
            thread: Some(thread),
        })
    }

    fn send(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }

    pub fn line(&self, line: LogLine) {
        self.send(Job::Line(line));
    }

    pub fn whole(&self, saved: Saved) {
        self.send(Job::Whole(saved));
    }

    pub fn words(&self, media: MediaId, speech: Arc<Speech>) {
        self.send(Job::Words(media, speech));
    }

    pub fn facts(&self, facts: HashMap<MediaId, Facts>) {
        self.send(Job::Facts(facts));
    }

    pub fn state(&self) -> SaveState {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn wait(&self) -> SaveState {
        let (done, wait) = channel();
        self.send(Job::Tell(done));
        let _ = wait.recv_timeout(Duration::from_secs(20));
        self.state()
    }
}

impl Saver {
    /// Write everything that is still waiting, and stop.
    pub fn finish(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.finish();
    }
}

struct Writer {
    folder: PathBuf,
    line: u64,
    state: Arc<Mutex<SaveState>>,
    events: Events,
}

impl Writer {
    fn run(mut self, jobs: &Receiver<Job>) {
        while let Ok(job) = jobs.recv() {
            if let Job::Tell(done) = job {
                let _ = done.send(());
                continue;
            }
            if let Job::Line(_) = job {
                self.line += 1;
            }
            // Keep trying: the person sees "Not saved", and later jobs must not overtake this one.
            let mut tries = 0;
            while let Err(error) = self.write(&job) {
                tries += 1;
                self.show(SaveState::Failed {
                    message: error.to_string(),
                });
                if tries > 30 {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
            if tries <= 30 {
                self.show(SaveState::Saved);
            }
        }
    }

    fn show(&self, state: SaveState) {
        let mut now = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if *now != state {
            *now = state.clone();
            let _ = self.events.send(Event::Saved(state));
        }
    }

    fn write(&self, job: &Job) -> Result<()> {
        match job {
            Job::Line(what) => {
                let mut text = format!(
                    "{{\"line\":{},\"what\":{}}}",
                    self.line,
                    serde_json::to_string(what)?
                );
                text.push('\n');
                let mut log = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(self.folder.join(LOG))?;
                let before = log.metadata()?.len();
                let written = log
                    .write_all(text.as_bytes())
                    .and_then(|()| log.sync_data());
                if written.is_err() {
                    // Half a line must not stay: the next try would be glued to it.
                    let _ = log.set_len(before);
                }
                written
            }
            Job::Whole(saved) => {
                replace(
                    &self.folder.join(PROJECT),
                    &serde_json::to_vec(&Saved {
                        line: self.line,
                        ..saved.clone()
                    })?,
                )?;
                self.shorten_log()
            }
            Job::Words(media, speech) => {
                std::fs::create_dir_all(self.folder.join("words"))?;
                replace(
                    &self.folder.join(words_file(*media)),
                    &serde_json::to_vec(speech.as_ref())?,
                )
            }
            Job::Facts(facts) => replace(&self.folder.join(FACTS), &serde_json::to_vec(facts)?),
            Job::Tell(_) => Ok(()),
        }
    }

    /// Only after `project.json` is safely written. Lines keep their numbers, so a crash in between is harmless.
    fn shorten_log(&self) -> Result<()> {
        let path = self.folder.join(LOG);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Ok(());
        };
        let read = |text| {
            serde_json::from_str::<Line>(text)
                .ok()
                .map(|line| (text, line.what))
        };
        let lines: Vec<(&str, LogLine)> = text.lines().map_while(read).collect();
        let since = seconds_now().saturating_sub(KEEP_SECONDS);
        let recent =
            |(_, what): &(&str, LogLine)| matches!(what, LogLine::Step(step) if step.time >= since);
        let first_recent = lines.iter().position(recent).unwrap_or(lines.len());
        let keep = first_recent.min(lines.len().saturating_sub(KEEP_LINES));
        if keep == 0 {
            return Ok(());
        }
        replace(
            &path,
            lines[keep..]
                .iter()
                .flat_map(|(line, _)| [line, "\n"])
                .collect::<String>()
                .as_bytes(),
        )
    }
}

/// Write to a second file first, so a crash can never leave half a file.
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let draft = path.with_extension("new");
    let mut file = File::create(&draft)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(draft, path)
}
