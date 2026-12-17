//! What keys, buttons and menus do to the timeline. The panels use these too, so every way to do a
//! thing does the same thing.

use editor_core::library::Span;
use editor_core::{
    ClipId, Command, Edge, Frames, InsertAt, SliceChange, SliceId, SliceState, Ticks, Timeline,
};
use editor_ui_state::{Selection, editor};
use leptos::prelude::*;

use crate::viewport;

/// Split the chosen clips at the playhead, or the Main clip under it when none is chosen.
pub fn split() {
    let e = editor();
    let t = e.timeline.get_untracked();
    let at = e.playhead.get_untracked();
    let layout = e.layout.read_untracked();
    let chosen = e.selection.read_untracked().clips.clone();
    let mut commands = Vec::new();
    let mut cut = |clip: ClipId| {
        let c = t.clip(clip)?;
        let placed = layout.clip(clip)?;
        if at <= placed.from || at >= placed.to {
            return None;
        }
        commands.push(Command::Split {
            clip,
            at: c.footage_at(at - placed.from, t.rate),
        });
        Some(())
    };
    if chosen.is_empty() {
        if let Some(under) = layout.clip_at(at) {
            cut(under.id);
        }
    } else {
        // Later clips first: a split changes nothing before it.
        for clip in chosen.into_iter().rev() {
            cut(clip);
        }
    }
    if !commands.is_empty() {
        e.edit("Split", commands);
    }
}

/// Delete what is chosen. Main closes up unless `leave_gap`. What goes is worked out in `remove`.
pub fn delete(leave_gap: bool) {
    let e = editor();
    let s = e.selection.get_untracked();
    let t = e.timeline.get_untracked();
    let captions = e.captions.get_untracked();
    if let Some(removal) = crate::remove::plan(&s, &t, &captions, leave_gap) {
        e.edit("Delete", removal.commands);
        e.selection.set(Selection::default());
    }
}

/// Take the part of the clip under the playhead that is left (or right) of it out of the reel.
pub fn remove_side(left: bool) {
    let e = editor();
    let t = e.timeline.get_untracked();
    let at = e.playhead.get_untracked();
    let layout = e.layout.read_untracked();
    let Some(placed) = layout.clip_at(at) else {
        return;
    };
    let clip = &t.main[placed.index];
    let here = clip.footage_at(at - placed.from, t.rate);
    let span = if left {
        Span {
            from: clip.start,
            to: here,
        }
    } else {
        Span {
            from: here,
            to: clip.end(t.rate),
        }
    };
    if span.to > span.from {
        e.edit(
            if left { "Remove left" } else { "Remove right" },
            vec![Command::Cut {
                clip: clip.id,
                spans: vec![span],
                why: String::new(),
            }],
        );
    }
}

/// "Add to reel": the chosen stretch of raw footage goes to the end of the reel, and the raw footage
/// then starts where that stretch ends. The playhead goes to the start of what is new.
pub fn add_to_reel() {
    let e = editor();
    let Some((media, span)) = e.selection.get_untracked().raw else {
        return;
    };
    let start = e.layout.read_untracked().length;
    let timeline = e.open_timeline.get_untracked();
    e.edit(
        "Add to reel",
        editor_core::add_to_reel(timeline, media, span, InsertAt::End, None),
    );
    e.selection.update(|s| s.raw = None);
    e.seek(start);
}

/// Put the footage of the chosen clips after the raw footage instead. The engine refuses while
/// something is tied to one of them, and says so.
pub fn make_raw() {
    let e = editor();
    let clips = e.selection.get_untracked().clips;
    if clips.is_empty() {
        return;
    }
    e.edit("Make raw footage", vec![Command::MakeRaw { clips }]);
}

pub fn select_all() {
    let e = editor();
    let t = e.timeline.get_untracked();
    let layout = e.layout.read_untracked();
    e.choose(Selection {
        clips: layout.clips.iter().map(|c| c.id).collect(),
        items: t.items.iter().map(|i| i.id).collect(),
        // The captions are chosen too, so Delete after Ctrl+A leaves nothing drawn.
        whole: (t.captions.on && !e.captions.read_untracked().is_empty()).then_some(
            editor_ui_state::Whole::Lane(editor_core::LaneKind::Captions),
        ),
        ..Selection::default()
    });
}

/// Zoom around the playhead, or the middle of the lanes.
pub fn zoom_in() {
    zoom(2.0);
}

pub fn zoom_out() {
    zoom(0.5);
}

fn zoom(factor: f64) {
    let e = editor();
    let strip = e.strip.get_untracked();
    let view = e.view.get_untracked();
    let x = playhead_x(&view);
    let next = viewport::zoom(&view, &strip, factor, x);
    // Zoomed all the way out is Fit, which follows the reel as it grows.
    let fitted = next.pixels_per_frame <= strip.fit(view.width).0;
    e.view.set(next);
    crate::FITTED.with(|f| f.set(fitted));
}

/// Zooms keep the playhead where it is, or the middle when it is out of view.
fn playhead_x(view: &editor_ui_state::View) -> f64 {
    let x = view.x_of(editor().playhead.get_untracked().0 as f64);
    if (0.0..=view.width).contains(&x) {
        x
    } else {
        view.width / 2.0
    }
}

/// Where the zoom slider is, 0 at Fit and 100 at the closest zoom.
pub fn zoom_level() -> f64 {
    let e = editor();
    let view = e.view.get();
    viewport::level_of(&view, &e.strip.read())
}

/// The zoom slider was moved.
pub fn zoom_to_level(level: f64) {
    let e = editor();
    let strip = e.strip.get_untracked();
    let view = e.view.get_untracked();
    let factor = viewport::pixels_per_frame_at(&view, &strip, level) / view.pixels_per_frame;
    e.view
        .set(viewport::zoom(&view, &strip, factor, playhead_x(&view)));
    crate::FITTED.with(|f| f.set(level <= 0.0));
}

/// "Do this stretch again": the raw footage goes back to where the stretch began, and the stretch opens,
/// so it is gone through once more. Its clips stay until they are changed. None for a stretch that was
/// not made from raw footage.
pub fn stretch_again(t: &Timeline, slice: SliceId) -> Option<Vec<Command>> {
    let (media, span) = t.slice(slice)?.source?;
    Some(vec![
        Command::ChangeSlice {
            slice,
            to: SliceChange {
                name: None,
                why: None,
                state: Some(SliceState::Draft),
            },
        },
        Command::UseRaw {
            timeline: t.id,
            to: span.from,
            media: Some(media),
        },
    ])
}

/// A new, empty edit, opened as soon as it exists.
pub fn new_edit() {
    let e = editor();
    let taken = e.project.read_untracked().timelines.len();
    let request = editor_messages::Request::Edit {
        title: "New edit".into(),
        commands: vec![Command::NewTimeline {
            name: format!("Edit {}", taken + 1),
            shape: None,
        }],
    };
    leptos::task::spawn_local(async move {
        if let Some(editor_messages::Reply::Made(made)) = e.ask_or_tell(request).await
            && let Some(id) = made.timelines.first()
        {
            e.open_timeline.set(*id);
        }
    });
}

/// All of the reel and the raw footage in view.
pub fn zoom_fit() {
    let e = editor();
    let strip = e.strip.get_untracked();
    e.view.update(|v| *v = v.fit(&strip));
    crate::FITTED.with(|f| f.set(true));
}

/// Move the playhead to the previous or next join of the reel, or its start and end.
pub fn step_join(forward: bool) {
    let e = editor();
    let layout = e.layout.read_untracked();
    let at = e.playhead.get_untracked();
    let joins = layout
        .clips
        .iter()
        .flat_map(|c| [c.from, c.to])
        .chain([Frames::ZERO, layout.length]);
    let to = if forward {
        joins.filter(|j| *j > at).min()
    } else {
        joins.filter(|j| *j < at).max()
    };
    if let Some(to) = to {
        drop(layout);
        e.seek(to);
    }
}

// ---- Pure parts of the mouse, so that they can be tested without a page ----

/// The Main command for dragging the edge of a clip by `frames`. `to` is on the clip's own clock.
pub fn trim_by(t: &Timeline, clip: ClipId, edge: Edge, frames: i64) -> Option<Command> {
    let c = t.clip(clip)?;
    let at = match edge {
        Edge::Start => c.footage_at(Frames(frames.min(c.length.0 - 1)), t.rate),
        Edge::End => c.footage_at(Frames((c.length.0 + frames).max(1)), t.rate),
    };
    Some(Command::Trim {
        clip,
        edge,
        to: at.max(Ticks::ZERO),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::MediaId;
    use editor_core::{Clip, Rate, Source, TimelineId};

    fn timeline() -> Timeline {
        let mut t = Timeline::new(TimelineId(1), "t");
        t.main.push(Clip::new(
            ClipId(5),
            Source::Media(MediaId(1)),
            Ticks::from_seconds(100.0),
            Frames(300),
        ));
        t
    }

    #[test]
    fn doing_a_stretch_again_moves_the_raw_footage_back_to_its_start_and_opens_it() {
        let mut t = timeline();
        let span = Span {
            from: Ticks::from_seconds(1800.0),
            to: Ticks::from_seconds(3600.0),
        };
        t.slices.push(editor_core::Slice {
            id: SliceId(3),
            name: "30:00 to 1:00:00".into(),
            why: String::new(),
            source: Some((MediaId(1), span)),
            state: SliceState::Good,
            by_hand: Vec::new(),
        });
        let commands = stretch_again(&t, SliceId(3)).unwrap();
        assert!(matches!(
            commands[0],
            Command::ChangeSlice {
                slice: SliceId(3),
                to: SliceChange {
                    state: Some(SliceState::Draft),
                    ..
                }
            }
        ));
        assert!(matches!(
            commands[1],
            Command::UseRaw { to, media: Some(MediaId(1)), .. } if to == span.from
        ));
        assert!(stretch_again(&t, SliceId(9)).is_none());
    }

    #[test]
    fn dragging_the_end_edge_moves_the_end_on_the_files_clock() {
        let t = timeline();
        let Some(Command::Trim { to, edge, .. }) = trim_by(&t, ClipId(5), Edge::End, -30) else {
            panic!("no trim");
        };
        assert_eq!(edge, Edge::End);
        assert_eq!(to, Ticks::from_seconds(109.0));
        let Some(Command::Trim { to, .. }) = trim_by(&t, ClipId(5), Edge::Start, 60) else {
            panic!("no trim");
        };
        assert_eq!(to, Ticks::from_seconds(102.0));
        let _ = Rate::THIRTY;
    }

    #[test]
    fn a_clip_is_never_trimmed_to_nothing() {
        let t = timeline();
        let Some(Command::Trim { to, .. }) = trim_by(&t, ClipId(5), Edge::Start, 9999) else {
            panic!();
        };
        assert!(to < Ticks::from_seconds(110.0));
        let Some(Command::Trim { to, .. }) = trim_by(&t, ClipId(5), Edge::End, -9999) else {
            panic!();
        };
        assert!(to > Ticks::from_seconds(100.0));
    }
}
