//! Where the reel and the raw footage lie along the timeline on screen. See REEL.md, "On screen".
//!
//! A place is measured in frames of the reel, from its start. The reel fills places 0 up to its end,
//! and the raw footage follows right there. Hours of raw footage would be endless at the reel's
//! scale, so it may be squeezed: one place then holds `squeeze` frames of the recording.

use crate::library::Span;
use crate::project::{MediaId, RawPart, Timeline};
use crate::time::{Frames, Rate, Ticks};

/// The reel's smallest part of the width at Fit, when raw footage has to be squeezed.
pub const REEL_AT_LEAST: f64 = 0.4;

#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    /// The reel ends here, and the raw footage starts here.
    pub reel_end: Frames,
    /// Frames of the recording in one place. 1: the same scale as the reel.
    pub squeeze: f64,
    /// Raw parts that are not used up, in order, end to end.
    pub raw: Vec<PlacedRaw>,
    pub rate: Rate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedRaw {
    /// Its place in `Timeline::raw`.
    pub index: usize,
    pub media: MediaId,
    pub span: Span,
    pub from: f64,
    pub to: f64,
}

/// What is at a place: a frame of the reel, or a moment of a recording.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Reel(Frames),
    Raw {
        index: usize,
        media: MediaId,
        at: Ticks,
    },
}

/// The reel ends at `reel_end`, which is the edit's length: `Layout::length`.
pub fn strip(t: &Timeline, reel_end: Frames, squeeze: f64) -> Strip {
    let squeeze = if squeeze.is_finite() {
        squeeze.max(1.0)
    } else {
        1.0
    };
    let mut place = reel_end.0 as f64;
    let mut raw = Vec::new();
    for (index, part) in t.raw.iter().enumerate() {
        if part.is_used_up() {
            continue;
        }
        let width = frames_of(part, t.rate) / squeeze;
        raw.push(PlacedRaw {
            index,
            media: part.media,
            span: part.span,
            from: place,
            to: place + width,
        });
        place += width;
    }
    Strip {
        reel_end,
        squeeze,
        raw,
        rate: t.rate,
    }
}

impl Strip {
    /// The place after everything.
    pub fn end(&self) -> f64 {
        self.raw.last().map_or(self.reel_end.0 as f64, |p| p.to)
    }

    /// What the ruler shows at a place. None before the start and after the end.
    pub fn at(&self, place: f64) -> Option<Spot> {
        if place < 0.0 {
            return None;
        }
        if place < self.reel_end.0 as f64 {
            return Some(Spot::Reel(Frames(place.floor() as i64)));
        }
        let part = self.raw.iter().find(|p| place < p.to)?;
        let into = (place - part.from) * self.squeeze;
        let at = part.span.from + Ticks((into * self.rate.one_frame().0 as f64) as i64);
        Some(Spot::Raw {
            index: part.index,
            media: part.media,
            at: at.min(part.span.to),
        })
    }

    /// The time the ruler shows at a place, in seconds: the video's own time over the reel, the
    /// recording's over the raw footage.
    pub fn seconds_at(&self, place: f64) -> Option<f64> {
        Some(match self.at(place)? {
            Spot::Reel(frame) => frame.seconds(self.rate),
            Spot::Raw { at, .. } => at.seconds(),
        })
    }

    /// Where a moment of raw footage lies. None when it is not in the raw footage.
    pub fn place_of(&self, media: MediaId, at: Ticks) -> Option<f64> {
        let part = self
            .raw
            .iter()
            .find(|p| p.media == media && p.span.from <= at && at < p.span.to)?;
        let frames = (at - part.span.from).0 as f64 / self.rate.one_frame().0 as f64;
        Some(part.from + frames / self.squeeze)
    }

    /// "Fit": pixels per frame of the reel and the squeeze that show all of both in `width` pixels.
    /// Both share the scale if the reel then still gets `REEL_AT_LEAST` of the width; otherwise the reel
    /// gets that much and the raw footage is squeezed into the rest.
    pub fn fit(&self, width: f64) -> (f64, f64) {
        let width = width.max(1.0);
        let reel = self.reel_end.0 as f64;
        let raw: f64 = self
            .raw
            .iter()
            .map(|p| (p.to - p.from) * self.squeeze)
            .sum();
        if reel + raw <= 0.0 {
            // Nothing yet: a minute across.
            return (
                width / (60.0 * self.rate.frames as f64 / self.rate.seconds as f64),
                1.0,
            );
        }
        let shared = width / (reel + raw);
        if reel == 0.0 || reel * shared >= REEL_AT_LEAST * width {
            return (shared, 1.0);
        }
        let per_frame = REEL_AT_LEAST * width / reel;
        let squeeze = raw * per_frame / ((1.0 - REEL_AT_LEAST) * width);
        (per_frame, squeeze.max(1.0))
    }

    /// The squeeze at a zoom: Fit's at Fit, and none closer in, where both are at the same scale
    /// (REEL.md). So a zoom the person chose shows as many seconds whatever the reel's length.
    pub fn squeeze_at(&self, width: f64, pixels_per_frame: f64) -> f64 {
        let (fit_per_frame, fit_squeeze) = self.fit(width);
        if pixels_per_frame <= fit_per_frame * (1.0 + 1e-9) {
            fit_squeeze
        } else {
            1.0
        }
    }

    /// Where a place lies at another squeeze: the reel stays, the raw footage stretches from its start.
    pub fn place_at_squeeze(&self, place: f64, squeeze: f64) -> f64 {
        let reel = self.reel_end.0 as f64;
        if place <= reel {
            place
        } else {
            reel + (place - reel) * self.squeeze / squeeze.max(1.0)
        }
    }
}

/// How many frames of the timeline a raw part lasts at the reel's scale. Not rounded.
fn frames_of(part: &RawPart, rate: Rate) -> f64 {
    part.span.length().0 as f64 / rate.one_frame().0 as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::TimelineId;
    use crate::time::TICKS_PER_SECOND;

    fn minutes(m: f64) -> Ticks {
        Ticks::from_seconds(m * 60.0)
    }

    /// A reel of 3 minutes, then the recording from 30:00 to 2:31:00.
    fn stream() -> Timeline {
        let mut t = Timeline::new(TimelineId(1), "Edit 1");
        t.raw.push(RawPart {
            media: MediaId(7),
            span: Span {
                from: minutes(30.0),
                to: minutes(151.0),
            },
        });
        t
    }

    const REEL: Frames = Frames(3 * 60 * 30);

    #[test]
    fn the_raw_footage_starts_where_the_reel_ends() {
        let s = strip(&stream(), REEL, 1.0);
        assert_eq!(s.raw[0].from, REEL.0 as f64);
        assert_eq!(s.at(10.0), Some(Spot::Reel(Frames(10))));
        assert_eq!(
            s.at(REEL.0 as f64 - 0.5),
            Some(Spot::Reel(Frames(REEL.0 - 1)))
        );
        let Some(Spot::Raw { at, media, index }) = s.at(REEL.0 as f64) else {
            panic!("no raw footage at the end of the reel");
        };
        assert_eq!((at, media, index), (minutes(30.0), MediaId(7), 0));
        assert_eq!(s.at(s.end()), None);
        assert_eq!(s.at(-1.0), None);
    }

    #[test]
    fn the_ruler_counts_the_videos_time_then_the_recordings() {
        let s = strip(&stream(), REEL, 4.0);
        assert_eq!(s.seconds_at(30.0), Some(1.0));
        // One second of place over raw footage holds four seconds of it when squeezed by 4.
        let a_second_in = s.seconds_at(REEL.0 as f64 + 30.0).unwrap();
        assert!(
            (a_second_in - (30.0 * 60.0 + 4.0)).abs() < 1e-6,
            "{a_second_in}"
        );
    }

    #[test]
    fn a_moment_of_raw_footage_comes_back_to_its_place() {
        let s = strip(&stream(), REEL, 37.5);
        let at = minutes(95.0) + Ticks(TICKS_PER_SECOND / 3);
        let place = s.place_of(MediaId(7), at).unwrap();
        let Some(Spot::Raw { at: back, .. }) = s.at(place) else {
            panic!("not raw footage");
        };
        // Within a frame: places are not whole.
        assert!(
            (back - at).0.abs() < Rate::THIRTY.one_frame().0,
            "{back:?} {at:?}"
        );
        assert_eq!(s.place_of(MediaId(7), minutes(10.0)), None);
        assert_eq!(s.place_of(MediaId(8), minutes(95.0)), None);
    }

    #[test]
    fn used_up_parts_take_no_room_and_parts_follow_each_other() {
        let mut t = stream();
        t.raw.insert(
            0,
            RawPart {
                media: MediaId(3),
                span: Span {
                    from: minutes(12.0),
                    to: minutes(12.0),
                },
            },
        );
        t.raw.push(RawPart {
            media: MediaId(9),
            span: Span {
                from: Ticks::ZERO,
                to: minutes(10.0),
            },
        });
        let s = strip(&t, REEL, 2.0);
        assert_eq!(s.raw.len(), 2);
        assert_eq!(s.raw[0].index, 1);
        assert_eq!(s.raw[1].from, s.raw[0].to);
        let Some(Spot::Raw { media, at, index }) = s.at(s.raw[1].from) else {
            panic!("no second part");
        };
        assert_eq!((media, at, index), (MediaId(9), Ticks::ZERO, 2));
    }

    #[test]
    fn fit_gives_the_reel_at_least_two_fifths() {
        let s = strip(&stream(), REEL, 1.0);
        let (per_frame, squeeze) = s.fit(1000.0);
        assert!((REEL.0 as f64 * per_frame - 400.0).abs() < 1e-6);
        let squeezed = strip(&stream(), REEL, squeeze);
        let raw_width = (squeezed.end() - REEL.0 as f64) * per_frame;
        assert!((raw_width - 600.0).abs() < 1e-6, "{raw_width}");
    }

    #[test]
    fn fit_keeps_one_scale_when_the_reel_is_long_enough() {
        let mut t = stream();
        t.raw[0].span.from = minutes(149.0);
        let s = strip(&t, REEL, 1.0);
        let (per_frame, squeeze) = s.fit(500.0);
        assert_eq!(squeeze, 1.0);
        assert!((s.end() * per_frame - 500.0).abs() < 1e-6);
        // No reel yet: the raw footage fills the width at its own scale.
        let (per_frame, squeeze) = strip(&stream(), Frames::ZERO, 1.0).fit(500.0);
        assert_eq!(squeeze, 1.0);
        assert!((minutes(121.0).seconds() * 30.0 * per_frame - 500.0).abs() < 1e-6);
    }

    #[test]
    fn zoomed_in_the_raw_footage_is_at_the_reels_scale() {
        let s = strip(&stream(), REEL, 1.0);
        let (per_frame, squeeze) = s.fit(1000.0);
        assert!(squeeze > 1.0);
        assert_eq!(s.squeeze_at(1000.0, per_frame), squeeze);
        assert_eq!(s.squeeze_at(1000.0, per_frame * 1.2), 1.0);
    }

    #[test]
    fn a_moment_of_raw_footage_keeps_its_time_at_another_squeeze() {
        let squeezed = strip(&stream(), REEL, 4.0);
        let loose = strip(&stream(), REEL, 1.0);
        let place = squeezed.raw[0].from + 1000.0;
        let moved = squeezed.place_at_squeeze(place, 1.0);
        assert_eq!(squeezed.at(place), loose.at(moved));
        assert_eq!(squeezed.place_at_squeeze(10.0, 1.0), 10.0);
    }
}
