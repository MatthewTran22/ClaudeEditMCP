//! What goes on the timeline when something from the left panel is added at the playhead, or dropped.
//! The timeline uses the same functions for a drop, so a click and a drop always give the same thing.

use editor_core::library::Span;
use editor_core::*;

/// How long a picture lasts when it is put on the timeline.
pub const STILL_SECONDS: f64 = 4.0;
/// A sound shorter than this is a sound effect; a longer one is music.
pub const SHORT_SOUND_SECONDS: f64 = 10.0;

fn seconds(t: &Timeline, s: f64) -> Frames {
    t.rate.frames(Ticks::from_seconds(s), 100).max(Frames(1))
}

fn whole(kind: &MediaKind) -> Span {
    Span {
        from: Ticks::ZERO,
        to: kind.length().unwrap_or(Ticks::from_seconds(STILL_SECONDS)),
    }
}

/// The lane a kind of thing lives on.
pub fn lane_of(what: &What) -> LaneKind {
    match what {
        What::Picture { .. } | What::Character { .. } | What::Prop { .. } => LaneKind::Overlay,
        What::Text { .. } | What::Chat { .. } => LaneKind::Text,
        What::Sound { .. } => LaneKind::SoundEffects,
        What::Zoom { .. }
        | What::Flash { .. }
        | What::Shake { .. }
        | What::Black { .. }
        | What::Grey
        | What::Cover { .. }
        | What::Split { .. } => LaneKind::Effects,
    }
}

/// A new thing on its lane, tied to the footage under `at`.
pub fn add_item(t: &Timeline, what: What, length: Frames, at: Frames) -> Command {
    let lane = lane_of(&what);
    Command::AddItem {
        timeline: t.id,
        item: Item {
            id: ItemId(0),
            lane,
            row: 0,
            start: lay_out(t).anchor_at(t, at, lane),
            end: End::After(length),
            what,
            by_hand: Vec::new(),
            inside: None,
        },
    }
}

/// "Add at playhead" for a file of the list. A long recording on an empty edit becomes raw footage;
/// a video goes on Main; a picture goes over the video (or on Main when there is none); sound goes on
/// its own lane. None for a file that cannot be placed.
pub fn add_media(t: &Timeline, media: &Media, at: Frames) -> Option<Vec<Command>> {
    let timeline = t.id;
    if t.takes_as_raw(&media.kind) {
        return Some(vec![Command::AddRaw {
            timeline,
            part: RawPart {
                media: media.id,
                span: whole(&media.kind),
            },
        }]);
    }
    let onto_main = match media.kind {
        MediaKind::Video { .. } => true,
        MediaKind::Image { .. } | MediaKind::Loop { .. } => t.main.is_empty(),
        MediaKind::Sound { .. } => false,
    };
    if onto_main {
        let end = lay_out_main(t).length;
        return Some(vec![Command::Insert {
            timeline,
            pieces: vec![NewPiece {
                source: Source::Media(media.id),
                span: whole(&media.kind),
            }],
            at: if at >= end {
                InsertAt::End
            } else {
                InsertAt::Frame(at)
            },
            slice: None,
        }]);
    }
    let length = seconds(
        t,
        media.kind.length().map_or(STILL_SECONDS, |l| l.seconds()),
    );
    let what = match media.kind {
        MediaKind::Sound { length: sound } => {
            let lane_is_effects = sound.seconds() < SHORT_SOUND_SECONDS;
            let what = What::Sound {
                media: media.id,
                from: Ticks::ZERO,
                volume: 100,
                fade_in: Frames::ZERO,
                fade_out: Frames::ZERO,
                talk_percent: 100,
                under_talk_percent: 100,
            };
            let lane = if lane_is_effects {
                LaneKind::SoundEffects
            } else {
                LaneKind::Music
            };
            return Some(vec![Command::AddItem {
                timeline,
                item: Item {
                    id: ItemId(0),
                    lane,
                    row: 0,
                    start: lay_out(t).anchor_at(t, at, lane),
                    end: End::After(length),
                    what,
                    by_hand: Vec::new(),
                    inside: None,
                },
            }]);
        }
        MediaKind::Image { width, height } | MediaKind::Loop { width, height, .. } => {
            // Half the frame wide, but never taller than the frame.
            let mut place = Place::default();
            let tall = place.width * t.shape.ratio() * height as f32 / width.max(1) as f32;
            place.width /= tall.max(1.0);
            What::Picture {
                media: media.id,
                from: Ticks::ZERO,
                place,
                crop: Crop::default(),
                volume: 100,
                enter: Motion::default(),
                leave: Motion::default(),
                moves: Vec::new(),
                path: Vec::new(),
                face: None,
            }
        }
        MediaKind::Video { .. } => return None,
    };
    Some(vec![add_item(t, what, length, at)])
}

/// The four starting points for text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextSample {
    Plain,
    Bold,
    Label,
    BigWord,
}

impl TextSample {
    pub const ALL: [TextSample; 4] = [
        TextSample::Plain,
        TextSample::Bold,
        TextSample::Label,
        TextSample::BigWord,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TextSample::Plain => "Plain",
            TextSample::Bold => "Bold",
            TextSample::Label => "Label",
            TextSample::BigWord => "Big word",
        }
    }

    /// The text, ready to put on a lane, and how long it lasts.
    pub fn what(self, t: &Timeline) -> (What, Frames) {
        let (text, size, bold, outline, background, y) = match self {
            TextSample::Plain => ("Your text", 0.06, false, Some("#000000"), None, 0.82),
            TextSample::Bold => ("Your text", 0.07, true, Some("#000000"), None, 0.82),
            TextSample::Label => ("Your text", 0.05, false, None, Some("#111111"), 0.9),
            TextSample::BigWord => ("WOW", 0.16, true, Some("#000000"), None, 0.5),
        };
        let place = Place {
            y,
            width: 0.8,
            ..Place::default()
        };
        let look = TextLook {
            size,
            bold,
            outline: outline.map(str::to_string),
            background: background.map(str::to_string),
            ..TextLook::default()
        };
        let enter = if self == TextSample::BigWord {
            Motion {
                kind: MotionKind::Pop,
                ..Motion::default()
            }
        } else {
            Motion::default()
        };
        (
            What::Text {
                text: text.into(),
                look,
                place,
                enter,
                leave: Motion::default(),
            },
            seconds(t, 3.0),
        )
    }
}

/// The things for the Effects tab that are an item on the Effects lane. A freeze frame is not one: it
/// cuts the footage under the playhead, see `freeze_at`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectSample {
    SlowPushIn,
    SnapZoom,
    ZoomAndHold,
    Flash,
    Shake,
    Black,
    BlackAndWhite,
    BlurBox,
}

impl EffectSample {
    pub const ZOOMS: [EffectSample; 3] = [
        EffectSample::SlowPushIn,
        EffectSample::SnapZoom,
        EffectSample::ZoomAndHold,
    ];
    pub const MOMENTS: [EffectSample; 2] = [EffectSample::Flash, EffectSample::Shake];
    pub const LOOKS: [EffectSample; 3] = [
        EffectSample::Black,
        EffectSample::BlackAndWhite,
        EffectSample::BlurBox,
    ];

    pub fn name(self) -> &'static str {
        match self {
            EffectSample::SlowPushIn => "Slow push in",
            EffectSample::SnapZoom => "Snap zoom",
            EffectSample::ZoomAndHold => "Zoom and hold",
            EffectSample::Flash => "Flash",
            EffectSample::Shake => "Shake",
            EffectSample::Black => "Black",
            EffectSample::BlackAndWhite => "Black and white",
            EffectSample::BlurBox => "Blur box",
        }
    }

    /// The path of the small drawing in its tile, in a 60 x 28 box.
    pub fn drawing(self) -> &'static str {
        match self {
            EffectSample::SlowPushIn => "M2 23 50 5h8",
            EffectSample::SnapZoom => "M2 23h18V5h38",
            EffectSample::ZoomAndHold => "M2 23 18 5h26l14 18",
            EffectSample::Flash => "M2 23h20l6-20 6 20h24",
            EffectSample::Shake => "M2 14h8l5-8 6 16 6-18 6 18 6-14 5 8h14",
            EffectSample::Black => "M2 23h10l8-18h20l8 18h10",
            EffectSample::BlackAndWhite => "M2 5h56M2 14h56M2 23h56",
            EffectSample::BlurBox => "M12 7h36v14H12z",
        }
    }

    pub fn what(self, t: &Timeline) -> (What, Frames) {
        let s = |x: f64| seconds(t, x);
        match self {
            EffectSample::SlowPushIn => (
                What::Zoom {
                    amount: 1.25,
                    x: 0.5,
                    y: 0.5,
                    arrive: s(3.0),
                    leave: Frames::ZERO,
                    ease: Ease::Soft,
                },
                s(3.0),
            ),
            EffectSample::SnapZoom => (
                What::Zoom {
                    amount: 1.5,
                    x: 0.5,
                    y: 0.5,
                    arrive: Frames::ZERO,
                    leave: s(0.2),
                    ease: Ease::Straight,
                },
                s(1.5),
            ),
            EffectSample::ZoomAndHold => (
                What::Zoom {
                    amount: 1.4,
                    x: 0.5,
                    y: 0.5,
                    arrive: s(0.4),
                    leave: s(0.4),
                    ease: Ease::Soft,
                },
                s(3.0),
            ),
            EffectSample::Flash => (What::Flash { strength: 0.8 }, s(0.3)),
            EffectSample::Shake => (What::Shake { strength: 0.5 }, s(0.5)),
            EffectSample::Black => (
                What::Black {
                    arrive: s(0.2),
                    leave: s(0.2),
                },
                s(1.0),
            ),
            EffectSample::BlackAndWhite => (What::Grey, s(3.0)),
            EffectSample::BlurBox => (
                What::Cover {
                    place: Place {
                        y: 0.88,
                        width: 0.8,
                        ..Place::default()
                    },
                    height: 0.1,
                },
                s(3.0),
            ),
        }
    }
}

/// The name of an effect as its tile says it, with its amount for a zoom: "Slow push in 1.3x". For the
/// Effects lane and Details.
pub fn effect_name(what: &What) -> String {
    match what {
        What::Zoom {
            amount,
            arrive,
            leave,
            ..
        } => {
            let kind = if *arrive == Frames::ZERO {
                EffectSample::SnapZoom
            } else if *leave == Frames::ZERO {
                EffectSample::SlowPushIn
            } else {
                EffectSample::ZoomAndHold
            };
            // "1.25x" and "1.4x", as in the mock.
            let amount = format!("{amount:.2}");
            let amount = amount.trim_end_matches('0').trim_end_matches('.');
            format!("{} {amount}x", kind.name())
        }
        What::Flash { .. } => EffectSample::Flash.name().into(),
        What::Shake { .. } => EffectSample::Shake.name().into(),
        What::Black { .. } => EffectSample::Black.name().into(),
        What::Grey => EffectSample::BlackAndWhite.name().into(),
        What::Cover { .. } => EffectSample::BlurBox.name().into(),
        What::Picture { .. }
        | What::Text { .. }
        | What::Sound { .. }
        | What::Split { .. }
        | What::Character { .. }
        | What::Prop { .. }
        | What::Chat { .. } => String::new(),
    }
}

/// "Freeze frame": hold the picture under the playhead for a second. None where there is no footage.
pub fn freeze_at(t: &Timeline, at: Frames) -> Option<Command> {
    let (clip, moment) = lay_out(t).footage_at(t, at)?;
    t.clip(clip)?.media()?;
    Some(Command::Freeze {
        clip,
        at: moment,
        length: seconds(t, 1.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::apply::By;

    fn media(kind: MediaKind) -> Media {
        Media {
            id: MediaId(0),
            name: "x.mp4".into(),
            path: "x.mp4".into(),
            fingerprint: "1".into(),
            kind,
            word_fixes: Vec::new(),
        }
    }

    fn video(seconds: f64) -> MediaKind {
        MediaKind::Video {
            length: Ticks::from_seconds(seconds),
            rate: Rate::THIRTY,
            width: 1280,
            height: 720,
            has_sound: true,
        }
    }

    /// A project with one short video on Main, ready for anything to be added to it.
    fn started() -> (Project, Library, TimelineId) {
        let mut p = Project::new("t");
        let library = Library::default();
        let add = Command::AddMedia {
            media: media(video(20.0)),
        };
        let made = apply(&mut p, &library, By::PERSON, &add).unwrap();
        let id = made.media[0];
        let t = p.timelines[0].id;
        let insert = Command::Insert {
            timeline: t,
            pieces: vec![NewPiece {
                source: Source::Media(id),
                span: Span {
                    from: Ticks::ZERO,
                    to: Ticks::from_seconds(20.0),
                },
            }],
            at: InsertAt::End,
            slice: None,
        };
        apply(&mut p, &library, By::PERSON, &insert).unwrap();
        (p, library, t)
    }

    #[test]
    fn every_sample_can_be_added_and_lands_on_its_own_lane() {
        let (mut p, library, t) = started();
        let timeline = p.timeline(t).unwrap().clone();
        let mut all: Vec<(What, Frames)> =
            TextSample::ALL.iter().map(|s| s.what(&timeline)).collect();
        for list in [
            &EffectSample::ZOOMS[..],
            &EffectSample::MOMENTS[..],
            &EffectSample::LOOKS[..],
        ] {
            all.extend(list.iter().map(|s| s.what(&timeline)));
        }
        for (what, length) in all {
            let command = add_item(&timeline, what.clone(), length, Frames(30));
            apply(&mut p, &library, By::PERSON, &command)
                .unwrap_or_else(|e| panic!("{what:?}: {}", e.message));
        }
        assert_eq!(p.timeline(t).unwrap().items.len(), 4 + 8);
    }

    #[test]
    fn a_freeze_frame_needs_footage_under_the_playhead() {
        let (mut p, library, t) = started();
        let timeline = p.timeline(t).unwrap().clone();
        let command = freeze_at(&timeline, Frames(60)).unwrap();
        apply(&mut p, &library, By::PERSON, &command).unwrap();
        assert!(freeze_at(&timeline, Frames(100_000)).is_none());
    }

    #[test]
    fn a_long_recording_on_an_empty_edit_is_raw_footage_and_anything_else_is_not() {
        let empty = Timeline::new(TimelineId(1), "Edit");
        let long = add_media(&empty, &media(video(7200.0)), Frames::ZERO).unwrap();
        assert!(matches!(long[0], Command::AddRaw { .. }));
        let short = add_media(&empty, &media(video(30.0)), Frames::ZERO).unwrap();
        assert!(matches!(short[0], Command::Insert { .. }));
        let (p, _, t) = started();
        let started = p.timeline(t).unwrap();
        let again = add_media(started, &media(video(7200.0)), Frames::ZERO).unwrap();
        assert!(matches!(again[0], Command::Insert { .. }));
    }

    #[test]
    fn sound_goes_to_music_or_sound_effects_by_length() {
        let (p, _, t) = started();
        let timeline = p.timeline(t).unwrap();
        for (seconds, lane) in [(2.0, LaneKind::SoundEffects), (120.0, LaneKind::Music)] {
            let sound = media(MediaKind::Sound {
                length: Ticks::from_seconds(seconds),
            });
            let made = add_media(timeline, &sound, Frames(10)).unwrap();
            let Command::AddItem { item, .. } = &made[0] else {
                panic!()
            };
            assert_eq!(item.lane, lane);
        }
    }

    #[test]
    fn effects_are_named_as_their_tiles() {
        let t = Timeline::new(TimelineId(1), "Edit 1");
        let named = |s: EffectSample| effect_name(&s.what(&t).0);
        assert_eq!(named(EffectSample::SlowPushIn), "Slow push in 1.25x");
        assert_eq!(named(EffectSample::SnapZoom), "Snap zoom 1.5x");
        assert_eq!(named(EffectSample::ZoomAndHold), "Zoom and hold 1.4x");
        assert_eq!(named(EffectSample::BlurBox), "Blur box");
    }
}
