//! The marks on the ruler. Over the reel they count the video's own time; over the raw footage they
//! count the recording's own time, which is how the person finds a moment in it. See REEL.md.

use editor_core::{Spot, Strip, Ticks};
use editor_ui_state::View;

/// Labels are never closer than this, in pixels.
pub const LABEL_GAP: f64 = 80.0;

/// Steps in seconds: 1, 5 and 10 frames are added in front by `step_for`.
const STEPS: [f64; 13] = [
    1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0,
];

#[derive(Clone, Debug, PartialEq)]
pub struct Tick {
    pub x: f64,
    pub text: String,
    /// Over the raw footage: drawn quieter.
    pub raw: bool,
}

/// The smallest step in seconds that keeps labels `LABEL_GAP` apart at this many pixels per second.
pub fn step_for(pixels_per_second: f64, frame_seconds: f64) -> f64 {
    let wanted = LABEL_GAP / pixels_per_second.max(1e-9);
    [frame_seconds, 5.0 * frame_seconds, 10.0 * frame_seconds]
        .into_iter()
        .chain(STEPS)
        .find(|s| *s >= wanted)
        .unwrap_or(7200.0)
}

/// Every label in view.
pub fn ticks(strip: &Strip, view: &View) -> Vec<Tick> {
    let frame_seconds = strip.rate.seconds as f64 / strip.rate.frames as f64;
    let per_second = view.pixels_per_frame / frame_seconds;
    let last = view.place(view.width);
    let mut out = Vec::new();

    // The reel: the video's time is the place itself. With no raw footage after it, the ruler goes on
    // counting, as over an empty edit in the mock.
    let step = step_for(per_second, frame_seconds);
    let reel_end = if strip.raw.is_empty() {
        last
    } else {
        (strip.reel_end.0 as f64).min(last)
    };
    let mut n = (view.from.max(0.0) * frame_seconds / step).ceil();
    loop {
        let seconds = n * step;
        let place = seconds / frame_seconds;
        if place > reel_end {
            break;
        }
        out.push(Tick {
            x: view.x_of(place),
            text: label(seconds, step, frame_seconds),
            raw: false,
        });
        n += 1.0;
    }

    // The raw footage: the recording's time. At its start there is always a label, because the
    // person looks for "where did I stop".
    let raw_per_second = per_second / strip.squeeze;
    let step = step_for(raw_per_second, frame_seconds);
    for part in &strip.raw {
        if part.to < view.from || part.from > last {
            continue;
        }
        let first = part.span.from.seconds();
        let seconds_of = |place: f64| first + (place - part.from) * strip.squeeze * frame_seconds;
        let mut n = (seconds_of(part.from.max(view.from)) / step).ceil();
        let near_start = LABEL_GAP.min(step * raw_per_second);
        if part.from >= view.from {
            out.push(Tick {
                x: view.x_of(part.from),
                text: label(first, step, frame_seconds),
                raw: true,
            });
        }
        loop {
            let seconds = n * step;
            let place = part.from + (seconds - first) / (strip.squeeze * frame_seconds);
            if place > part.to.min(last) {
                break;
            }
            n += 1.0;
            let x = view.x_of(place);
            if out.last().is_some_and(|t| t.raw && x - t.x < near_start) {
                continue;
            }
            out.push(Tick {
                x,
                text: label(seconds, step, frame_seconds),
                raw: true,
            });
        }
    }
    out
}

/// The time under a pixel, for a hint: "1:02:03" in the raw footage's own clock.
pub fn recording_time(strip: &Strip, place: f64) -> Option<Ticks> {
    match strip.at(place)? {
        Spot::Raw { at, .. } => Some(at),
        Spot::Reel(_) => None,
    }
}

/// What a mark says. Closer than a second apart, whole seconds would repeat, so the frame is added:
/// "0:27:05".
pub fn label(seconds: f64, step: f64, frame_seconds: f64) -> String {
    if step >= 1.0 {
        return clock_seconds(seconds);
    }
    let whole = seconds.floor();
    let frame = ((seconds - whole) / frame_seconds).round() as i64;
    format!("{}:{:02}", clock_seconds(whole), frame)
}

/// "1:02:03" or "2:03", as in `editor_ui_kit::times::clock`, for a time that is not a frame of the reel.
/// Whole seconds are cut off, not rounded, as everywhere else: a recording of 2:31:09.6 ends at
/// "2:31:09". The tiny addition keeps a mark at 20 s that was counted as 19.9999 at "0:20".
pub fn clock_seconds(seconds: f64) -> String {
    let s = (seconds.max(0.0) + 1e-6) as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Whether each tick gets its label: not when it would run into the label before it, as where the
/// reel ends and the raw footage begins. `width_of` measures a label in pixels.
pub fn labelled(ticks: &[Tick], width_of: impl Fn(&str) -> f64) -> Vec<bool> {
    let mut free_from = f64::NEG_INFINITY;
    ticks
        .iter()
        .map(|tick| {
            let fits = tick.x >= free_from;
            if fits {
                free_from = tick.x + 4.0 + width_of(&tick.text) + 4.0;
            }
            fits
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::library::Span;
    use editor_core::{Frames, MediaId, RawPart, Timeline, TimelineId, strip};

    #[test]
    fn a_label_that_would_run_into_the_one_before_is_left_out() {
        let tick = |x: f64, text: &str| Tick {
            x,
            text: text.into(),
            raw: false,
        };
        let ticks = [
            tick(0.0, "1:15"),
            tick(100.0, "1:30"),
            tick(103.0, "1:30:00"),
            tick(200.0, "1:40:00"),
        ];
        assert_eq!(
            labelled(&ticks, |t| t.len() as f64 * 6.0),
            [true, true, false, true]
        );
    }

    /// A reel of 3:10, then the recording from 30:00 to 2:31:00, at Fit in `width` pixels.
    fn at_fit(width: f64) -> (Strip, View) {
        let mut t = Timeline::new(TimelineId(1), "Edit 1");
        t.raw.push(RawPart {
            media: MediaId(7),
            span: Span {
                from: Ticks::from_seconds(1800.0),
                to: Ticks::from_seconds(9060.0),
            },
        });
        let reel = Frames(30 * 190);
        let (pixels_per_frame, squeeze) = strip(&t, reel, 1.0).fit(width);
        let view = View {
            from: 0.0,
            pixels_per_frame,
            width,
            squeeze,
        };
        (strip(&t, reel, squeeze), view)
    }

    #[test]
    fn labels_keep_apart() {
        let (s, view) = at_fit(1200.0);
        let marks = ticks(&s, &view);
        assert!(marks.len() > 4);
        for pair in marks.windows(2).filter(|p| p[0].raw == p[1].raw) {
            assert!(pair[1].x - pair[0].x >= LABEL_GAP - 1e-6, "{pair:?}");
        }
    }

    #[test]
    fn the_reel_counts_its_own_time_and_the_raw_part_the_recordings() {
        let (s, view) = at_fit(1200.0);
        let marks = ticks(&s, &view);
        assert_eq!(marks[0].text, "0:00");
        assert!(!marks[0].raw);
        // Where the reel ends, the raw footage names where in the recording it starts.
        let start = marks.iter().find(|t| t.raw).expect("a raw label");
        assert_eq!(start.text, "30:00");
        assert!((start.x - view.x_of(30.0 * 190.0)).abs() < 1e-6);
        // The reel is 3:10 long, so none of its labels can be an hour.
        assert!(marks.iter().filter(|t| !t.raw).all(|t| t.text.len() <= 4));
        assert!(marks.iter().filter(|t| t.raw).any(|t| t.text.len() >= 7));
    }

    #[test]
    fn close_up_the_labels_name_the_frame_so_that_none_repeats() {
        let frame = 1.0 / 30.0;
        assert_eq!(label(27.0 + 5.0 * frame, 5.0 * frame, frame), "0:27:05");
        assert_eq!(label(27.0, 10.0, frame), "0:27");
        let (s, view) = at_fit(1200.0);
        let close = View {
            from: 0.0,
            pixels_per_frame: 24.0,
            squeeze: 1.0,
            ..view
        };
        let strip = strip_with(&s, 1.0);
        let marks = ticks(&strip, &close);
        let texts: Vec<_> = marks.iter().map(|t| t.text.clone()).collect();
        let mut sorted = texts.clone();
        sorted.dedup();
        assert_eq!(texts, sorted);
    }

    fn strip_with(like: &Strip, squeeze: f64) -> Strip {
        let mut t = Timeline::new(TimelineId(1), "Edit 1");
        t.raw.push(RawPart {
            media: like.raw[0].media,
            span: like.raw[0].span,
        });
        strip(&t, like.reel_end, squeeze)
    }

    #[test]
    fn an_empty_edit_has_a_ruler_across() {
        let t = Timeline::new(TimelineId(1), "Edit 1");
        let empty = editor_core::strip(&t, Frames::ZERO, 1.0);
        let view = View {
            from: 0.0,
            pixels_per_frame: 1.0,
            width: 1000.0,
            squeeze: 1.0,
        }
        .fit(&empty);
        let marks = ticks(&empty, &view);
        assert!(marks.len() > 5, "{marks:?}");
        assert!(marks.iter().any(|t| t.text == "0:30"));
    }

    #[test]
    fn a_time_is_cut_to_the_whole_second() {
        assert_eq!(clock_seconds(9069.6), "2:31:09");
        assert_eq!(clock_seconds(19.999_999_9), "0:20");
    }

    #[test]
    fn steps_follow_the_zoom() {
        let frame = 1.0 / 30.0;
        assert_eq!(step_for(1000.0, frame), 5.0 * frame);
        assert_eq!(step_for(8.0, frame), 10.0);
        assert_eq!(step_for(0.2, frame), 600.0);
    }
}
