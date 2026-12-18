use std::collections::HashMap;
use std::sync::Arc;

use editor_core::{
    Author, Facts, MediaId, Project, SliceId, Span, Stretch, Ticks, TimelineId,
};
use serde::{Deserialize, Serialize};

/// Everything the page needs to draw itself, apart from words, pictures and sound.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Goes up by one with every `Event::Changed`. A gap means the page missed one and must ask again.
    pub version: u64,
    pub project: Arc<Project>,
    pub folder: String,
    pub history: History,
    pub facts: HashMap<MediaId, Facts>,
    pub media: Vec<MediaStatus>,
    pub jobs: Vec<Job>,
    pub saved: SaveState,
    /// None when the app was built without Claude. The slot and the Changes tab then stay away.
    pub assistant: Option<AssistantStatus>,
    /// The app ended badly last time. Says what, if anything, was lost.
    pub reopened: Option<String>,
    /// The program has a real window, so file windows and the Windows clipboard work. In a browser the
    /// page uses its own file field and the paste event instead.
    #[serde(default)]
    pub has_window: bool,
}

/// A video that an export finished. Kept in the project folder, so the list survives a restart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FinishedVideo {
    /// Goes in `address::finished`. Never used twice in one project.
    pub id: u32,
    pub name: String,
    pub path: String,
    pub length: Option<Ticks>,
    /// Seconds since 1970.
    pub time: u64,
    /// The file is gone from the disk.
    pub missing: bool,
}

/// A small video of a slice or of a whole edit, made to be watched in the app. Kept in the cache by
/// `key`, so an unchanged slice is made once and an old one is never shown as new.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preview {
    pub timeline: TimelineId,
    /// None: the whole edit.
    pub slice: Option<SliceId>,
    /// The part of the timeline it shows, when it was asked for.
    pub stretch: Stretch,
    /// A fingerprint of everything that shows in the stretch. Goes in `address::preview`.
    pub key: String,
    pub state: PreviewState,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PreviewState {
    Making {
        percent: u8,
    },
    /// Can be played from `address::preview(key)`.
    Ready,
    Failed {
        message: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct History {
    /// Oldest first. Those after `now` were undone, and can be redone.
    pub steps: Vec<HistoryStep>,
    /// The step in force. 0 is the beginning.
    pub now: u64,
    /// "Keep all" was last pressed at this step.
    pub kept: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryStep {
    pub number: u64,
    pub by: Author,
    pub title: String,
    /// Seconds since 1970.
    pub time: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MediaStatus {
    pub id: MediaId,
    pub missing: bool,
    pub plays: PlayFrom,
    /// Percent of the small pictures, waves and pieces that are made. 100 means ready.
    pub ready: u8,
    pub words: WordsStatus,
    /// One of the app's own sounds that a script put in the project. The media list hides it: it is
    /// not one of the person's files.
    #[serde(default)]
    pub app_sound: bool,
    /// The stretches of the file whose words are made. Words are made when someone asks.
    #[serde(default)]
    pub words_heard: Vec<Span>,
}

/// Which file the players should use.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum PlayFrom {
    /// Not tried yet. Try the original and send `Request::OriginalPlays`.
    #[default]
    Unknown,
    Original,
    /// Pieces of `PIECE_SECONDS`. These numbers are ready. For the others use the original, if it plays.
    Pieces {
        ready: Vec<u32>,
        original_plays: bool,
    },
}

/// How long one piece of a preview copy is.
pub const PIECE_SECONDS: i64 = 10;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum WordsStatus {
    /// No words made yet. They are made when the person or Claude asks.
    #[default]
    NotStarted,
    /// Being made for something that was asked for. `percent` is of that stretch.
    Working {
        percent: u8,
    },
    /// Some stretches are made, nothing is being made. `percent` of the file.
    Partial {
        percent: u8,
    },
    Done,
    NoSpeech,
    Failed {
        message: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct JobId(pub u32);

/// Work in the background that a person would want to know about.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: JobId,
    pub kind: JobKind,
    /// "Writing down words"
    pub title: String,
    pub percent: u8,
    pub seconds_left: Option<u32>,
    pub state: JobState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobKind {
    GettingReady { media: MediaId },
    Words { media: MediaId },
    Export { timeline: TimelineId },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum JobState {
    Waiting,
    Running,
    Paused,
    Done {
        file: Option<String>,
        length: Option<Ticks>,
    },
    Cancelled,
    Failed {
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SaveState {
    Saved,
    Saving,
    Failed { message: String },
}

/// The Claude slot in the top bar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssistantStatus {
    pub state: AssistantState,
    /// What to paste into Claude as a connector.
    pub address: String,
    /// Changes since "Keep all".
    pub changes: usize,
    /// "8:04 is now 2:10", or "5 new edits"
    pub result: Option<String>,
    /// Every Claude that has asked to use the editor. Nothing runs for one that is not allowed.
    pub connections: Vec<Connection>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    pub id: String,
    /// What it calls itself, such as "Claude Code". Never trust it: show it as a name, nothing more.
    pub name: String,
    pub since: u64,
    pub allowed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AssistantState {
    NotConnected,
    Connected,
    /// "searching words"
    Working {
        doing: String,
    },
    Paused,
    /// The last script did not work, and changed nothing.
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecentProject {
    pub name: String,
    pub folder: String,
    pub opened: u64,
}
