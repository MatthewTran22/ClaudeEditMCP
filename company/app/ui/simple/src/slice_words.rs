//! The words and small decisions of "Your video", kept apart from the drawing so they can be tested.

use editor_core::{Anchor, Timeline};
use editor_core::{Clip, Frames, Item, Rate, Shape, Slice, SliceId, SliceState, Stretch, Ticks};

/// What a row says about where the slice is in its work. The first picked one is "Next": it is the one
/// Claude edits next.
pub fn state_words(state: SliceState, next: bool) -> &'static str {
    match state {
        SliceState::Idea => "Not picked yet",
        SliceState::Kept if next => "Next",
        SliceState::Kept => "Picked",
        SliceState::Draft => "Ready to watch",
        SliceState::Good => "Good",
        SliceState::Dropped => "Dropped",
    }
}

/// The same, while its preview is still being made: it cannot be watched yet, so it is not "Ready".
pub fn row_state_words(state: SliceState, next: bool, being_made: bool) -> &'static str {
    match state {
        SliceState::Draft | SliceState::Good if being_made => "Being made",
        _ => state_words(state, next),
    }
}

/// The picked slice that Claude edits next: the first one in order.
pub fn next_to_edit(slices: &[Slice]) -> Option<SliceId> {
    slices
        .iter()
        .find(|s| s.state == SliceState::Kept)
        .map(|s| s.id)
}

/// "6 of 12 good". Dropped ones are not counted: they are not part of the video.
pub fn progress(slices: &[Slice]) -> Option<String> {
    let counted = slices.iter().filter(|s| s.state != SliceState::Dropped);
    let total = counted.clone().count();
    let good = counted.filter(|s| s.state == SliceState::Good).count();
    (total > 0).then(|| format!("{good} of {total} good"))
}

/// "12 s", or "1:05" from a minute on.
pub fn short_length(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as i64;
    if s < 60 {
        format!("{s} s")
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// How long a slice plays now, or when it has no clips yet, how long the moment is in the recording and
/// where it starts.
pub fn length_line(slice: &Slice, playing: Option<Stretch>, rate: Rate) -> String {
    if let Some(stretch) = playing {
        return short_length(Frames(stretch.to.0 - stretch.from.0).seconds(rate));
    }
    match &slice.source {
        Some((_, span)) => format!(
            "{} · starts at {}",
            short_length(Ticks(span.to.0 - span.from.0).seconds()),
            clock(span.from)
        ),
        None => "No video in it yet".to_string(),
    }
}

fn clock(t: Ticks) -> String {
    let s = t.seconds().max(0.0) as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Where on the timeline a preview is at: its own time plus the start of the stretch it shows. This is
/// what Claude is told, so that "fix this" means this moment.
pub fn timeline_frame(stretch: Stretch, seconds: f64, rate: Rate) -> Frames {
    Frames(stretch.from.0 + Frames::from_seconds(seconds, rate).0)
}

/// What "Not yet" says. It changes nothing: the change is asked for in the chat.
pub fn not_yet_line(name: &str) -> String {
    format!(
        "Tell Claude in the chat what to change. It can see that you are watching \u{201c}{name}\u{201d}."
    )
}

/// The slice to put after, for the one at `from` dropped before the row at `before` of the shown order.
/// None inside: it goes first. None outside: nothing to do, it would stay where it is.
pub fn put_before(order: &[SliceId], moved: SliceId, before: usize) -> Option<Option<SliceId>> {
    let from = order.iter().position(|id| *id == moved)?;
    // Dropped on itself or on the gap right after itself: no change.
    if before == from || before == from + 1 {
        return None;
    }
    let before = before.min(order.len());
    let rest: Vec<SliceId> = order.iter().copied().filter(|id| *id != moved).collect();
    let at = if before > from { before - 1 } else { before };
    Some(at.checked_sub(1).map(|i| rest[i]))
}

/// One step up (-1) or down (+1) for the keyboard.
pub fn step(order: &[SliceId], moved: SliceId, by: i32) -> Option<Option<SliceId>> {
    let from = order.iter().position(|id| *id == moved)? as i32;
    let to = from + by;
    if to < 0 || to >= order.len() as i32 {
        return None;
    }
    // Moving down by one is dropping before the row two below.
    let before = if by > 0 { to + 1 } else { to };
    put_before(order, moved, before as usize)
}

/// Everything that shows in the preview of a slice, or of the whole video: when it changes, a picture made
/// earlier must not be shown as the new one.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    clips: Vec<Clip>,
    items: Vec<Item>,
    volume: u16,
    shape: Shape,
}

pub fn what_shows(t: &Timeline, slice: Option<SliceId>) -> Shown {
    let clips: Vec<Clip> = t
        .main
        .iter()
        .filter(|c| slice.is_none() || c.slice == slice)
        .cloned()
        .collect();
    let items = t
        .items
        .iter()
        .filter(|i| match (slice, i.start) {
            (None, _) => true,
            (Some(_), Anchor::Moment { clip, .. }) => clips.iter().any(|c| c.id == clip),
            (Some(_), Anchor::Timeline(_)) => false,
        })
        .cloned()
        .collect();
    Shown {
        clips,
        items,
        volume: t.volume,
        shape: t.shape,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::{ClipId, Source, TimelineId};

    fn slice(id: u32, state: SliceState) -> Slice {
        Slice {
            id: SliceId(id),
            name: format!("Moment {id}"),
            why: String::new(),
            source: None,
            state,
            by_hand: Vec::new(),
        }
    }

    fn ids(list: &[u32]) -> Vec<SliceId> {
        list.iter().map(|n| SliceId(*n)).collect()
    }

    #[test]
    fn states_are_plain_words_and_only_the_first_picked_one_is_next() {
        assert_eq!(state_words(SliceState::Idea, false), "Not picked yet");
        assert_eq!(state_words(SliceState::Kept, true), "Next");
        assert_eq!(state_words(SliceState::Kept, false), "Picked");
        assert_eq!(state_words(SliceState::Draft, false), "Ready to watch");
        assert_eq!(
            row_state_words(SliceState::Draft, false, true),
            "Being made"
        );
        assert_eq!(
            row_state_words(SliceState::Draft, false, false),
            "Ready to watch"
        );
        let all = [
            slice(1, SliceState::Good),
            slice(2, SliceState::Kept),
            slice(3, SliceState::Kept),
        ];
        assert_eq!(next_to_edit(&all), Some(SliceId(2)));
    }

    #[test]
    fn progress_leaves_out_what_was_dropped() {
        let all = [
            slice(1, SliceState::Good),
            slice(2, SliceState::Dropped),
            slice(3, SliceState::Draft),
        ];
        assert_eq!(progress(&all).as_deref(), Some("1 of 2 good"));
        assert_eq!(progress(&[slice(1, SliceState::Dropped)]), None);
    }

    #[test]
    fn lengths_are_short() {
        assert_eq!(short_length(12.4), "12 s");
        assert_eq!(short_length(65.0), "1:05");
    }

    #[test]
    fn dropping_a_row_before_another_names_what_it_goes_after() {
        let order = ids(&[1, 2, 3, 4]);
        // 4 before 2: after 1.
        assert_eq!(put_before(&order, SliceId(4), 1), Some(Some(SliceId(1))));
        // 3 first.
        assert_eq!(put_before(&order, SliceId(3), 0), Some(None));
        // 1 at the very end.
        assert_eq!(put_before(&order, SliceId(1), 4), Some(Some(SliceId(4))));
        // 1 before 3: after 2.
        assert_eq!(put_before(&order, SliceId(1), 2), Some(Some(SliceId(2))));
        // Where it already is: nothing to do.
        assert_eq!(put_before(&order, SliceId(2), 1), None);
        assert_eq!(put_before(&order, SliceId(2), 2), None);
    }

    #[test]
    fn the_keyboard_moves_one_step_and_stops_at_the_ends() {
        let order = ids(&[1, 2, 3]);
        assert_eq!(step(&order, SliceId(2), -1), Some(None));
        assert_eq!(step(&order, SliceId(2), 1), Some(Some(SliceId(3))));
        assert_eq!(step(&order, SliceId(1), -1), None);
        assert_eq!(step(&order, SliceId(3), 1), None);
        assert_eq!(step(&order, SliceId(3), -1), Some(Some(SliceId(1))));
    }

    #[test]
    fn a_change_to_another_slice_does_not_change_what_this_one_shows() {
        let mut t = Timeline::new(TimelineId(1), "t");
        let clip = |id: u32, slice: u32| {
            let mut c = Clip::new(
                ClipId(id),
                Source::Media(editor_core::MediaId(1)),
                Ticks::ZERO,
                Frames(30),
            );
            c.slice = Some(SliceId(slice));
            c
        };
        t.main = vec![clip(1, 1), clip(2, 2)];
        let before = what_shows(&t, Some(SliceId(1)));
        t.main[1].length = Frames(60);
        assert_eq!(what_shows(&t, Some(SliceId(1))), before);
        assert_ne!(
            what_shows(&t, None),
            what_shows(&Timeline::new(TimelineId(1), "t"), None)
        );
        t.main[0].length = Frames(60);
        assert_ne!(what_shows(&t, Some(SliceId(1))), before);
    }

    #[test]
    fn where_it_is_stopped_counts_from_the_start_of_the_slice() {
        let stretch = Stretch {
            from: Frames(900),
            to: Frames(1800),
        };
        // 4 seconds into a preview of a slice that starts at 0:30.
        assert_eq!(timeline_frame(stretch, 4.0, Rate::THIRTY), Frames(1020));
    }

    #[test]
    fn a_slice_without_clips_says_where_it_is_in_the_recording() {
        let mut s = slice(1, SliceState::Idea);
        assert_eq!(length_line(&s, None, Rate::THIRTY), "No video in it yet");
        s.source = Some((
            editor_core::MediaId(1),
            editor_core::Span {
                from: Ticks::from_seconds(2412.0),
                to: Ticks::from_seconds(2437.0),
            },
        ));
        assert_eq!(
            length_line(&s, None, Rate::THIRTY),
            "25 s · starts at 40:12"
        );
        let playing = Stretch {
            from: Frames(30),
            to: Frames(390),
        };
        assert_eq!(length_line(&s, Some(playing), Rate::THIRTY), "12 s");
    }
}
