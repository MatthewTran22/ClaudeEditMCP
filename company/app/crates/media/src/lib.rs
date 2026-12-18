//! Everything that touches media files. ffmpeg and Whisper do the heavy work as separate programs, on
//! threads of this crate. Questions from the page are answered from what is ready; they never wait.
//!
//! Where things are:
//! - `work.rs`    the queue, the cache folders, and the three ffmpeg threads
//! - `hear.rs`    the Whisper thread; `words.rs` checks its times against the sound (`ears.rs`)
//! - `previews.rs` small videos of slices, made with the export code
//! - `export.rs`  export, `render.rs` the drawing, `audio.rs` loudness; `sheet.rs` pictures for Claude
//! - `sounds.rs`  the sounds that come with the app; `facts.rs` captions already on the picture

mod audio;
mod cache;
pub mod ears;
mod export;
mod facts;
mod hear;
mod leftovers;
pub mod limits;
mod previews;
mod probe;
mod procs;
mod render;
mod sheet;
mod sounds;
pub mod tools;
pub mod words;
mod flat;
mod work;

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use editor_core::{LibrarySound, Media, MediaId, Refused, Ticks, refused};
use editor_desk::Desk;
use editor_messages::{Event, ExportOrder, Job, JobId, JobState, LookingAt, MediaStatus, Plays};
use editor_playback::sound::SoundFiles;

pub use tools::Tools;
use work::{Shared, Work};

/// The media side of one open project.
pub struct MediaRoom {
    shared: Arc<Shared>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

/// The sounds that come with the app, from `sounds/list.json` in its folder. Read at every start, so the
/// list holds each length and fingerprint: looking at the files again would take too long.
pub fn library_sounds(tools: &Tools) -> Arc<Vec<LibrarySound>> {
    sounds::library_sounds(tools)
}

/// One picture on a sheet for Claude.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shot {
    File {
        media: MediaId,
        at: Ticks,
    },
    /// As it will look when exported, with everything on top.
    Edit {
        timeline: editor_core::TimelineId,
        at: editor_core::Frames,
    },
}

impl MediaRoom {
    /// Starts the workers, and takes up work that was not finished last time: what is missing in the
    /// cache and what Whisper has not heard yet is found out from the files and the project, so there
    /// is nothing to remember.
    pub fn start(desk: Arc<Desk>, tools: Tools) -> Arc<MediaRoom> {
        let cache = cache::Cache::new(desk.folder());
        let shared = Arc::new(Shared {
            desk,
            tools,
            procs: procs::Procs::default(),
            cache,
            state: Mutex::default(),
            wake: Default::default(),
            changed: Default::default(),
            paused: Default::default(),
        });
        let mut threads = Vec::new();
        let mut spawn = |name: &str, run: Box<dyn FnOnce() + Send>| {
            if let Ok(handle) = std::thread::Builder::new().name(name.into()).spawn(run) {
                threads.push(handle);
            }
        };
        for n in 0..3 {
            let s = shared.clone();
            spawn(
                &format!("media-ffmpeg-{n}"),
                Box::new(move || s.ffmpeg_thread()),
            );
        }
        let s = shared.clone();
        spawn("media-whisper", Box::new(move || s.whisper_thread()));
        let s = shared.clone();
        spawn("media-export", Box::new(move || s.export_thread()));
        let s = shared.clone();
        spawn("media-preview", Box::new(move || s.preview_thread()));
        let s = shared.clone();
        spawn("media-tell", Box::new(move || s.ticker_thread()));
        Arc::new(MediaRoom {
            shared,
            threads: Mutex::new(threads),
        })
    }

    // ---- Importing ----

    /// Look at a file before it is added: what it is, how long and how large. Takes about 0.1 s.
    pub fn probe(&self, path: &Path) -> Result<Media, Refused> {
        probe::probe(&self.shared.tools, path)
    }

    /// These were just added to the project: make them ready in the background. Anything that failed
    /// before is tried again, since the file may be a different one now.
    pub fn new_files(&self, media: &[MediaId]) {
        {
            let mut state = self.shared.lock();
            state.failed.retain(|w, _| !media.contains(&w.media()));
            for id in media {
                state.words_failed.remove(id);
                state.dirty_media.insert(*id);
            }
            state.dirty_jobs = true;
        }
        self.shared.wake.notify_all();
        // The page learns at once what it can play, without waiting for the next tick.
        let now = self.shared.desk.now();
        for status in self
            .statuses()
            .into_iter()
            .filter(|s| media.contains(&s.id))
        {
            self.shared.desk.tell(Event::Media(status));
        }
        drop(now);
    }

    // ---- What is ready ----

    pub fn statuses(&self) -> Vec<MediaStatus> {
        let now = self.shared.desk.now();
        now.project
            .media
            .iter()
            .map(|m| self.shared.status(m, &now))
            .collect()
    }

    pub fn jobs(&self) -> Vec<Job> {
        self.shared.jobs(&self.shared.desk.now())
    }

    /// Called often while the person scrolls or plays. Only changes the order of waiting work.
    pub fn looking_at(&self, what: LookingAt) {
        self.shared.lock().looking_at = Some(what);
        self.shared.wake.notify_all();
    }

    pub fn original_plays(&self, media: MediaId, how: Plays) {
        {
            let mut state = self.shared.lock();
            state.original_plays.retain(|(id, _)| *id != media);
            state.original_plays.push((media, how));
        }
        self.shared.wake.notify_all();
        self.new_files(&[media]);
    }

    /// Where the file itself is.
    pub fn original(&self, media: MediaId) -> Option<PathBuf> {
        self.shared
            .desk
            .now()
            .project
            .media(media)
            .map(|m| PathBuf::from(&m.path))
    }

    /// One piece of the preview copy. None until it is made; asking puts it first in line.
    pub fn piece(&self, media: MediaId, number: u32) -> Option<PathBuf> {
        let file = self.shared.media_of(media)?;
        let path = self
            .shared
            .dir_of(&file)
            .join("pieces")
            .join(format!("{number}.mp4"));
        if path.exists() {
            return Some(path);
        }
        self.shared.want(Work::Piece(media, number));
        None
    }

    /// One sheet of small pictures. None until it is made; asking puts it first in line.
    pub fn thumbs(&self, media: MediaId, sheet: u32) -> Option<PathBuf> {
        let file = self.shared.media_of(media)?;
        let path = self
            .shared
            .dir_of(&file)
            .join("thumbs")
            .join(format!("{sheet}.jpg"));
        if path.exists() {
            return Some(path);
        }
        // After a whole pass a missing sheet lies past the file's pictures. Asking again would only make
        // all of them anew, with the sheets gone and the file "getting ready" meanwhile.
        if !self.shared.thumbs_done(&file) {
            self.shared.want(Work::Thumbs(media));
        }
        None
    }

    /// As much of the sound wave as there is. See `address::wave`.
    pub fn wave(&self, media: MediaId, level: u32) -> Option<Vec<u8>> {
        let file = self.shared.media_of(media)?;
        match self.shared.wave_base(&file) {
            Some(base) if !base.is_empty() => Some(ears::wave_level(&base, level)),
            _ => {
                if file.kind.has_sound() {
                    self.shared.want(Work::Audio(media));
                }
                None
            }
        }
    }

    /// One exact picture as JPEG. Takes about 0.2 s, so not for the thread that answers the page.
    pub fn still(&self, media: MediaId, at: Ticks, width: u32) -> Result<Vec<u8>, Refused> {
        let file = self
            .original(media)
            .ok_or_else(|| refused("no_such_media", "That file is not in the project."))?;
        let scale = format!("scale={}:-2", width.clamp(16, 3840));
        let mut command = self.shared.tools.ffmpeg();
        let picture = self
            .shared
            .media_of(media)
            .is_some_and(|m| matches!(m.kind, editor_core::MediaKind::Image { .. }));
        tools::seek(&mut command, at.seconds(), picture);
        command.arg("-i").arg(file);
        command.args([
            "-frames:v",
            "1",
            "-vf",
            &scale,
            "-q:v",
            "4",
            "-f",
            "mjpeg",
            "-",
        ]);
        self.shared.procs.run_ok(command)
    }

    /// Several moments on one JPEG, each with its time written on it.
    pub fn sheet(&self, shots: &[Shot], width: u32) -> Result<Vec<u8>, Refused> {
        self.shared.make_sheet(shots, width, false)
    }

    /// The same, with a numbered 10 by 10 grid over each picture when `grid` is true: lines at every
    /// tenth of the width and height, labelled 0.1 to 0.9 along the top and the left, so a box such as
    /// a crop can be read off the picture as `[left, top, right, bottom]`.
    pub fn sheet_with_grid(&self, shots: &[Shot], width: u32, grid: bool) -> Result<Vec<u8>, Refused> {
        self.shared.make_sheet(shots, width, grid)
    }

    // ---- Words ----

    /// Forget the words of a file and listen to all of it again.
    pub fn write_down_words(&self, media: MediaId) -> Result<(), Refused> {
        let file = self
            .shared
            .media_of(media)
            .ok_or_else(|| refused("no_such_media", "That file is not in the project."))?;
        if !file.kind.has_sound() {
            return Err(refused(
                "no_sound",
                format!("{} has no sound to write down.", file.name),
            ));
        }
        self.shared.lock().delays.remove(&media);
        // Measured again for the new listening.
        let _ = std::fs::remove_file(self.shared.dir_of(&file).join("delay.txt"));
        self.shared.desk.forget_speech(media);
        self.ask_words(media, None, None, true)
    }

    /// Ask for the words of a stretch of a file (None: from the start, to the end). The words that are
    /// there stay. The newest ask is made first. `retry`: a person asking again after a failure.
    pub fn ask_words(
        &self,
        media: MediaId,
        from: Option<Ticks>,
        to: Option<Ticks>,
        retry: bool,
    ) -> Result<(), Refused> {
        let file = self
            .shared
            .media_of(media)
            .ok_or_else(|| refused("no_such_media", "That file is not in the project."))?;
        if !file.kind.has_sound() {
            return Err(refused(
                "no_sound",
                format!("{} has no sound to write down.", file.name),
            ));
        }
        let length = file.kind.length().map_or(0.0, |l| l.seconds());
        let from = from.map_or(0.0, |t| t.seconds()).clamp(0.0, length);
        let to = to.map_or(length, |t| t.seconds()).clamp(0.0, length);
        if to <= from {
            return Ok(());
        }
        {
            let mut state = self.shared.lock();
            if retry {
                state.words_failed.remove(&media);
            }
            // The same ask again goes to the front, it is not made twice.
            state
                .words_asks
                .retain(|a| !(a.media == media && a.from == from && a.to == to));
            state.next_ask += 1;
            let id = state.next_ask;
            state.words_asks.push(work::WordsAsk {
                id,
                media,
                from,
                to,
            });
            let extra = state.words_asks.len().saturating_sub(40);
            state.words_asks.drain(..extra);
            state.dirty_media.insert(media);
            state.dirty_jobs = true;
        }
        self.shared.wake.notify_all();
        Ok(())
    }

    /// How far the words of a stretch are: percent, and about how many seconds are left.
    pub fn words_progress(&self, media: MediaId, from: Ticks, to: Ticks) -> (u8, Option<u32>) {
        let now = self.shared.desk.now();
        let speech = now.library.speech.get(&media);
        let total = (to - from).seconds().max(0.001);
        let heard = speech.map_or(0.0, |s| s.heard_within(from, to).seconds());
        let percent = (heard / total * 100.0).clamp(0.0, 100.0) as u8;
        let speed = self.shared.lock().words_speed.filter(|s| *s > 0.0);
        (
            percent,
            speed.map(|s| ((total - heard).max(0.0) / s).ceil() as u32),
        )
    }

    /// Wait until the words of a stretch are there. False if they still are not after `longest`.
    /// The ask stays when it runs out: the words go on being made.
    pub fn wait_for_words(
        &self,
        media: MediaId,
        from: Ticks,
        to: Ticks,
        longest: Duration,
    ) -> bool {
        let until = Instant::now() + longest;
        let Some(file) = self.shared.media_of(media) else {
            return false;
        };
        if !file.kind.has_sound() || work::is_short_sound(&file) {
            return true;
        }
        if self.shared.tools.whisper_missing().is_some() {
            return false;
        }
        if self.ask_words(media, Some(from), Some(to), false).is_err() {
            return false;
        }
        let mut state = self.shared.lock();
        loop {
            if self.shared.words_ready(media, from, to) {
                return true;
            }
            if state.words_failed.contains_key(&media) || self.shared.stopping() {
                return false;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            state = self
                .shared
                .changed
                .wait_timeout(state, left.min(Duration::from_millis(200)))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    // ---- Export ----

    /// Starts making the videos from the project as it is now; later edits do not change them. One job
    /// for each timeline. Gives the first.
    pub fn export(&self, order: &ExportOrder) -> Result<JobId, Refused> {
        self.shared.start_export(order)
    }

    /// Wait until a job is over, one way or another. None if it is not over after `longest`.
    pub fn wait_for_job(&self, job: JobId, longest: Duration) -> Option<Job> {
        let until = Instant::now() + longest;
        let mut state = self.shared.lock();
        loop {
            let found = state.export_jobs.iter().find(|j| j.id == job).cloned();
            match found {
                Some(j)
                    if matches!(
                        j.state,
                        JobState::Done { .. } | JobState::Cancelled | JobState::Failed { .. }
                    ) =>
                {
                    return Some(j);
                }
                None => return None,
                Some(_) => {}
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || self.shared.stopping() {
                return None;
            }
            state = self
                .shared
                .changed
                .wait_timeout(state, left.min(Duration::from_millis(250)))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    pub fn cancel(&self, job: JobId) {
        let mut state = self.shared.lock();
        state.exports.retain(|e| e.id != job);
        let waiting = state
            .export_jobs
            .iter()
            .any(|j| j.id == job && j.state == JobState::Waiting);
        if let Some(j) = state.export_jobs.iter_mut().find(|j| {
            j.id == job
                && matches!(
                    j.state,
                    JobState::Waiting | JobState::Running | JobState::Paused
                )
        }) {
            if waiting {
                j.state = JobState::Cancelled;
            }
            state.cancelled.insert(job);
        }
        state.dirty_jobs = true;
        drop(state);
        self.shared.changed.notify_all();
    }

    pub fn pause(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::SeqCst);
        self.shared.wake.notify_all();
    }

    /// Stops every program this crate started. Unfinished work is taken up at the next start.
    pub fn stop(&self) {
        self.shared.procs.stop_all();
        self.shared.wake.notify_all();
        self.shared.changed.notify_all();
        let threads =
            std::mem::take(&mut *self.threads.lock().unwrap_or_else(PoisonError::into_inner));
        for thread in threads {
            // A thread that ended badly has nothing more to tell us.
            let _ = thread.join();
        }
    }

    /// How many programs of ours are running now. For tests.
    pub fn programs_running(&self) -> usize {
        self.shared.procs.running_count()
    }

    /// The folder in the cache that holds everything made for one file.
    pub fn cache_folder(&self, media: MediaId) -> Option<PathBuf> {
        let file = self.shared.media_of(media)?;
        Some(self.shared.dir_of(&file))
    }
}

impl SoundFiles for MediaRoom {
    fn read(&self, media: MediaId, from: Ticks, samples: usize) -> Option<Vec<f32>> {
        self.warm_full_sound(media);
        self.shared.read_sound(media, from, samples, false)
    }
}
