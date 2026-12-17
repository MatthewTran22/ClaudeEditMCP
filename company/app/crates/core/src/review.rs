//! The list in the Changes tab: what Claude did since the person last pressed "Keep all", one row for
//! each thing, so that each can be played and taken back by itself.

use serde::{Deserialize, Serialize};

use crate::change::{Author, Change, Step};
use crate::layout::{Layout, lay_out};
use crate::library::Library;
use crate::project::*;
use crate::time::Frames;
use crate::words::shown_words;

/// One change in one step. Stays the same for as long as the step exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RowId {
    pub step: u64,
    pub change: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewRow {
    pub id: RowId,
    pub timeline: TimelineId,
    /// What to mark yellow. Both empty for a change of the whole timeline.
    pub clip: Option<ClipId>,
    pub item: Option<ItemId>,
    pub kind: RowKind,
    /// Where it is now. For a cut, the join.
    pub at: Frames,
    /// For a cut, how much is gone. Otherwise how long the thing lasts.
    pub length: Frames,
    /// "Cut 4.6 s, repeats herself"
    pub title: String,
    /// The words it is about.
    pub words: String,
    /// "May lose the joke"
    pub warning: Option<String>,
    /// The person took it back. The row stays, with "Cut again".
    pub undone: bool,
    /// "Also removes the zoom on it"
    pub also: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RowKind {
    Cut,
    Added,
    Changed,
    Removed,
    NewTimeline,
}

/// `steps` are the steps in force since the last "Keep all", oldest first.
///
/// For the core engineer: changes to whole clips (speed, framing, order) and warnings are still missing.
pub fn rows(project: &Project, library: &Library, steps: &[Step]) -> Vec<ReviewRow> {
    let mut found: Vec<ReviewRow> = Vec::new();
    for step in steps {
        for (place, change) in step.changes.iter().enumerate() {
            let id = RowId { step: step.number, change: place };
            if step.by == Author::Claude {
                found.extend(row_for(project, library, id, change));
            } else {
                // What the person changed afterwards is no longer Claude's.
                found.retain(|row| !touches(change, row));
            }
        }
    }
    found.sort_by_key(|row| (row.timeline, row.at));
    found
}

fn touches(change: &Change, row: &ReviewRow) -> bool {
    match change {
        Change::Item { before, .. } => row.item.is_some() && before.as_ref().map(|i| i.id) == row.item,
        Change::Clip { before: Some(before), after: Some(after), .. } => {
            // Bringing a cut back keeps its row, as "Brought back".
            before.cut.is_none() && after.cut.is_none() && row.clip == Some(after.id)
        }
        _ => false,
    }
}

fn row_for(project: &Project, library: &Library, id: RowId, change: &Change) -> Option<ReviewRow> {
    let empty = |timeline, kind, title| ReviewRow {
        id,
        timeline,
        clip: None,
        item: None,
        kind,
        at: Frames::ZERO,
        length: Frames::ZERO,
        title,
        words: String::new(),
        warning: None,
        undone: false,
        also: None,
    };
    match change {
        Change::Timeline { before: None, after: Some(after) } => {
            let now = project.timeline(after.id)?;
            Some(ReviewRow { length: lay_out(now).length, ..empty(after.id, RowKind::NewTimeline, format!("New edit: {}", now.name)) })
        }
        Change::Clip { timeline, before, after: Some(after) } => {
            let note = after.cut.as_ref().filter(|_| before.as_ref().is_none_or(|b| b.cut.is_none()))?;
            let now = project.timeline(*timeline)?;
            let seconds = after.length.seconds(now.rate);
            let reason = if note.why.is_empty() { String::new() } else { format!(", {}", note.why) };
            let mut row = empty(*timeline, RowKind::Cut, format!("Cut {seconds:.1} s{reason}"));
            row.clip = Some(after.id);
            row.length = after.length;
            row.at = lay_out(now).frame_of(now, after.id, after.start).unwrap_or_default();
            row.undone = now.clip(after.id).is_none_or(Clip::is_live);
            row.words = spoken(project, library, now, after);
            Some(row)
        }
        Change::Item { timeline, before, after } => {
            let now = project.timeline(*timeline)?;
            let item = after.as_ref().or(before.as_ref())?;
            let (kind, word) = match (before, after) {
                (None, _) => (RowKind::Added, "Added"),
                (_, None) => (RowKind::Removed, "Removed"),
                _ => (RowKind::Changed, "Changed"),
            };
            let mut row = empty(*timeline, kind, format!("{word} {}", name_of(project, &item.what)));
            row.item = Some(item.id);
            row.undone = now.item(item.id).is_none() == after.is_some();
            let layout: Layout = lay_out(now);
            if let Some(placed) = layout.item(item.id) {
                (row.at, row.length) = (placed.from, placed.to - placed.from);
            }
            Some(row)
        }
        _ => None,
    }
}

fn spoken(project: &Project, library: &Library, t: &Timeline, clip: &Clip) -> String {
    let Some(id) = clip.media() else { return String::new() };
    let (Some(media), Some(speech)) = (project.media(id), library.speech.get(&id)) else { return String::new() };
    let words = shown_words(media, speech, clip.start, clip.end(t.rate));
    words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
}

/// What to call a thing on a lane: "boom.wav", "zoom 1.4x", "text \"Wait\"".
pub fn name_of(project: &Project, what: &What) -> String {
    match what {
        What::Picture { media, .. } | What::Sound { media, .. } => project.media(*media).map_or("a missing file".into(), |m| m.name.clone()),
        What::Text { text, .. } => format!("text \"{text}\""),
        What::Zoom { amount, .. } => format!("zoom {amount:.2}x"),
        What::Flash { .. } => "flash".into(),
        What::Shake { .. } => "shake".into(),
        What::Black { .. } => "black".into(),
        What::Grey => "black and white".into(),
        What::Cover { .. } => "blurred box".into(),
    }
}
