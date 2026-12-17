//! The arithmetic of the mouse, apart from the page so that it can be tested.

use editor_core::library::Span;
use editor_core::{ClipId, InsertAt, LaneKind, MediaId, Spot, Strip, Ticks, TimelineId};
use editor_messages::ImportTo;

/// The stretch of raw footage between where the mouse went down (`anchor`, a moment of the recording)
/// and where it is now (a place of the strip). It stays inside the raw part it started in, and its
/// ends are whole frames, so that what goes in the reel starts and ends on a frame.
pub fn pick_span(
    strip: &Strip,
    index: usize,
    anchor: Ticks,
    place: f64,
) -> Option<(MediaId, Span)> {
    let part = strip.raw.iter().find(|p| p.index == index)?;
    let frame = strip.rate.one_frame().0;
    let now = if place <= part.from {
        part.span.from
    } else if place >= part.to {
        part.span.to
    } else {
        let into = (place - part.from) * strip.squeeze;
        part.span.from + Ticks((into.round() as i64) * frame)
    };
    let whole = |t: Ticks| Ticks((t.0 - part.span.from.0) / frame * frame + part.span.from.0);
    let (a, b) = (whole(anchor), whole(now));
    let (from, to) = (a.min(b), a.max(b));
    // The end of the part may fall between frames; the last piece is then taken whole.
    let to = if to.0 + frame > part.span.to.0 {
        part.span.to
    } else {
        to
    };
    (to > from).then_some((part.media, Span { from, to }))
}

/// Where files dropped at a place of a lane would land. Over the raw footage, new things go after the
/// reel, because the raw footage is not part of the video.
pub fn landing(lane: LaneKind, place: f64, strip: &Strip, timeline: TimelineId) -> ImportTo {
    let in_reel = match strip.at(place) {
        Some(Spot::Reel(frame)) => Some(frame),
        _ => None,
    };
    match (lane, in_reel) {
        (LaneKind::Main, Some(frame)) => ImportTo::Main {
            timeline,
            at: InsertAt::Frame(frame),
        },
        (LaneKind::Main, None) => ImportTo::Main {
            timeline,
            at: InsertAt::End,
        },
        (lane, at) => ImportTo::Lane {
            timeline,
            lane,
            at: at.unwrap_or(strip.reel_end),
        },
    }
}

/// A clip of Main as it was when a drag began: its id and where it lies.
pub type Placed = (ClipId, f64, f64);

/// After which clip the dragged ones land when the mouse is at `place`: None puts them first. `others`
/// are all live clips in order, as they were when the drag began. Dragged ones are taken out of the
/// way first, so the others close up under the mouse as they do on screen.
pub fn insert_after(others: &[Placed], dragged: &[ClipId], place: f64) -> Option<ClipId> {
    let moved: f64 = others
        .iter()
        .filter(|(id, from, to)| dragged.contains(id) && *to <= place.max(*from))
        .map(|(_, from, to)| to - from)
        .sum();
    let place = place - moved;
    let mut now = 0.0;
    let mut after = None;
    for (id, from, to) in others.iter().filter(|(id, ..)| !dragged.contains(id)) {
        let length = to - from;
        if now + length / 2.0 < place {
            after = Some(*id);
        }
        now += length;
    }
    after
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::{Frames, RawPart, Timeline, TimelineId, strip};

    fn stream(squeeze: f64) -> Strip {
        let mut t = Timeline::new(TimelineId(1), "t");
        t.raw.push(RawPart {
            media: MediaId(3),
            span: Span {
                from: Ticks::from_seconds(60.0),
                to: Ticks::from_seconds(3660.0),
            },
        });
        strip(&t, Frames(300), squeeze)
    }

    #[test]
    fn dragging_over_raw_footage_chooses_whole_frames_of_the_recording() {
        let s = stream(1.0);
        // From 70 s, over 30 frames to the right: one second.
        let anchor = Ticks::from_seconds(70.0);
        let place = s.raw[0].from + 10.0 * 30.0 + 30.0;
        let (media, span) = pick_span(&s, 0, anchor, place).unwrap();
        assert_eq!(media, MediaId(3));
        assert_eq!(span.from, Ticks::from_seconds(70.0));
        assert_eq!(span.to, Ticks::from_seconds(71.0));
        // Dragging left swaps the ends.
        let back = pick_span(&s, 0, Ticks::from_seconds(70.0), s.raw[0].from + 9.0 * 30.0).unwrap();
        assert_eq!(back.1.from, Ticks::from_seconds(69.0));
    }

    #[test]
    fn a_squeezed_raw_part_is_chosen_in_its_own_time() {
        let s = stream(100.0);
        // 100 frames of recording go in one place.
        let (_, span) = pick_span(&s, 0, Ticks::from_seconds(60.0), s.raw[0].from + 3.0).unwrap();
        assert_eq!(span.to, Ticks::from_seconds(70.0));
    }

    #[test]
    fn the_choice_never_leaves_the_raw_part_and_a_click_chooses_nothing() {
        let s = stream(1.0);
        let (_, span) = pick_span(&s, 0, Ticks::from_seconds(70.0), 1e9).unwrap();
        assert_eq!(span.to, Ticks::from_seconds(3660.0));
        let (_, span) = pick_span(&s, 0, Ticks::from_seconds(70.0), 0.0).unwrap();
        assert_eq!(span.from, Ticks::from_seconds(60.0));
        assert!(
            pick_span(
                &s,
                0,
                Ticks::from_seconds(70.0),
                s.raw[0].from + 10.0 * 30.0
            )
            .is_none()
        );
    }

    #[test]
    fn files_dropped_over_the_raw_footage_go_after_the_reel() {
        let s = stream(1.0);
        let id = TimelineId(1);
        assert_eq!(
            landing(LaneKind::Main, 100.0, &s, id),
            ImportTo::Main {
                timeline: id,
                at: InsertAt::Frame(Frames(100))
            }
        );
        assert_eq!(
            landing(LaneKind::Main, 400.0, &s, id),
            ImportTo::Main {
                timeline: id,
                at: InsertAt::End
            }
        );
        assert_eq!(
            landing(LaneKind::Music, 400.0, &s, id),
            ImportTo::Lane {
                timeline: id,
                lane: LaneKind::Music,
                at: Frames(300)
            }
        );
    }

    #[test]
    fn a_dragged_clip_lands_after_the_clip_whose_middle_it_passed() {
        // Three clips of 100 frames.
        let all = [
            (ClipId(1), 0.0, 100.0),
            (ClipId(2), 100.0, 200.0),
            (ClipId(3), 200.0, 300.0),
        ];
        assert_eq!(insert_after(&all, &[ClipId(1)], 260.0), Some(ClipId(3)));
        assert_eq!(insert_after(&all, &[ClipId(1)], 160.0), Some(ClipId(2)));
        assert_eq!(insert_after(&all, &[ClipId(3)], 20.0), None);
        // Still on its own place: stays after the one before it.
        assert_eq!(insert_after(&all, &[ClipId(2)], 150.0), Some(ClipId(1)));
    }
}
