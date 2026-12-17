//! Zooming and scrolling the lanes. The raw footage loosens as the reel grows (see `Strip::squeeze_at`),
//! so every change goes through `View::zoomed`.

use editor_core::Strip;
use editor_ui_state::View;

/// Closest zoom: UX.md 7.7.
pub const MOST_PIXELS_PER_FRAME: f64 = 24.0;

/// Zoom by `factor` around pixel `x`, within Fit and the closest zoom.
pub fn zoom(view: &View, strip: &Strip, factor: f64, x: f64) -> View {
    let (fit, _) = strip.fit(view.width);
    let to = (view.pixels_per_frame * factor)
        .clamp(fit.min(MOST_PIXELS_PER_FRAME), MOST_PIXELS_PER_FRAME);
    keep_in_reach(view.zoomed(strip, to, x), strip)
}

/// The zoom slider: 0 is Fit and 100 the closest zoom, evenly in steps of doubling.
pub fn level_of(view: &View, strip: &Strip) -> f64 {
    let (fit, most) = zoom_range(view, strip);
    if most <= fit {
        return 0.0;
    }
    ((view.pixels_per_frame / fit).ln() / (most / fit).ln() * 100.0).clamp(0.0, 100.0)
}

pub fn pixels_per_frame_at(view: &View, strip: &Strip, level: f64) -> f64 {
    let (fit, most) = zoom_range(view, strip);
    fit * (most / fit).powf(level.clamp(0.0, 100.0) / 100.0)
}

fn zoom_range(view: &View, strip: &Strip) -> (f64, f64) {
    let (fit, _) = strip.fit(view.width);
    (fit.min(MOST_PIXELS_PER_FRAME), MOST_PIXELS_PER_FRAME)
}

/// How much footage the lanes show, in seconds: the reel at its own scale, raw footage squeezed.
pub fn seconds_shown(view: &View, strip: &Strip) -> f64 {
    let (from, to) = (view.place(0.0), view.place(view.width));
    let overlap = |a: f64, b: f64| (to.min(b) - from.max(a)).max(0.0);
    let reel = overlap(0.0, strip.reel_end.0 as f64);
    let raw: f64 = strip.raw.iter().map(|p| overlap(p.from, p.to)).sum();
    (reel + raw * strip.squeeze) * strip.rate.seconds as f64 / strip.rate.frames as f64
}

/// "1 min 7 s", for the left end of the overview.
pub fn shown_words(seconds: f64) -> String {
    let s = seconds.round() as u64;
    match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, s) => format!("{s} s"),
        (0, m, 0) => format!("{m} min"),
        (0, m, s) => format!("{m} min {s} s"),
        (h, 0, _) => format!("{h} h"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

/// Scroll by pixels.
pub fn pan(view: &View, strip: &Strip, dx: f64) -> View {
    keep_in_reach(
        View {
            from: view.from + dx / view.pixels_per_frame,
            ..*view
        },
        strip,
    )
}

/// The view never leaves the footage: it starts at 0 or later, and the end of the raw footage can reach
/// the middle of the lanes at the furthest.
pub fn keep_in_reach(view: View, strip: &Strip) -> View {
    let shown = view.width / view.pixels_per_frame;
    let last = (strip.end() - shown / 2.0).max(0.0);
    View {
        from: view.from.clamp(0.0, last),
        ..view
    }
}

/// Turn the page when the playhead runs off the right edge, so that playing stays in sight.
pub fn follow(view: &View, strip: &Strip, place: f64) -> View {
    if place >= view.from && place <= view.place(view.width) {
        return *view;
    }
    keep_in_reach(
        View {
            from: place - 0.1 * view.width / view.pixels_per_frame,
            ..*view
        },
        strip,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::library::Span;
    use editor_core::{Frames, MediaId, RawPart, Ticks, Timeline, TimelineId, strip};

    fn recording() -> Timeline {
        let mut t = Timeline::new(TimelineId(1), "Edit 1");
        t.raw.push(RawPart {
            media: MediaId(1),
            span: Span {
                from: Ticks::from_seconds(1800.0),
                to: Ticks::from_seconds(9060.0),
            },
        });
        t
    }

    fn stream() -> (Strip, View) {
        let t = recording();
        let base = strip(&t, Frames(5400), 1.0);
        let view = View {
            from: 0.0,
            pixels_per_frame: 1.0,
            width: 1000.0,
            squeeze: 1.0,
        }
        .fit(&base);
        (strip(&t, Frames(5400), view.squeeze), view)
    }

    #[test]
    fn zooming_stays_between_fit_and_the_closest_zoom() {
        let (s, fit) = stream();
        let out = zoom(&fit, &s, 0.5, 100.0);
        assert_eq!(out.pixels_per_frame, fit.pixels_per_frame);
        let mut v = fit;
        for _ in 0..40 {
            v = zoom(&v, &s, 2.0, 300.0);
        }
        assert_eq!(v.pixels_per_frame, MOST_PIXELS_PER_FRAME);
        assert!(v.squeeze >= 1.0 && v.squeeze < fit.squeeze);
    }

    #[test]
    fn a_chosen_zoom_shows_as_much_whatever_the_reel_does() {
        let (s, fit) = stream();
        let zoomed = zoom(&fit, &s, 8.0, 0.0);
        let shown = seconds_shown(&zoomed, &s);
        // Undo until the reel is empty, or add to it: the view keeps its seconds.
        for reel in [Frames::ZERO, Frames(5700)] {
            let now = strip(&recording(), reel, zoomed.squeeze);
            assert!((seconds_shown(&zoomed, &now) - shown).abs() < 1e-6);
        }
    }

    #[test]
    fn the_zoom_slider_runs_from_fit_to_the_closest_zoom() {
        let (s, fit) = stream();
        assert_eq!(level_of(&fit, &s), 0.0);
        assert!((pixels_per_frame_at(&fit, &s, 0.0) - fit.pixels_per_frame).abs() < 1e-9);
        assert!((pixels_per_frame_at(&fit, &s, 100.0) - MOST_PIXELS_PER_FRAME).abs() < 1e-9);
        let halfway = zoom(
            &fit,
            &s,
            pixels_per_frame_at(&fit, &s, 50.0) / fit.pixels_per_frame,
            0.0,
        );
        assert!((level_of(&halfway, &s) - 50.0).abs() < 1e-6);
    }

    #[test]
    fn the_overview_says_how_much_the_lanes_show() {
        let (s, fit) = stream();
        // All of it: 3 minutes of reel and 2 hours 1 minute of raw footage.
        assert!((seconds_shown(&fit, &s) - (180.0 + 7260.0)).abs() < 1.0);
        assert_eq!(shown_words(67.0), "1 min 7 s");
        assert_eq!(shown_words(42.4), "42 s");
        assert_eq!(shown_words(7440.0), "2 h 4 min");
    }

    #[test]
    fn the_view_cannot_leave_the_footage() {
        let (s, fit) = stream();
        assert_eq!(pan(&fit, &s, -500.0).from, 0.0);
        let far = pan(&zoom(&fit, &s, 8.0, 0.0), &s, 1e9);
        assert!(far.place(0.0) < s.end());
    }

    #[test]
    fn playing_turns_the_page_at_the_right_edge() {
        let (s, fit) = stream();
        let zoomed = zoom(&fit, &s, 8.0, 0.0);
        let edge = zoomed.place(zoomed.width) + 10.0;
        let next = follow(&zoomed, &s, edge);
        assert!(next.place(0.0) <= edge && edge <= next.place(next.width));
        assert_eq!(follow(&zoomed, &s, 5.0), zoomed);
    }
}
