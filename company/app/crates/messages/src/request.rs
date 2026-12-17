use editor_core::review::{ReviewRow, RowId};
use editor_core::{Command, Frames, InsertAt, LaneKind, Made, MediaId, Speech, TimelineId};
use serde::{Deserialize, Serialize};

use crate::state::*;

/// What the page can ask for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Request {
    /// Everything the page needs to draw itself. Asked at the start, and again after a missed event.
    Everything,
    /// The words of one file, without the loudness. Later parts arrive as events.
    Speech {
        media: MediaId,
    },

    // ---- Editing ----
    /// One step. All of it happens or none of it.
    Edit {
        title: String,
        commands: Vec<Command>,
    },
    Undo,
    Redo,
    /// Go to any step in History. 0 is the beginning.
    GoToStep {
        step: u64,
    },
    /// The person started or stopped dragging. Claude's changes wait while they do.
    Dragging {
        now: bool,
    },

    // ---- Claude's changes ----
    Review,
    KeepAll,
    /// Back to before Claude's first change since "Keep all". Refused with `has_your_changes` when that
    /// also takes back something the person did, unless `even_mine` is set.
    UndoAllByClaude {
        even_mine: bool,
    },
    /// Everything back to how it was before this Claude connected, in one step that can be redone. Refused
    /// with `has_your_changes` when that also takes back something the person did, unless `even_mine`.
    BeforeConnection {
        connection: String,
        even_mine: bool,
    },
    /// Take back one row, or do it again.
    UndoChange {
        row: RowId,
    },
    RedoChange {
        row: RowId,
    },
    /// The project as it was before Claude's first change since "Keep all". For looking only.
    BeforeClaude,
    Assistant(AssistantOrder),

    // ---- Files ----
    /// Opens the Windows file window, then does the same as `Import`. Refused with `no_window` in a
    /// browser; the page then uses its own file field and `address::UPLOAD`.
    PickFiles {
        to: ImportTo,
    },
    Import {
        paths: Vec<String>,
        to: ImportTo,
    },
    /// Ctrl+V: whatever was copied last, here or in another program.
    Paste {
        timeline: TimelineId,
        at: Frames,
        list_only: bool,
    },
    /// Ctrl+C: remember these, and mark the Windows clipboard so that Paste knows which is newest.
    Copy {
        what: editor_core::Clipping,
    },
    /// Choose the new place of a missing file. Others in the same folder are found too.
    FindFile {
        media: MediaId,
        path: Option<String>,
    },
    ShowInFolder {
        path: String,
    },
    /// Open a finished video in the person's own player.
    OpenFile {
        path: String,
    },
    PickFolder,

    // ---- Projects ----
    NewProject {
        name: String,
    },
    OpenProject {
        folder: Option<String>,
    },
    RecentProjects,

    // ---- Background work ----
    /// What the person is looking at, so that it is made ready first. Send it at most 5 times a second.
    LookingAt(LookingAt),
    /// How well the window plays the file itself, after trying it.
    OriginalPlays {
        media: MediaId,
        how: Plays,
    },
    /// The sounds that come with the app.
    Sounds,
    WriteDownWords {
        media: MediaId,
    },
    Export {
        order: ExportOrder,
    },
    CancelJob {
        job: JobId,
    },
    PauseJobs {
        paused: bool,
    },

    /// A line for the log file. Never put what people say in it.
    Log {
        level: String,
        text: String,
    },
    /// Keep a small setting beside the projects, such as the size of a panel. The page can not do this
    /// itself: in the app its address changes at every start, so the browser would forget.
    Remember {
        name: String,
        value: String,
    },
    Recall {
        name: String,
    },
    /// The finished videos of this project, newest first.
    Finished,
    /// Open the window, or bring it to the front.
    ShowWindow,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reply {
    Done,
    Everything(Box<Snapshot>),
    Speech(Box<Speech>),
    Made(Made),
    Review(Vec<ReviewRow>),
    Project(Box<editor_core::Project>),
    Job(JobId),
    /// None: the person closed the window without choosing.
    Folder(Option<String>),
    Recent(Vec<RecentProject>),
    Sounds(Vec<editor_core::LibrarySound>),
    Remembered(Option<String>),
    Finished(Vec<FinishedVideo>),
}

/// Where new files go.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ImportTo {
    /// Only to the media list.
    List,
    /// To the media list. If the project was empty, videos also go on Main, in name order.
    Smart {
        timeline: TimelineId,
    },
    Main {
        timeline: TimelineId,
        at: InsertAt,
    },
    /// A file that does not fit the lane goes to the lane for its kind, at the same time.
    Lane {
        timeline: TimelineId,
        lane: LaneKind,
        at: Frames,
    },
    /// Dropped on the preview: an overlay with its middle here, in parts of the frame.
    Preview {
        timeline: TimelineId,
        at: Frames,
        x: f32,
        y: f32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssistantOrder {
    Pause,
    Continue,
    /// End the running script with nothing changed, and pause.
    Stop,
    /// The answer to "A new Claude wants to use your editor. Allow?"
    Allow {
        connection: String,
    },
    /// Refuse a new connection, or remove one that was allowed.
    Remove {
        connection: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LookingAt {
    pub timeline: TimelineId,
    pub playhead: Frames,
    pub playing: bool,
    /// The part of the timeline in view.
    pub from: Frames,
    pub to: Frames,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Plays {
    /// Jumps take under 100 ms. No preview copy is needed.
    Well,
    /// It plays, but jumps are slow. Use it until the pieces are ready.
    Slowly,
    /// No picture at all.
    Not,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportOrder {
    pub timelines: Vec<TimelineId>,
    /// Without ".mp4". Only used for a single timeline; several use their own names.
    pub name: String,
    pub folder: String,
    pub size: ExportSize,
    /// Leave missing files black instead of refusing.
    pub without_missing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportSize {
    SameAsVideo,
    P1080,
    P720,
    /// Small and quick, for a look at the result: 360 pixels on the short side.
    Preview,
}

/// Words to draw as a picture. The page and the export ask the same code with the same question, so
/// what you see is what you get.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextPicture {
    pub text: String,
    pub look: editor_core::TextLook,
    pub highlight: Option<editor_core::layers::Highlight>,
    /// Where lines wrap, as a part of the frame's width.
    pub widest: f32,
    /// The frame in pixels.
    pub frame_width: u32,
    pub frame_height: u32,
}
