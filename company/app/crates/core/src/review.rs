//! The list in the Changes tab: what Claude did since the person last pressed "Keep all", one row for
//! each thing, so that each can be played and taken back by itself.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::change::{Author, Change, Step};
use crate::check::check;
use crate::command::DROPPED_WITH_SLICE;
use crate::layout::{Layout, lay_out, runs_on};
use crate::library::Library;
use crate::project::*;
use crate::time::Frames;
use crate::words::{clock, shown_words};

/// The titles of the steps made when someone takes back or redoes one row. They do not clear Claude's mark:
/// the row stays, and says that it was taken back.
pub const UNDO_ONE: &str = "Undo one change";
pub const REDO_ONE: &str = "Redo one change";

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
    /// The slices a change of slices is about. Empty for everything else.
    #[serde(default)]
    pub slices: Vec<SliceId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RowKind {
    Cut,
    Added,
    Changed,
    Removed,
    NewTimeline,
}

/// What `rows` needs to know about the project, worked out once for each timeline.
struct Context<'a> {
    project: &'a Project,
    library: &'a Library,
    layouts: HashMap<TimelineId, Layout>,
    /// Live clips that the step being read made new. They are not pieces of something that was there.
    fresh: HashSet<ClipId>,
}

impl Context<'_> {
    fn layout(&mut self, t: &Timeline) -> &Layout {
        self.layouts.entry(t.id).or_insert_with(|| lay_out(t))
    }
}

/// `steps` are the steps in force since the last "Keep all", oldest first.
pub fn rows(project: &Project, library: &Library, steps: &[Step]) -> Vec<ReviewRow> {
    let mut cx = Context {
        project,
        library,
        layouts: HashMap::new(),
        fresh: HashSet::new(),
    };
    let mut found: Vec<ReviewRow> = Vec::new();
    for step in steps {
        cx.fresh = step
            .changes
            .iter()
            .filter_map(|c| match c {
                Change::Clip {
                    before: None,
                    after: Some(after),
                    ..
                } if after.is_live() => Some(after.id),
                _ => None,
            })
            .collect();
        for (place, change) in step.changes.iter().enumerate() {
            let id = RowId {
                step: step.number,
                change: place,
            };
            if step.by == Author::Claude {
                found.extend(rows_for(&mut cx, id, change));
            } else if step.title != UNDO_ONE && step.title != REDO_ONE {
                // What the person changed afterwards is no longer Claude's.
                found.retain(|row| !touches(change, row));
            }
        }
    }
    add_warnings(&mut cx, &mut found);
    found.sort_by_key(|row| (row.timeline, row.at, row.id.step, row.id.change));
    found
}

/// Clips that a new order moved: the rest keep their order among themselves, so they did not move.
pub fn moved<T: Copy + Eq + std::hash::Hash>(before: &[T], after: &[T]) -> Vec<T> {
    let places: HashMap<T, usize> = before.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let both: Vec<(T, usize)> = after
        .iter()
        .filter_map(|id| places.get(id).map(|p| (*id, *p)))
        .collect();
    // The longest run that is in the same order before and after.
    let mut ends: Vec<usize> = Vec::new();
    let mut previous: Vec<Option<usize>> = vec![None; both.len()];
    for (i, (_, place)) in both.iter().enumerate() {
        let length = ends.partition_point(|&e| both[e].1 < *place);
        previous[i] = length.checked_sub(1).map(|l| ends[l]);
        if length == ends.len() {
            ends.push(i);
        } else {
            ends[length] = i;
        }
    }
    let mut stays: HashSet<T> = HashSet::new();
    let mut at = ends.last().copied();
    while let Some(i) = at {
        stays.insert(both[i].0);
        at = previous[i];
    }
    both.into_iter()
        .map(|(id, _)| id)
        .filter(|id| !stays.contains(id))
        .collect()
}

fn touches(change: &Change, row: &ReviewRow) -> bool {
    match change {
        Change::Item { before, after, .. } => {
            row.item.is_some() && before.as_ref().or(after.as_ref()).map(|i| i.id) == row.item
        }
        Change::Clip { before, after, .. } => {
            let Some(id) = after.as_ref().or(before.as_ref()).map(|c| c.id) else {
                return false;
            };
            // Cutting and bringing back keeps the row of a cut, as "Brought back".
            let toggled =
                matches!((before, after), (Some(b), Some(a)) if b.cut.is_some() != a.cut.is_some());
            row.clip == Some(id) && !(toggled && row.kind == RowKind::Cut)
        }
        Change::ClipOrder { before, after, .. } => {
            row.clip.is_some_and(|c| moved(before, after).contains(&c))
        }
        Change::Timeline {
            before: Some(before),
            after: Some(after),
        } if !row.slices.is_empty() => {
            // The person changed one of the slices the row is about.
            row.timeline == after.id
                && row
                    .slices
                    .iter()
                    .any(|s| before.slice(*s) != after.slice(*s))
        }
        Change::Timeline {
            before: Some(before),
            after: Some(after),
        } => {
            row.timeline == after.id
                && before.id == after.id
                && row.clip.is_none()
                && row.item.is_none()
                && row.kind == RowKind::Changed
        }
        _ => false,
    }
}

fn blank(id: RowId, timeline: TimelineId, kind: RowKind, title: String) -> ReviewRow {
    ReviewRow {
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
        slices: Vec::new(),
    }
}

fn rows_for(cx: &mut Context, id: RowId, change: &Change) -> Vec<ReviewRow> {
    let project = cx.project;
    match change {
        Change::Timeline {
            before: None,
            after: Some(after),
        } => {
            let now = project.timeline(after.id);
            let mut row = blank(
                id,
                after.id,
                RowKind::NewTimeline,
                format!(
                    "New edit: {}",
                    now.map_or(after.name.as_str(), |t| t.name.as_str())
                ),
            );
            row.undone = now.is_none();
            row.length = now.map_or(Frames::ZERO, |t| cx.layout(t).length);
            vec![row]
        }
        Change::Timeline {
            before: Some(before),
            after: None,
        } => {
            let mut row = blank(
                id,
                before.id,
                RowKind::Removed,
                format!("Moved the edit {} to the bin", before.name),
            );
            row.undone = project.timeline(before.id).is_some();
            vec![row]
        }
        Change::Timeline {
            before: Some(before),
            after: Some(after),
        } => {
            let said = timeline_change(before, after);
            let mut row = blank(id, after.id, RowKind::Changed, said.unwrap_or_default());
            row.undone = project.timeline(after.id).is_none_or(|t| {
                t.captions != after.captions
                    || t.shape != after.shape
                    || t.fit != after.fit
                    || t.volume != after.volume
                    // Only while it looks as before: a later stretch moves it on without taking this back.
                    || (before.raw != after.raw && t.raw == before.raw)
            });
            if let Some(slices) = slices_change(cx, before, after) {
                row.title = match row.title.is_empty() {
                    true => slices.title,
                    false => format!("{}, {}", row.title, slices.title.to_lowercase()),
                };
                if row.title.starts_with("Changed the edit") {
                    row.kind = RowKind::Changed;
                } else {
                    row.kind = slices.kind;
                }
                row.undone |= slices.undone;
                (row.at, row.length, row.slices) = (slices.at, slices.length, slices.involved);
            }
            if row.title.is_empty() && before.animations != after.animations {
                row.title = match before.animations.len().cmp(&after.animations.len()) {
                    std::cmp::Ordering::Less => "Added an animation",
                    std::cmp::Ordering::Greater => "Removed an animation",
                    std::cmp::Ordering::Equal => "Changed an animation",
                }
                .into();
            }
            if row.title.is_empty() && before.story != after.story {
                row.title = "Changed the story".into();
            }
            if row.title.is_empty() {
                Vec::new()
            } else {
                vec![row]
            }
        }
        Change::Figures { before, after } => {
            let Some(first) = project.timelines.first() else {
                return Vec::new();
            };
            let named = |list: &[crate::creative::Figure], not_in: &[crate::creative::Figure]| {
                list.iter()
                    .find(|f| !not_in.iter().any(|g| g.id == f.id))
                    .map(|f| f.name.clone())
            };
            let title = match (named(after, before), named(before, after)) {
                (Some(name), _) => format!("Made the character {name}"),
                (None, Some(name)) => format!("Removed the character {name}"),
                _ => "Changed a character".to_string(),
            };
            let mut row = blank(id, first.id, RowKind::Changed, title);
            row.undone = project.figures != *after;
            vec![row]
        }
        Change::ProjectName { after, .. } => {
            // A name belongs to the project: the first edit carries the row.
            let Some(first) = project.timelines.first() else {
                return Vec::new();
            };
            let mut row = blank(
                id,
                first.id,
                RowKind::Changed,
                format!("Renamed the project to \"{after}\""),
            );
            row.undone = project.name != *after;
            vec![row]
        }
        Change::Media {
            before: Some(before),
            after: Some(after),
        } => {
            let Some(first) = project.timelines.first() else {
                return Vec::new();
            };
            let mut said: Vec<String> = Vec::new();
            if before.name != after.name {
                said.push(format!(
                    "Renamed the file \"{}\" to \"{}\"",
                    before.name, after.name
                ));
            }
            if before.word_fixes != after.word_fixes {
                said.push(format!("Fixed words in \"{}\"", after.name));
            }
            if said.is_empty() {
                return Vec::new();
            }
            let mut row = blank(id, first.id, RowKind::Changed, said.join(", "));
            row.undone = project.media(after.id) != Some(after.as_ref());
            vec![row]
        }
        Change::Clip {
            timeline,
            before,
            after: Some(after),
        } => clip_row(cx, id, *timeline, before.as_deref(), after)
            .into_iter()
            .collect(),
        Change::ClipOrder {
            timeline,
            before,
            after,
        } => {
            let Some(now) = project.timeline(*timeline) else {
                return Vec::new();
            };
            let live: Vec<ClipId> = moved(before, after)
                .into_iter()
                .filter(|c| now.clip(*c).is_some_and(Clip::is_live))
                .collect();
            let Some(first) = live.first().copied() else {
                return Vec::new();
            };
            let title = if live.len() == 1 {
                format!("Moved {}", clip_name(project, now, first))
            } else {
                format!("Moved {} clips", live.len())
            };
            let mut row = blank(id, *timeline, RowKind::Changed, title);
            row.clip = Some(first);
            row.at = cx
                .layout(now)
                .frame_of(
                    now,
                    first,
                    now.clip(first).map_or(Default::default(), |c| c.start),
                )
                .unwrap_or_default();
            row.length = now.clip(first).map_or(Frames::ZERO, |c| c.length);
            row.words = now
                .clip(first)
                .map(|c| spoken(project, cx.library, now, c))
                .unwrap_or_default();
            // Still where it was put: only when the order is the one this change made.
            row.undone = now
                .main
                .iter()
                .map(|c| c.id)
                .filter(|c| after.contains(c))
                .ne(after.iter().copied().filter(|c| now.clip(*c).is_some()));
            vec![row]
        }
        Change::Item {
            timeline,
            before,
            after,
        } => {
            let Some(now) = project.timeline(*timeline) else {
                return Vec::new();
            };
            let Some(item) = after.as_ref().or(before.as_ref()) else {
                return Vec::new();
            };
            // A cut hands its things to the new piece that holds their moment. Nobody changed them.
            if let (Some(b), Some(a)) = (before, after)
                && only_moved_home(b, a)
            {
                return Vec::new();
            }
            let (kind, word) = match (before, after) {
                (None, _) => (RowKind::Added, "Added"),
                (_, None) => (RowKind::Removed, "Removed"),
                _ => (RowKind::Changed, "Changed"),
            };
            let mut row = blank(
                id,
                *timeline,
                kind,
                format!("{word} {}", name_of(project, &item.what)),
            );
            row.item = Some(item.id);
            row.undone = now.item(item.id).is_none() == after.is_some();
            if let Some(placed) = cx.layout(now).item(item.id) {
                (row.at, row.length) = (placed.from, placed.to - placed.from);
            }
            vec![row]
        }
        _ => Vec::new(),
    }
}

fn clip_row(
    cx: &mut Context,
    id: RowId,
    timeline: TimelineId,
    before: Option<&Clip>,
    after: &Clip,
) -> Option<ReviewRow> {
    let project = cx.project;
    let now = project.timeline(timeline)?;
    let at = |cx: &mut Context| {
        cx.layout(now)
            .frame_of(now, after.id, after.start)
            .unwrap_or_default()
    };
    if let Some(note) = after
        .cut
        .as_ref()
        .filter(|_| before.is_none_or(|b| b.cut.is_none()))
    {
        // Dropping a slice is the slice's own row.
        if note.why == DROPPED_WITH_SLICE {
            return None;
        }
        let reason = if note.why.is_empty() {
            String::new()
        } else {
            format!(", {}", note.why)
        };
        let mut row = blank(
            id,
            timeline,
            RowKind::Cut,
            format!("Cut {:.1} s{reason}", after.length.seconds(now.rate)),
        );
        row.clip = Some(after.id);
        row.length = after.length;
        row.at = at(cx);
        row.undone = now.clip(after.id).is_none_or(Clip::is_live);
        row.words = spoken(project, cx.library, now, after);
        row.also = hidden_with(cx, now, after.id);
        return Some(row);
    }
    if after.cut.is_some() {
        return None;
    }
    let (kind, title) = match before {
        // Pieces made by splitting or cutting a clip show footage that carries on from a neighbour.
        None if continues_a_neighbour(now, after.id, &cx.fresh) => return None,
        None => (
            RowKind::Added,
            format!(
                "Added {}, {:.1} s",
                clip_name(project, now, after.id),
                after.length.seconds(now.rate)
            ),
        ),
        Some(before) if before.cut.is_some() => return None,
        Some(before) => (RowKind::Changed, clip_change(before, after)?),
    };
    let mut row = blank(id, timeline, kind, title);
    row.clip = Some(after.id);
    row.length = after.length;
    row.at = at(cx);
    row.undone = if kind == RowKind::Added {
        now.clip(after.id).is_none_or(|c| !c.is_live())
    } else {
        now.clip(after.id) != Some(after)
    };
    row.words = spoken(project, cx.library, now, after);
    Some(row)
}

/// What changed about how a clip looks and sounds. None when only its length did: a trim shows as a cut.
fn clip_change(before: &Clip, after: &Clip) -> Option<String> {
    let mut said: Vec<String> = Vec::new();
    if before.speed_percent != after.speed_percent {
        let word = if after.speed_percent > before.speed_percent {
            "Sped up"
        } else {
            "Slowed down"
        };
        said.push(format!("{word} to {}%", after.speed_percent));
    }
    if before.framing != after.framing {
        said.push(format!("Reframed, {:.1}x", after.framing.scale));
    }
    if before.muted != after.muted {
        said.push(if after.muted {
            "Muted".into()
        } else {
            "Sound back on".into()
        });
    } else if before.volume != after.volume {
        said.push(format!("Volume {}%", after.volume));
    }
    if before.fade_in != after.fade_in || before.fade_out != after.fade_out {
        said.push("Changed fades".into());
    }
    if before.sound_early != after.sound_early {
        said.push("Sound leads the picture".into());
    }
    if before.fit != after.fit {
        said.push("Changed how it fits the frame".into());
    }
    (!said.is_empty()).then(|| said.join(", "))
}

fn timeline_change(before: &Timeline, after: &Timeline) -> Option<String> {
    let mut said: Vec<&str> = Vec::new();
    for (changed, what) in [
        (before.shape != after.shape, "shape"),
        (before.fit != after.fit, "fit"),
        (before.volume != after.volume, "volume"),
        (before.even_loudness != after.even_loudness, "even loudness"),
        (before.captions != after.captions, "captions"),
        (before.name != after.name, "name"),
    ] {
        if changed {
            said.push(what);
        }
    }
    let settings = (!said.is_empty()).then(|| format!("Changed the edit's {}", said.join(", ")));
    match (settings, raw_change(before, after)) {
        (Some(settings), Some(raw)) => Some(format!("{settings}, {}", raw.to_lowercase())),
        (settings, raw) => settings.or(raw),
    }
}

/// Where the raw footage starts now. Without a row for it, moving it up (Claude finishing a stretch)
/// would be a change nobody sees in "What Claude changed".
fn raw_change(before: &Timeline, after: &Timeline) -> Option<String> {
    if before.raw == after.raw {
        return None;
    }
    if before.raw.len() != after.raw.len() {
        return Some(match after.raw.len() > before.raw.len() {
            true => "Added raw footage".into(),
            false => "Took raw footage away".into(),
        });
    }
    let (was, now) = before
        .raw
        .iter()
        .zip(&after.raw)
        .find(|(was, now)| was != now)?;
    Some(match now.span.from >= was.span.from {
        true => format!("Raw footage now starts at {}", clock(now.span.from)),
        false => format!("Raw footage starts again at {}", clock(now.span.from)),
    })
}

/// Whether two versions of an item differ only in which piece of a split clip they are tied to.
fn only_moved_home(a: &Item, b: &Item) -> bool {
    let home = |item: &Item| {
        let blank = |anchor: Anchor| match anchor {
            Anchor::Moment { at, .. } => Anchor::Moment {
                clip: ClipId(0),
                at,
            },
            other => other,
        };
        let end = match item.end {
            End::At(anchor) => End::At(blank(anchor)),
            other => other,
        };
        Item {
            start: blank(item.start),
            end,
            ..item.clone()
        }
    };
    home(a) == home(b)
}

/// New footage that carries on from the piece before or after it was made by splitting, not added.
/// Two new clips that follow each other are both added: only an old clip can have been split.
fn continues_a_neighbour(t: &Timeline, id: ClipId, fresh: &HashSet<ClipId>) -> bool {
    let Some(i) = t.main.iter().position(|c| c.id == id) else {
        return false;
    };
    let was_there = |c: &Clip| !fresh.contains(&c.id);
    let before = i.checked_sub(1).and_then(|p| t.main.get(p));
    let after = t.main.get(i + 1);
    before.is_some_and(|b| was_there(b) && runs_on(b, &t.main[i], t.rate))
        || after.is_some_and(|a| was_there(a) && runs_on(&t.main[i], a, t.rate))
}

/// The things on a cut piece that went with it: "Also hides zoom 1.4x and text "Wait"".
fn hidden_with(cx: &mut Context, t: &Timeline, clip: ClipId) -> Option<String> {
    let project = cx.project;
    let layout = cx.layout(t);
    let tied = |a: &Anchor| matches!(a, Anchor::Moment { clip: c, .. } if *c == clip);
    let names: Vec<String> = t
        .items
        .iter()
        .filter(|i| tied(&i.start) && layout.item(i.id).is_none())
        .map(|i| name_of(project, &i.what))
        .collect();
    match names.len() {
        0 => None,
        1..=3 => Some(format!("Also hides {}", names.join(" and "))),
        n => Some(format!("Also hides {n} things on it")),
    }
}

/// Puts what `check` found next to the row it is about.
fn add_warnings(cx: &mut Context, found: &mut [ReviewRow]) {
    let mut warnings: HashMap<TimelineId, Vec<crate::check::Warning>> = HashMap::new();
    for row in found.iter_mut().filter(|r| !r.undone) {
        let Some(t) = cx.project.timeline(row.timeline) else {
            continue;
        };
        if let std::collections::hash_map::Entry::Vacant(e) = warnings.entry(t.id) {
            let layout = cx.layout(t).clone();
            e.insert(check(cx.project, cx.library, t, &layout));
        }
        let near = |w: &crate::check::Warning| w.at.0.abs_diff(row.at.0) <= 1;
        let about = |w: &&crate::check::Warning| match row.kind {
            RowKind::Cut => near(w),
            _ => {
                (row.clip.is_some() && w.clip == row.clip)
                    || (row.item.is_some() && w.item == row.item)
            }
        };
        row.warning = warnings[&t.id]
            .iter()
            .find(about)
            .map(|w| w.message.clone());
    }
}

fn clip_name(project: &Project, t: &Timeline, id: ClipId) -> String {
    let media = t
        .clip(id)
        .and_then(Clip::media)
        .and_then(|m| project.media(m));
    media.map_or("a clip".to_string(), |m| {
        format!(
            "{} at {}",
            m.name,
            t.clip(id).map_or(String::new(), |c| clock(c.start))
        )
    })
}

fn spoken(project: &Project, library: &Library, t: &Timeline, clip: &Clip) -> String {
    let Some(id) = clip.media() else {
        return String::new();
    };
    let (Some(media), Some(speech)) = (project.media(id), library.speech.get(&id)) else {
        return String::new();
    };
    let words = shown_words(media, speech, clip.start, clip.end(t.rate));
    words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// What to call a thing on a lane: "boom.wav", "zoom 1.4x", "text \"Wait\"".
pub fn name_of(project: &Project, what: &What) -> String {
    match what {
        What::Picture { media, .. } | What::Sound { media, .. } => project
            .media(*media)
            .map_or("a missing file".into(), |m| m.name.clone()),
        What::Text { text, .. } => format!("text \"{text}\""),
        What::Zoom { amount, .. } => format!("zoom {amount:.2}x"),
        What::Flash { .. } => "flash".into(),
        What::Shake { .. } => "shake".into(),
        What::Black { .. } => "black".into(),
        What::Grey => "black and white".into(),
        What::Cover { .. } => "blurred box".into(),
        What::Split { cells, .. } => format!("split screen of {}", cells.len()),
        What::Character { figure, .. } => project
            .figures
            .iter()
            .find(|f| f.id == *figure)
            .map_or("a character".into(), |f| format!("character {}", f.name)),
        What::Prop { kind, .. } => format!("{kind:?} drawing").to_lowercase(),
        What::Chat { lines, log, .. } => match (lines.len(), log) {
            (0, _) => "chat".into(),
            (n, None) => format!("chat of {n} lines"),
            (n, Some(_)) => format!("chat of {n} lines and the recording's chat"),
        },
    }
}

/// What a change of the slices of one edit says, as one row.
struct SlicesSaid {
    title: String,
    kind: RowKind,
    at: Frames,
    length: Frames,
    undone: bool,
    involved: Vec<SliceId>,
}

fn slices_change(cx: &mut Context, before: &Timeline, after: &Timeline) -> Option<SlicesSaid> {
    // (what happened, the slices it happened to), in the order they are said.
    let mut what: Vec<(&str, Vec<&Slice>)> = Vec::new();
    fn note<'a>(what: &mut Vec<(&'static str, Vec<&'a Slice>)>, word: &'static str, s: &'a Slice) {
        match what.iter_mut().find(|(w, _)| *w == word) {
            Some((_, list)) => list.push(s),
            None => what.push((word, vec![s])),
        }
    }
    let mut involved: Vec<SliceId> = Vec::new();
    for now in &after.slices {
        let Some(was) = before.slice(now.id) else {
            note(&mut what, "Listed", now);
            involved.push(now.id);
            continue;
        };
        let word = match (was.state, now.state) {
            (a, b) if a == b => None,
            // Footage put in a slice makes it a draft by itself.
            (SliceState::Idea | SliceState::Kept, SliceState::Draft) => None,
            (_, SliceState::Dropped) => Some("Dropped"),
            (SliceState::Dropped, _) => Some("Brought back"),
            (_, SliceState::Good) => Some("Marked good"),
            (SliceState::Good, _) => Some("Opened again"),
            (_, SliceState::Kept) => Some("Kept"),
            _ => Some("Changed"),
        };
        let mut said = false;
        if let Some(word) = word {
            note(&mut what, word, now);
            said = true;
        }
        if was.name != now.name || was.why != now.why {
            note(&mut what, "Reworded", now);
            said = true;
        }
        if said {
            involved.push(now.id);
        }
    }
    // The slices that stayed, in the order they had before: did any change place?
    let kept: Vec<SliceId> = before
        .slices
        .iter()
        .map(|s| s.id)
        .filter(|id| after.slice(*id).is_some())
        .collect();
    let now_order: Vec<SliceId> = after
        .slices
        .iter()
        .map(|s| s.id)
        .filter(|id| before.slice(*id).is_some())
        .collect();
    for id in moved(&kept, &now_order) {
        if let Some(s) = after.slice(id) {
            note(&mut what, "Moved", s);
            if !involved.contains(&id) {
                involved.push(id);
            }
        }
    }
    if what.is_empty() {
        return None;
    }
    let said: Vec<String> = what
        .iter()
        .map(|(word, list)| match list.as_slice() {
            [one] => format!("{word} \"{}\"", one.name),
            many => format!("{word} {} moments", many.len()),
        })
        .collect();
    let kind = match what.as_slice() {
        [("Listed", _)] => RowKind::Added,
        [("Dropped", _)] => RowKind::Removed,
        _ => RowKind::Changed,
    };
    let now = cx.project.timeline(after.id);
    // Taken back: a listed slice is gone, or a changed one has its old state, words or place again. A
    // later change of the same slice (kept after it was listed) does not take this one back.
    let undone = now.is_none_or(|t| {
        involved.iter().any(|id| {
            let (was, is) = (before.slice(*id), t.slice(*id));
            match (was, after.slice(*id), is) {
                (None, Some(_), is) => is.is_none(),
                (Some(was), Some(made), Some(is)) => {
                    (was.state != made.state && is.state == was.state)
                        || ((&was.name, &was.why) != (&made.name, &made.why)
                            && (&is.name, &is.why) == (&was.name, &was.why))
                }
                _ => true,
            }
        })
    });
    let (mut at, mut length) = (Frames::ZERO, Frames::ZERO);
    if let Some(t) = now {
        let layout = cx.layout(t);
        let stretch = involved.iter().find_map(|id| layout.slice(t, *id));
        if let Some(stretch) = stretch {
            (at, length) = (stretch.from, stretch.to - stretch.from);
        }
    }
    Some(SlicesSaid {
        title: said.join(", "),
        kind,
        at,
        length,
        undone,
        involved,
    })
}
