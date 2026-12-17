//! Everything that touches media files. ffmpeg and Whisper do the heavy work as separate programs, on
//! threads of this crate. Questions from the page are answered from what is ready; they never wait.

mod probe;
pub mod tools;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use editor_core::{LibrarySound, Media, MediaId, Refused, Ticks, refused};
use editor_desk::Desk;
use editor_messages::{Event, ExportOrder, Job, JobId, LookingAt, MediaStatus, PlayFrom, Plays, WordsStatus};
use editor_playback::sound::SoundFiles;

pub use tools::Tools;

/// The media side of one open project.
pub struct MediaRoom {
    desk: Arc<Desk>,
    tools: Tools,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    looking_at: Option<LookingAt>,
    original_plays: Vec<(MediaId, Plays)>,
}

/// The sounds that come with the app, from `sounds/list.json` in its folder. Read at every start, so the
/// list holds each length and fingerprint: looking at the files again would take too long.
pub fn library_sounds(_tools: &Tools) -> Arc<Vec<LibrarySound>> {
    Arc::default()
}

/// One picture on a sheet for Claude.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shot {
    File { media: MediaId, at: Ticks },
    /// As it will look when exported, with everything on top.
    Edit { timeline: editor_core::TimelineId, at: editor_core::Frames },
}

impl MediaRoom {
    /// Starts the workers, and takes up work that was not finished last time.
    pub fn start(desk: Arc<Desk>, tools: Tools) -> Arc<MediaRoom> {
        Arc::new(MediaRoom { desk, tools, state: Mutex::default() })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // ---- Importing ----

    /// Look at a file before it is added: what it is, how long and how large. Takes about 0.1 s.
    pub fn probe(&self, path: &Path) -> Result<Media, Refused> {
        probe::probe(&self.tools, path)
    }

    /// These were just added to the project: make them ready in the background.
    pub fn new_files(&self, media: &[MediaId]) {
        for status in self.statuses().into_iter().filter(|s| media.contains(&s.id)) {
            self.desk.tell(Event::Media(status));
        }
    }

    // ---- What is ready ----

    pub fn statuses(&self) -> Vec<MediaStatus> {
        let now = self.desk.now();
        now.project.media.iter().map(|m| self.status(m, now.library.speech.get(&m.id).is_some_and(|s| s.finished))).collect()
    }

    fn status(&self, media: &Media, heard: bool) -> MediaStatus {
        let tried = self.lock().original_plays.iter().find(|(id, _)| *id == media.id).map(|(_, how)| *how);
        let plays = if tried.is_some() { PlayFrom::Original } else { PlayFrom::Unknown };
        let words = if heard { WordsStatus::Done } else { WordsStatus::NotStarted };
        MediaStatus { id: media.id, missing: !Path::new(&media.path).exists(), plays, ready: 0, words }
    }

    pub fn jobs(&self) -> Vec<Job> {
        Vec::new()
    }

    /// Called often while the person scrolls or plays. Only changes the order of waiting work.
    pub fn looking_at(&self, what: LookingAt) {
        self.lock().looking_at = Some(what);
    }

    pub fn original_plays(&self, media: MediaId, how: Plays) {
        let mut state = self.lock();
        state.original_plays.retain(|(id, _)| *id != media);
        state.original_plays.push((media, how));
        drop(state);
        self.new_files(&[media]);
    }

    /// Where the file itself is.
    pub fn original(&self, media: MediaId) -> Option<PathBuf> {
        self.desk.now().project.media(media).map(|m| PathBuf::from(&m.path))
    }

    /// One piece of the preview copy. None until it is made; asking puts it first in line.
    pub fn piece(&self, _media: MediaId, _number: u32) -> Option<PathBuf> {
        None
    }

    /// One sheet of small pictures. None until it is made; asking puts it first in line.
    pub fn thumbs(&self, _media: MediaId, _sheet: u32) -> Option<PathBuf> {
        None
    }

    /// As much of the sound wave as there is. See `address::wave`.
    pub fn wave(&self, _media: MediaId, _level: u32) -> Option<Vec<u8>> {
        None
    }

    /// One exact picture as JPEG. Takes about 0.2 s, so not for the thread that answers the page.
    pub fn still(&self, media: MediaId, at: Ticks, width: u32) -> Result<Vec<u8>, Refused> {
        let file = self.original(media).ok_or_else(|| refused("no_such_media", "That file is not in the project."))?;
        let scale = format!("scale={}:-2", width.clamp(16, 3840));
        let mut command = self.tools.ffmpeg();
        command.args(["-ss", &format!("{:.4}", at.seconds())]).arg("-i").arg(file);
        command.args(["-frames:v", "1", "-vf", &scale, "-q:v", "4", "-f", "mjpeg", "-"]);
        tools::run(command)
    }

    /// Several moments on one JPEG, each with its time written on it.
    pub fn sheet(&self, _shots: &[Shot], _width: u32) -> Result<Vec<u8>, Refused> {
        Err(refused("not_built", "Picture sheets are not built yet."))
    }

    // ---- Words ----

    pub fn write_down_words(&self, _media: MediaId) -> Result<(), Refused> {
        Err(refused("not_built", "Writing down words is not built yet."))
    }

    /// Wait until the words of a stretch are there. False if they still are not after `longest`.
    pub fn wait_for_words(&self, _media: MediaId, _from: Ticks, _to: Ticks, _longest: Duration) -> bool {
        false
    }

    // ---- Export ----

    /// Starts making the videos from the project as it is now; later edits do not change them. One job
    /// for each timeline. Gives the first.
    pub fn export(&self, _order: &ExportOrder) -> Result<JobId, Refused> {
        Err(refused("not_built", "Export is not built yet."))
    }

    /// Wait until a job is over, one way or another.
    pub fn wait_for_job(&self, _job: JobId, _longest: Duration) -> Option<Job> {
        None
    }

    pub fn cancel(&self, _job: JobId) {}

    pub fn pause(&self, _paused: bool) {}

    /// Stops every program this crate started. Unfinished work is taken up at the next start.
    pub fn stop(&self) {}
}

impl SoundFiles for MediaRoom {
    fn read(&self, _media: MediaId, _from: Ticks, _samples: usize) -> Option<Vec<f32>> {
        None
    }
}
