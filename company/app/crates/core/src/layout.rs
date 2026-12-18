//! Where everything is on a timeline. Worked out after every edit, never saved.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::project::*;
use crate::time::{Frames, Rate, Ticks};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    /// The live clips in playing order. Use `Layout::clip_at` to find one by time.
    pub clips: Vec<PlacedClip>,
    /// Where each entry of `main` starts, cut ones too: a cut piece sits at the join it left.
    pub starts: Vec<Frames>,
    /// Places where footage is missing, in order.
    pub joins: Vec<Join>,
    /// Items that show, in the order of `Timeline::items`. Those whose moment is cut are missing.
    pub items: Vec<PlacedItem>,
    /// The main lane alone.
    pub main_length: Frames,
    /// Music does not make an edit longer, unless there is nothing else.
    pub length: Frames,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlacedClip {
    pub id: ClipId,
    pub from: Frames,
    pub to: Frames,
    /// Its place in `Timeline::main`.
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlacedItem {
    pub id: ItemId,
    pub from: Frames,
    pub to: Frames,
    /// Its place in `Timeline::items`.
    pub index: usize,
    /// The row it really gets, 0 at the bottom. Moved up if two things want the same place.
    pub row: u8,
}

/// A place where one or more cut pieces sit between live clips.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Join {
    pub at: Frames,
    pub pieces: Vec<ClipId>,
    /// How much time is gone.
    pub length: Frames,
}

/// A part of an edit, on the timeline: from `from` up to, not including, `to`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stretch {
    pub from: Frames,
    pub to: Frames,
}

/// Rows a lane can have.
pub const MOST_ROWS: u8 = 4;

/// Whether `b` shows the footage right after `a`, at the same speed.
pub fn runs_on(a: &Clip, b: &Clip, rate: Rate) -> bool {
    let apart = (a.end(rate) - b.start).0.abs();
    matches!(a.source, Source::Media(_))
        && a.source == b.source
        && a.speed_percent == b.speed_percent
        && apart < rate.one_frame().0 / 4
}

impl Layout {
    /// `frame_of_anchor` for many anchors in a row: the table of clips is made once.
    pub fn resolver<'a>(&'a self, t: &'a Timeline) -> impl Fn(&Anchor) -> Option<Frames> + 'a {
        let places: HashMap<ClipId, usize> =
            t.main.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
        move |anchor| resolve(t, self, &places, anchor).map(|(frame, _)| frame)
    }

    /// The frame an anchor is at, or None if its clip is gone. A cut moment is the join.
    pub fn frame_of_anchor(&self, t: &Timeline, anchor: &Anchor) -> Option<Frames> {
        let places: HashMap<ClipId, usize> =
            t.main.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
        resolve(t, self, &places, anchor).map(|(frame, _)| frame)
    }
}

pub fn lay_out(t: &Timeline) -> Layout {
    let mut layout = lay_out_main(t);
    let now = layout.main_length;
    place_items(t, &mut layout);
    let ends = |music: bool| {
        layout
            .items
            .iter()
            .filter(move |p| music || t.items[p.index].lane != LaneKind::Music)
            .map(|p| p.to)
            .max()
    };
    layout.length = now.max(ends(false).unwrap_or_default());
    if layout.length == Frames::ZERO {
        layout.length = ends(true).unwrap_or_default();
    }
    layout
}

/// The main lane alone: `items` stays empty and `length` is the main lane's. Much cheaper than `lay_out`
/// on an edit with many labels and sounds, for a question that is only about the footage.
pub fn lay_out_main(t: &Timeline) -> Layout {
    let mut layout = Layout::default();
    let mut now = Frames::ZERO;
    for (index, clip) in t.main.iter().enumerate() {
        layout.starts.push(now);
        if clip.is_live() {
            layout.clips.push(PlacedClip {
                id: clip.id,
                from: now,
                to: now + clip.length,
                index,
            });
            now = now + clip.length;
            continue;
        }
        match layout.joins.last_mut() {
            Some(join) if join.at == now => {
                join.pieces.push(clip.id);
                join.length = join.length + clip.length;
            }
            _ => layout.joins.push(Join {
                at: now,
                pieces: vec![clip.id],
                length: clip.length,
            }),
        }
    }
    layout.main_length = now;
    layout.length = now;
    layout
}

fn place_items(t: &Timeline, layout: &mut Layout) {
    let places: HashMap<ClipId, usize> =
        t.main.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
    let mut placed = Vec::new();
    for (index, item) in t.items.iter().enumerate() {
        let Some((from, missed)) = resolve(t, layout, &places, &item.start) else {
            continue;
        };
        // A sound made for a moment makes no sense once that moment is gone. A title or picture that
        // reaches past the cut is kept, and starts at the join.
        if missed > Frames::ZERO && matches!(item.what, What::Sound { .. }) {
            continue;
        }
        let to = match &item.end {
            End::After(length) => from + *length - missed,
            End::At(anchor) => match resolve(t, layout, &places, anchor) {
                Some((to, _)) => to,
                None => continue,
            },
        };
        if to > from {
            placed.push(PlacedItem {
                id: item.id,
                from,
                to,
                index,
                row: item.row.min(MOST_ROWS - 1),
            });
        }
    }
    // Earlier items keep their row; later ones step up until there is room.
    let mut order: Vec<usize> = (0..placed.len()).collect();
    order.sort_by_key(|&i| (placed[i].from, placed[i].id));
    let mut busy_until: HashMap<(LaneKind, u8), Frames> = HashMap::new();
    for i in order {
        let lane = t.items[placed[i].index].lane;
        let free = |row: &u8| {
            busy_until
                .get(&(lane, *row))
                .is_none_or(|end| *end <= placed[i].from)
        };
        let wish = placed[i].row;
        let row = (wish..MOST_ROWS).chain(0..wish).find(free).unwrap_or(wish);
        placed[i].row = row;
        busy_until.insert((lane, row), placed[i].to);
    }
    layout.items = placed;
}

/// The frame of an anchor. If its moment is cut, that is the join, with how much of the cut came
/// after the moment.
fn resolve(
    t: &Timeline,
    layout: &Layout,
    places: &HashMap<ClipId, usize>,
    anchor: &Anchor,
) -> Option<(Frames, Frames)> {
    let (clip, at) = match anchor {
        Anchor::Timeline(frame) => return Some((*frame, Frames::ZERO)),
        Anchor::Moment { clip, at } => (clip, at),
    };
    let i = *places.get(clip)?;
    let offset = t.main[i]
        .offset_of(*at, t.rate)
        .clamp(Frames::ZERO, t.main[i].length);
    if t.main[i].is_live() {
        return Some((layout.starts[i] + offset, Frames::ZERO));
    }
    let mut missed = t.main[i].length - offset;
    for pair in t.main[i..].windows(2) {
        if pair[1].is_live() || !runs_on(&pair[0], &pair[1], t.rate) {
            break;
        }
        missed = missed + pair[1].length;
    }
    Some((layout.starts[i], missed))
}

impl Layout {
    /// The live clip on screen at a frame.
    pub fn clip_at(&self, frame: Frames) -> Option<&PlacedClip> {
        let after = self.clips.partition_point(|c| c.from <= frame);
        self.clips
            .get(after.checked_sub(1)?)
            .filter(|c| frame < c.to)
    }

    pub fn clip(&self, id: ClipId) -> Option<&PlacedClip> {
        self.clips.iter().find(|c| c.id == id)
    }

    pub fn item(&self, id: ItemId) -> Option<&PlacedItem> {
        self.items.iter().find(|i| i.id == id)
    }

    /// Where a slice plays: from its first live clip to the end of its last. None when nothing of it
    /// plays. Its clips sit together on Main, so nothing of another slice is in between.
    pub fn slice(&self, t: &Timeline, slice: SliceId) -> Option<Stretch> {
        let mut of_it = self
            .clips
            .iter()
            .filter(|p| t.main[p.index].slice == Some(slice));
        let first = of_it.next()?;
        let last = of_it.next_back().unwrap_or(first);
        Some(Stretch {
            from: first.from,
            to: last.to,
        })
    }

    /// The footage on screen at a frame: which clip, and which moment on its own clock.
    pub fn footage_at(&self, t: &Timeline, frame: Frames) -> Option<(ClipId, Ticks)> {
        let placed = self.clip_at(frame)?;
        Some((
            placed.id,
            t.main[placed.index].footage_at(frame - placed.from, t.rate),
        ))
    }

    /// The frame where a moment of a clip shows. For a cut piece, the join it left.
    pub fn frame_of(&self, t: &Timeline, clip: ClipId, at: Ticks) -> Option<Frames> {
        let i = t.main.iter().position(|c| c.id == clip)?;
        let offset = t.main[i]
            .offset_of(at, t.rate)
            .clamp(Frames::ZERO, t.main[i].length);
        Some(if t.main[i].is_live() {
            self.starts[i] + offset
        } else {
            self.starts[i]
        })
    }

    /// The anchor a new item should get at this frame: the footage under it, or the timeline itself
    /// for music and where there is no footage.
    pub fn anchor_at(&self, t: &Timeline, frame: Frames, lane: LaneKind) -> Anchor {
        match self.footage_at(t, frame) {
            Some((clip, at)) if lane != LaneKind::Music => Anchor::Moment { clip, at },
            _ => Anchor::Timeline(frame.max(Frames::ZERO)),
        }
    }
}
