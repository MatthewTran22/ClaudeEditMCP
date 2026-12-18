//! Highlighting a stretch of time across every lane: what a mouse press means, where the ends snap,
//! and how the stretch is written. No page here, so it is tested natively.
//!
//! THE RULE (written down for the founder's "hold left click and drag"):
//! - A press on EMPTY space of a lane, then a move of more than `SLOP` pixels, highlights a stretch.
//!   A press that does not move keeps its old meaning: it picks nothing and puts the playhead there.
//! - A press on a THING (clip, edge, title, effect, sound, caption, cut mark, raw footage, stretch
//!   name) keeps its old meaning: it picks it, and a clip or edge still moves or trims on a drag.
//! - Alt held on a clip, edge, title, effect, sound, caption or cut mark makes the drag a highlight
//!   anyway, so a stretch can start over footage.
//! - On the RULER a click or drag still moves the playhead; Shift+drag highlights.
//! - Shift or Ctrl on empty space keep adding to the choice, as before (no highlight).
//! - Escape or any other choice clears the highlight (it lives in `Selection::stretch`).

use editor_core::{Frames, Layout, Rate};

use crate::scene::Hit;

/// Further than this many pixels is a drag, not a click.
pub const SLOP: f64 = 4.0;
/// An end this close (pixels) to a clip edge, the playhead or the ends of the edit snaps to it.
pub const REACH: f64 = 8.0;

/// Whether a press that lands on `hit` starts a highlight if the mouse then moves.
pub fn press_makes_range(hit: &Hit, alt: bool, adding: bool) -> bool {
    if adding {
        return false;
    }
    match hit {
        Hit::Empty => true,
        Hit::Clip(_) | Hit::Edge(..) | Hit::Item(_) | Hit::Caption(..) | Hit::Cut(_) => alt,
        Hit::Raw { .. } | Hit::Stretch(_) => false,
    }
}

pub fn is_drag(pressed_x: f64, x: f64) -> bool {
    (x - pressed_x).abs() > SLOP
}

/// The places worth snapping to: clip edges of the reel, the playhead, the start and the end.
pub fn marks(layout: &Layout, playhead: Frames) -> Vec<f64> {
    let mut all = vec![0.0, layout.length.0 as f64, playhead.0 as f64];
    for c in &layout.clips {
        all.push(c.from.0 as f64);
        all.push(c.to.0 as f64);
    }
    all
}

/// The nearest mark within `REACH` pixels, or the place itself. Whole frames either way.
pub fn snap(place: f64, marks: &[f64], pixels_per_frame: f64, on: bool) -> f64 {
    if on {
        let reach = REACH / pixels_per_frame.max(1e-9);
        let near = marks
            .iter()
            .copied()
            .filter(|m| (m - place).abs() <= reach)
            .min_by(|a, b| (a - place).abs().total_cmp(&(b - place).abs()));
        if let Some(m) = near {
            return m.round();
        }
    }
    place.round()
}

/// The stretch between two places, in order and inside the edit. None when it has no length.
pub fn ordered(a: f64, b: f64, length: Frames) -> Option<(Frames, Frames)> {
    let limit = length.0.max(0);
    let (lo, hi) = (a.min(b).round() as i64, a.max(b).round() as i64);
    let (lo, hi) = (lo.clamp(0, limit), hi.clamp(0, limit));
    (hi > lo).then_some((Frames(lo), Frames(hi)))
}

/// "0:10.0", with a tenth of a second.
pub fn stamp(at: Frames, rate: Rate) -> String {
    let tenths = (at.seconds(rate).max(0.0) * 10.0 + 1e-6) as i64;
    let s = tenths / 10;
    if s >= 3600 {
        format!(
            "{}:{:02}:{:02}.{}",
            s / 3600,
            s / 60 % 60,
            s % 60,
            tenths % 10
        )
    } else {
        format!("{}:{:02}.{}", s / 60, s % 60, tenths % 10)
    }
}

/// What the ruler says over the highlight: "0:10.0 - 0:20.0 (10.0 s)".
pub fn describe(from: Frames, to: Frames, rate: Rate) -> String {
    format!(
        "{} - {} ({:.1} s)",
        stamp(from, rate),
        stamp(to, rate),
        (to - from).seconds(rate)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::layout::PlacedClip;
    use editor_core::{ClipId, Edge, ItemId};

    #[test]
    fn a_press_on_empty_space_starts_a_highlight_and_a_press_on_a_thing_does_not() {
        assert!(press_makes_range(&Hit::Empty, false, false));
        for thing in [
            Hit::Clip(ClipId(1)),
            Hit::Edge(ClipId(1), Edge::Start),
            Hit::Item(ItemId(2)),
            Hit::Cut(vec![ClipId(3)]),
        ] {
            assert!(!press_makes_range(&thing, false, false), "{thing:?}");
            assert!(press_makes_range(&thing, true, false), "alt: {thing:?}");
        }
        assert!(!press_makes_range(
            &Hit::Raw {
                index: 0,
                at: editor_core::Ticks(0)
            },
            true,
            false
        ));
        // Shift or Ctrl add to a choice; they never start a highlight.
        assert!(!press_makes_range(&Hit::Empty, false, true));
    }

    #[test]
    fn a_click_that_hardly_moves_is_a_click_and_a_longer_move_is_a_drag() {
        assert!(!is_drag(100.0, 100.0));
        assert!(!is_drag(100.0, 104.0));
        assert!(!is_drag(100.0, 96.0));
        assert!(is_drag(100.0, 104.5));
        assert!(is_drag(100.0, 90.0));
    }

    fn layout() -> Layout {
        Layout {
            clips: vec![
                PlacedClip {
                    id: ClipId(1),
                    from: Frames(0),
                    to: Frames(300),
                    index: 0,
                },
                PlacedClip {
                    id: ClipId(2),
                    from: Frames(300),
                    to: Frames(900),
                    index: 1,
                },
            ],
            length: Frames(900),
            ..Layout::default()
        }
    }

    #[test]
    fn the_ends_snap_to_clip_edges_the_playhead_and_the_ends_when_close() {
        let m = marks(&layout(), Frames(500));
        // 2 px a frame: 8 px is 4 frames.
        assert_eq!(snap(303.0, &m, 2.0, true), 300.0);
        assert_eq!(snap(497.0, &m, 2.0, true), 500.0);
        assert_eq!(snap(2.0, &m, 2.0, true), 0.0);
        assert_eq!(snap(306.0, &m, 2.0, true), 306.0);
        // Snap off: the nearest frame only.
        assert_eq!(snap(303.4, &m, 2.0, false), 303.0);
        // Zoomed far out (0.1 px a frame) 8 px is 80 frames, and the nearest mark wins.
        assert_eq!(snap(330.0, &m, 0.1, true), 300.0);
    }

    #[test]
    fn a_stretch_is_put_in_order_kept_inside_the_edit_and_never_empty() {
        let len = Frames(900);
        assert_eq!(ordered(100.0, 400.0, len), Some((Frames(100), Frames(400))));
        assert_eq!(ordered(400.0, 100.0, len), Some((Frames(100), Frames(400))));
        assert_eq!(ordered(-50.0, 2000.0, len), Some((Frames(0), Frames(900))));
        assert_eq!(ordered(100.0, 100.4, len), None);
        assert_eq!(ordered(950.0, 2000.0, len), None);
    }

    #[test]
    fn the_start_and_end_are_written_in_minutes_seconds_and_tenths() {
        let rate = Rate::THIRTY;
        assert_eq!(stamp(Frames(300), rate), "0:10.0");
        assert_eq!(stamp(Frames(1815), rate), "1:00.5");
        assert_eq!(
            describe(Frames(300), Frames(600), rate),
            "0:10.0 - 0:20.0 (10.0 s)"
        );
    }
}
