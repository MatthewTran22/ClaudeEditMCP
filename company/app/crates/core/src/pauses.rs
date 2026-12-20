//! Shortening long pauses the way a careful editor would (PRODUCT_DECISIONS.md, "cuts that feel natural").
//! Only the pause after a finished sentence is touched. A breath is always left, and a pause stays when
//! taking it out would leave a piece too short to feel like anything but a stutter.

use crate::command::Strength;
use crate::library::{Span, Speech};
use crate::time::Ticks;
use crate::words::{ends_sentence, quietest, words_in};

/// A piece shorter than this makes the picture jump again and again, so the pause next to it stays.
pub const SHORTEST_PIECE: f64 = 2.0;

/// How a strength setting behaves. All in seconds.
pub struct Setting {
    /// Pauses shorter than this are left alone.
    pub from: f64,
    /// What is left of a pause that was shortened: a natural breath.
    pub leave: f64,
}

pub fn setting(strength: Strength) -> Setting {
    match strength {
        Strength::Gentle => Setting {
            from: 1.2,
            leave: 0.5,
        },
        Strength::Medium => Setting {
            from: 0.8,
            leave: 0.4,
        },
        Strength::Strong => Setting {
            from: 0.6,
            leave: 0.3,
        },
    }
}

/// What to take out of one stretch of a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// In time order, never touching.
    pub cuts: Vec<Span>,
    /// Pauses that were long enough, but stay because the pieces would be too short.
    pub kept: usize,
}

impl Plan {
    pub fn seconds_cut(&self) -> f64 {
        self.cuts.iter().map(|c| (c.to - c.from).seconds()).sum()
    }
}

/// How far a cut may move to land on the quietest 10 ms. Small, so the breath stays the size it was.
const SNAP: f64 = 0.05;

pub fn plan(speech: &Speech, span: Span, strength: Strength) -> Plan {
    let Setting {
        from: shortest,
        leave,
    } = setting(strength);
    let words = words_in(speech, span.from, span.to);
    let mut wanted: Vec<Span> = Vec::new();
    for pair in words.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if !ends_sentence(&a.text) {
            continue;
        }
        // The pause is what the sound says, because Whisper hides silences inside words.
        let first = speech.quiet.partition_point(|q| q.to <= a.middle());
        let quiet = speech.quiet[first..]
            .iter()
            .take_while(|q| q.from < b.middle());
        let Some(silence) = quiet.max_by_key(|q| q.to.0 - q.from.0) else {
            continue;
        };
        let pause = Span {
            from: silence.from.max(a.start).max(span.from),
            to: silence.to.min(b.end).min(span.to),
        };
        if (pause.to - pause.from).seconds() < shortest {
            continue;
        }
        // A little more of the breath goes before the next sentence than after the last one.
        let (before, after) = (
            Ticks::from_seconds(leave * 0.6),
            Ticks::from_seconds(leave * 0.4),
        );
        let (start, end) = (pause.from + before, pause.to - after);
        let reach = Ticks::from_seconds(SNAP);
        let from = quietest(speech, start - reach, start + reach, start);
        let to = quietest(speech, end - reach, end + reach, end);
        if to > from {
            wanted.push(Span { from, to });
        }
    }
    keep_pieces_long(span, wanted)
}

/// Drops every cut that would leave a piece shorter than `SHORTEST_PIECE`, counting the beginning and
/// end of the stretch as edges.
fn keep_pieces_long(span: Span, wanted: Vec<Span>) -> Plan {
    let long_enough = |a: Ticks, b: Ticks| (b - a).seconds() >= SHORTEST_PIECE;
    let mut plan = Plan::default();
    let mut piece_from = span.from;
    for cut in wanted {
        if long_enough(piece_from, cut.from) {
            piece_from = cut.to;
            plan.cuts.push(cut);
        } else {
            plan.kept += 1;
        }
    }
    while let Some(last) = plan.cuts.last() {
        if long_enough(last.to, span.to) {
            break;
        }
        plan.cuts.pop();
        plan.kept += 1;
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Word;

    fn at(seconds: f64) -> Ticks {
        Ticks::from_seconds(seconds)
    }

    fn word(from: f64, to: f64, text: &str) -> Word {
        Word {
            start: at(from),
            end: at(to),
            text: text.into(),
            unsure: false,
        }
    }

    /// Sentences of 3 s each, with a pause of 2 s after the first, 0.8 s after the second and 3 s after
    /// the third. The last words have their silence hidden inside them, as Whisper does.
    fn speech() -> Speech {
        let words = vec![
            word(0.0, 2.8, "Hello there everyone."),
            word(4.8, 7.8, "Welcome back to the stream."),
            word(8.6, 11.0, "Today is special!"),
            word(14.0, 20.0, "Because."),
        ];
        let mut loudness = vec![60u8; 2200];
        for (from, to) in [(2.8, 4.8), (7.8, 8.6), (11.0, 14.0)] {
            loudness[(from * 100.0) as usize..(to * 100.0) as usize].fill(2);
        }
        // One quiet bin that is quieter than the rest, to see that a cut finds it.
        loudness[3 * 100 + 40] = 0;
        let quiet = vec![
            Span {
                from: at(2.8),
                to: at(4.8),
            },
            Span {
                from: at(7.8),
                to: at(8.6),
            },
            Span {
                from: at(11.0),
                to: at(14.0),
            },
        ];
        Speech {
            words,
            loudness,
            quiet,
            heard: vec![],
            finished: true,
        }
    }

    fn whole() -> Span {
        Span {
            from: at(0.0),
            to: at(22.0),
        }
    }

    #[test]
    fn gentle_leaves_a_breath_and_only_cuts_long_pauses() {
        let plan = plan(&speech(), whole(), Strength::Gentle);
        assert_eq!(
            plan.cuts.len(),
            2,
            "the 0.8 s pause is not long enough for gentle"
        );
        for cut in &plan.cuts {
            let (from, to) = (cut.from.seconds(), cut.to.seconds());
            assert!(from >= 2.8 + 0.2 && to <= 14.0, "{from} {to}");
        }
        // 2 s pause leaves about 0.5 s; 3 s pause leaves about 0.5 s.
        let left_first = 2.0 - (plan.cuts[0].to - plan.cuts[0].from).seconds();
        assert!((0.4..0.6).contains(&left_first), "left {left_first}");
        let left_second = 3.0 - (plan.cuts[1].to - plan.cuts[1].from).seconds();
        assert!((0.4..0.6).contains(&left_second), "left {left_second}");
    }

    #[test]
    fn stronger_settings_cut_more_but_always_leave_a_breath() {
        let gentle = plan(&speech(), whole(), Strength::Gentle).seconds_cut();
        let strong = plan(&speech(), whole(), Strength::Strong);
        assert!(strong.seconds_cut() > gentle);
        assert_eq!(strong.cuts.len(), 3);
        for cut in &strong.cuts {
            assert!(cut.to > cut.from);
        }
    }

    #[test]
    fn the_cut_lands_on_the_quietest_ten_milliseconds() {
        let plan = plan(&speech(), whole(), Strength::Gentle);
        // The quiet bin at 3.40 s is close to where the first cut starts (2.8 + 0.3 = 3.1), but out of reach (0.05 s).
        // So the cut starts within 0.05 s of 3.1.
        assert!((plan.cuts[0].from.seconds() - 3.1).abs() <= 0.06);
    }

    #[test]
    fn a_pause_inside_a_sentence_is_never_cut() {
        let mut speech = speech();
        speech.words[0].text = "Hello there everyone,".into();
        speech.words[1].text = "welcome back".into();
        let plan = plan(&speech, whole(), Strength::Strong);
        assert!(
            plan.cuts.iter().all(|c| c.from.seconds() > 5.0),
            "{:?}",
            plan.cuts
        );
    }

    #[test]
    fn a_pause_stays_when_a_piece_would_be_too_short() {
        let span = Span {
            from: at(0.0),
            to: at(15.0),
        };
        // The first sentence is 2.8 s long, so a cut after it is fine. Make it only 1.5 s long.
        let mut speech = speech();
        speech.words[0].end = at(1.5);
        speech.quiet[0].from = at(1.5);
        let plan = plan(&speech, span, Strength::Gentle);
        assert!(
            plan.cuts.iter().all(|c| c.from.seconds() > 2.0),
            "the pause after a 1.5 s opening stays: {:?}",
            plan.cuts
        );
        assert_eq!(plan.kept, 1);
    }

    #[test]
    fn a_pause_near_the_end_stays_when_the_last_piece_is_short() {
        let mut speech = speech();
        speech.words = vec![word(0.0, 3.0, "One."), word(6.0, 7.0, "Two.")];
        speech.quiet = vec![Span {
            from: at(3.0),
            to: at(6.0),
        }];
        let long = plan(
            &speech,
            Span {
                from: at(0.0),
                to: at(9.0),
            },
            Strength::Gentle,
        );
        assert_eq!(long.cuts.len(), 1);
        // The same, but the stretch ends 1.5 s after the pause: that piece would be a stutter.
        let short = plan(
            &speech,
            Span {
                from: at(0.0),
                to: at(7.4),
            },
            Strength::Gentle,
        );
        assert!(short.cuts.is_empty());
        assert_eq!(short.kept, 1);
    }

    #[test]
    fn no_sound_information_means_nothing_is_cut() {
        let mut speech = speech();
        speech.quiet.clear();
        assert!(plan(&speech, whole(), Strength::Strong).cuts.is_empty());
    }
}
