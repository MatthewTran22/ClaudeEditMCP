use editor_core::{Author, Change, Facts, HeardPart, MediaId, SliceId, TimelineId};
use serde::{Deserialize, Serialize};

use crate::state::*;

/// What the engine tells every open page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Event {
    /// An edit, an undo or a redo. Play `changes` with `editor_core::change::play`.
    Changed {
        version: u64,
        by: Author,
        title: String,
        changes: Vec<Change>,
        next_id: u32,
        history: History,
        notes: Vec<String>,
    },
    /// Another project was opened, or too much changed at once: ask for `Everything`.
    Reopened,

    Heard {
        media: MediaId,
        part: HeardPart,
    },
    Facts {
        media: MediaId,
        facts: Facts,
    },
    /// A file got further: more pictures, waves, pieces or words, or it went missing.
    Media(MediaStatus),
    Jobs(Vec<Job>),
    Saved(SaveState),
    Assistant(AssistantStatus),

    // ---- Files dragged over the window. Places are in page pixels. ----
    FilesOver {
        x: f64,
        y: f64,
        names: Vec<String>,
    },
    FilesLeft,
    FilesDropped {
        x: f64,
        y: f64,
        paths: Vec<String>,
    },

    /// One line in the middle of the tools row, for 6 seconds.
    Notice {
        text: String,
        can_undo: bool,
    },
    /// Asked for by the command line or a test: show this timeline.
    Show {
        timeline: TimelineId,
    },
    /// Claude asks to put this slice, or the whole edit, in front of the person. It never starts
    /// playing by itself: only a press on Play does.
    Watch {
        timeline: TimelineId,
        slice: Option<SliceId>,
    },
    /// A preview got further: made, ready or failed.
    Preview(Preview),
}
