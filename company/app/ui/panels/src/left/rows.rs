//! The lines of the Words panel, worked out apart from the drawing so they can be tested. The panel
//! draws only the lines in view, so everything here must be cheap for 16,539 words.

use std::ops::Range;

use editor_core::change::Author;
use editor_core::library::Span;
use editor_core::words::{self, ShownWord};
use editor_core::*;

/// One word of the list, whose place in the list is its number.
#[derive(Clone, Debug, PartialEq)]
pub struct W {
    pub media: MediaId,
    /// The use of the footage it belongs to. None in "Whole file".
    pub clip: Option<ClipId>,
    pub key: WordKey,
    pub start: Ticks,
    pub end: Ticks,
    pub text: String,
    pub fixed: bool,
    /// In a piece that was cut out: shown struck through.
    pub gone: bool,
}

/// What stands at the left of a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Label {
    /// A time on the video in "This edit", or in the file in "Whole file".
    Time(Ticks),
    /// The first line of a cut piece.
    Cut { by_claude: bool },
    /// The next line of a cut piece.
    Blank,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub words: Range<usize>,
    pub label: Label,
    /// The cut piece that "Bring back" brings back, on its first line.
    pub bring_back: Option<ClipId>,
}

/// The words of one use of a file, or of the whole file, side by side in `Rows::words`.
#[derive(Clone, Debug, PartialEq)]
struct Group {
    media: MediaId,
    clip: Option<ClipId>,
    words: Range<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rows {
    pub words: Vec<W>,
    pub lines: Vec<Line>,
    groups: Vec<Group>,
}

/// Which lines a row of 24 px can hold: about this many letters for each pixel of width.
pub const PIXELS_PER_LETTER: f64 = 6.7;

/// Cut a list of words into lines of about `chars` letters. A sentence that ends late in a line, and a
/// pause of a second, end it too, so that a line is something that was said together.
pub fn break_lines(words: &[W], chars: usize) -> Vec<Range<usize>> {
    let chars = chars.max(8);
    let mut lines = Vec::new();
    let mut from = 0;
    let mut width = 0;
    for (i, w) in words.iter().enumerate() {
        let len = w.text.chars().count() + 1;
        if width > 0 && width + len > chars {
            lines.push(from..i);
            (from, width) = (i, 0);
        }
        width += len;
        let next = words.get(i + 1);
        let pause = next.is_some_and(|n| (n.start.seconds() - w.end.seconds()) > 1.0);
        let sentence = words::ends_sentence(&w.text) && width * 100 >= chars * 55;
        if next.is_none() || sentence || (pause && width * 100 >= chars * 30) {
            lines.push(from..i + 1);
            (from, width) = (i + 1, 0);
        }
    }
    lines
}

fn from_shown(media: MediaId, clip: Option<ClipId>, gone: bool, w: ShownWord) -> W {
    W {
        media,
        clip,
        key: w.key,
        start: w.start,
        end: w.end,
        text: w.text,
        fixed: w.fixed,
        gone,
    }
}

impl Rows {
    fn push_group(
        &mut self,
        media: MediaId,
        clip: Option<ClipId>,
        words: Vec<W>,
        chars: usize,
        label_of: impl Fn(&W, bool) -> Label,
        bring_back: Option<ClipId>,
    ) {
        if words.is_empty() {
            return;
        }
        let first = self.words.len();
        let lines = break_lines(&words, chars);
        self.words.extend(words);
        self.groups.push(Group {
            media,
            clip,
            words: first..self.words.len(),
        });
        for (n, range) in lines.into_iter().enumerate() {
            let range = first + range.start..first + range.end;
            self.lines.push(Line {
                label: label_of(&self.words[range.start], n == 0),
                bring_back: bring_back.filter(|_| n == 0),
                words: range,
            });
        }
    }

    /// "This edit": the words of every clip in playing order, with the cut pieces struck through where
    /// they were cut. Nothing for a part that is raw footage: that is "Whole file".
    pub fn this_edit(
        project: &Project,
        library: &Library,
        t: &Timeline,
        layout: &Layout,
        chars: usize,
    ) -> Rows {
        let mut rows = Rows::default();
        for (i, clip) in t.main.iter().enumerate() {
            let Source::Media(id) = clip.source else {
                continue;
            };
            let (Some(media), Some(speech)) = (project.media(id), library.speech.get(&id)) else {
                continue;
            };
            let heard = words::shown_words(media, speech, clip.start, clip.end(t.rate));
            let gone = clip.cut.is_some();
            let words: Vec<W> = heard
                .into_iter()
                .map(|w| from_shown(id, Some(clip.id), gone, w))
                .collect();
            let start = layout.starts.get(i).copied().unwrap_or_default();
            // Where on the video this word is said.
            let on_video = |w: &W| {
                let at = start + clip.offset_of(w.start, t.rate).max(Frames::ZERO);
                Ticks::from_seconds(at.seconds(t.rate))
            };
            match &clip.cut {
                Some(note) => rows.push_group(
                    id,
                    Some(clip.id),
                    words,
                    chars,
                    |_, first| {
                        if first {
                            Label::Cut {
                                by_claude: note.by == Author::Claude && clip.kept.is_empty(),
                            }
                        } else {
                            Label::Blank
                        }
                    },
                    Some(clip.id),
                ),
                None => rows.push_group(
                    id,
                    Some(clip.id),
                    words,
                    chars,
                    |w, _| Label::Time(on_video(w)),
                    None,
                ),
            }
        }
        rows
    }

    /// "Whole file": every word of one recording.
    pub fn whole_file(project: &Project, library: &Library, id: MediaId, chars: usize) -> Rows {
        let mut rows = Rows::default();
        let (Some(media), Some(speech)) = (project.media(id), library.speech.get(&id)) else {
            return rows;
        };
        let heard = words::shown_words(media, speech, Ticks::ZERO, Ticks(i64::MAX / 2));
        let words = heard
            .into_iter()
            .map(|w| from_shown(id, None, false, w))
            .collect();
        rows.push_group(id, None, words, chars, |w, _| Label::Time(w.start), None);
        rows
    }

    /// The word being said at a moment of a file, in one use of it (`clip`) or in "Whole file" (None).
    pub fn now(&self, media: MediaId, clip: Option<ClipId>, at: Ticks) -> Option<usize> {
        let group = self
            .groups
            .iter()
            .find(|g| g.media == media && (g.clip == clip || clip.is_none() && g.clip.is_none()))?;
        let words = &self.words[group.words.clone()];
        let after = words.partition_point(|w| w.start <= at);
        let i = after.checked_sub(1)?;
        // Between two sentences nothing is being said: a word stays marked for half a second at most.
        let held = words[i].end + Ticks::from_seconds(0.5);
        let limit = words.get(i + 1).map_or(held, |next| next.start.min(held));
        (at < limit.max(words[i].end)).then_some(group.words.start + i)
    }

    /// The line a word is in.
    pub fn line_of(&self, word: usize) -> Option<usize> {
        let after = self.lines.partition_point(|l| l.words.start <= word);
        after.checked_sub(1)
    }

    /// Every word that is part of something the person searched for, and the first word of each place.
    pub fn find(&self, needle: &str) -> (Vec<usize>, Vec<usize>) {
        let wanted: Vec<String> = needle
            .split_whitespace()
            .map(words::plain)
            .filter(|w| !w.is_empty())
            .collect();
        let (mut marked, mut places) = (Vec::new(), Vec::new());
        if wanted.is_empty() {
            return (marked, places);
        }
        let plain: Vec<String> = self.words.iter().map(|w| words::plain(&w.text)).collect();
        let n = wanted.len();
        let mut i = 0;
        while i + n <= plain.len() {
            let fits = (0..n).all(|k| {
                let word = &plain[i + k];
                match (k, n) {
                    (_, 1) => word.contains(&wanted[0]),
                    (0, _) => word.ends_with(&wanted[0]),
                    (k, _) if k == n - 1 => word.starts_with(&wanted[k]),
                    (k, _) => *word == wanted[k],
                }
            });
            if fits {
                marked.extend(i..i + n);
                places.push(i);
                i += n;
            } else {
                i += 1;
            }
        }
        (marked, places)
    }

    /// How long and how many, for "12 words, 4.2 s" under the list.
    pub fn length_of(&self, picked: Range<usize>) -> Ticks {
        match (
            self.words.get(picked.start),
            self.words.get(picked.end.saturating_sub(1)),
        ) {
            (Some(a), Some(b)) if a.media == b.media => Ticks((b.end - a.start).0.max(0)),
            _ => Ticks::ZERO,
        }
    }

    /// "Delete" in "This edit": cut what was picked out of the clips it is in. One cut for each clip.
    pub fn cut(&self, library: &Library, picked: Range<usize>) -> Vec<Command> {
        let mut commands = Vec::new();
        let mut i = picked.start;
        while i < picked.end.min(self.words.len()) {
            let first = &self.words[i];
            let mut last = i;
            while last + 1 < picked.end.min(self.words.len())
                && self.words[last + 1].clip == first.clip
            {
                last += 1;
            }
            let (clip, gone) = (first.clip, first.gone);
            if let (Some(clip), false, Some(speech)) =
                (clip, gone, library.speech.get(&first.media))
                && let Ok(span) = words::span_of_words(speech, first.key, self.words[last].key)
            {
                commands.push(Command::Cut {
                    clip,
                    spans: vec![span],
                    why: "cut by hand".into(),
                });
            }
            i = last + 1;
        }
        commands
    }

    /// The stretch of a file that the picked words say, cut at quiet places.
    pub fn span_of(&self, library: &Library, picked: Range<usize>) -> Option<(MediaId, Span)> {
        let (first, last) = (
            self.words.get(picked.start)?,
            self.words.get(picked.end.checked_sub(1)?)?,
        );
        let speech = library.speech.get(&first.media)?;
        (first.media == last.media)
            .then(|| words::span_of_words(speech, first.key, last.key).ok())
            .flatten()
            .map(|span| (first.media, span))
    }
}

/// Where on the video a moment of a file is shown, when a clip that is not cut has it.
pub fn frame_of_moment(t: &Timeline, layout: &Layout, media: MediaId, at: Ticks) -> Option<Frames> {
    t.main
        .iter()
        .find(|c| {
            c.is_live() && c.source == Source::Media(media) && c.start <= at && at < c.end(t.rate)
        })
        .and_then(|c| layout.frame_of(t, c.id, at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::apply::By;
    use std::sync::Arc;

    fn word(at: f64, text: &str) -> Word {
        Word {
            start: Ticks::from_seconds(at),
            end: Ticks::from_seconds(at + 0.3),
            text: text.into(),
            unsure: false,
        }
    }

    /// "one two three. four five six seven" at 0, 0.5, 1 ... , with a long pause after "three.".
    fn story() -> (Project, Library, TimelineId, MediaId) {
        let mut p = Project::new("t");
        let mut library = Library::default();
        let media = Media {
            id: MediaId(0),
            name: "a.mp4".into(),
            path: "a.mp4".into(),
            fingerprint: "1".into(),
            kind: MediaKind::Video {
                length: Ticks::from_seconds(20.0),
                rate: Rate::THIRTY,
                width: 1280,
                height: 720,
                has_sound: true,
            },
            word_fixes: Vec::new(),
        };
        let id = apply(&mut p, &library, By::PERSON, &Command::AddMedia { media })
            .unwrap()
            .media[0];
        let texts = [
            (0.0, "one"),
            (0.5, "two"),
            (1.0, "three."),
            (4.0, "four"),
            (4.5, "five"),
            (5.0, "six"),
            (5.5, "seven"),
        ];
        let speech = Speech {
            words: texts.iter().map(|(a, t)| word(*a, t)).collect(),
            loudness: Vec::new(),
            quiet: Vec::new(),
            heard: Vec::new(),
            finished: true,
        };
        library.speech.insert(id, Arc::new(speech));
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
        (p, library, t, id)
    }

    #[test]
    fn lines_break_at_the_width_a_pause_and_the_end_of_a_sentence() {
        let (p, library, ..) = story();
        let id = p.media[0].id;
        let rows = Rows::whole_file(&p, &library, id, 40);
        let lines: Vec<Range<usize>> = rows.lines.iter().map(|l| l.words.clone()).collect();
        // "one two three. " is a short sentence, but the pause after it ends the line.
        assert_eq!(lines, vec![0..3, 3..7]);
        let narrow = Rows::whole_file(&p, &library, id, 12);
        assert!(narrow.lines.len() > 2);
        assert!(narrow.lines.iter().all(|l| !l.words.is_empty()));
        assert_eq!(narrow.lines.last().unwrap().words.end, 7);
    }

    #[test]
    fn finds_the_word_being_said_and_goes_quiet_between_sentences() {
        let (p, library, _, id) = story();
        let rows = Rows::whole_file(&p, &library, id, 40);
        assert_eq!(rows.now(id, None, Ticks::from_seconds(0.6)), Some(1));
        assert_eq!(rows.now(id, None, Ticks::from_seconds(1.2)), Some(2));
        assert_eq!(rows.now(id, None, Ticks::from_seconds(3.0)), None);
        assert_eq!(rows.now(id, None, Ticks::from_seconds(100.0)), None);
        assert_eq!(rows.now(MediaId(9), None, Ticks::ZERO), None);
    }

    #[test]
    fn search_marks_words_and_phrases() {
        let (p, library, _, id) = story();
        let rows = Rows::whole_file(&p, &library, id, 40);
        assert_eq!(rows.find("fi").1, vec![4]);
        assert_eq!(rows.find("Three four").1, vec![2]);
        assert_eq!(rows.find("three four").0, vec![2, 3]);
        assert!(rows.find("   ").1.is_empty());
        assert!(rows.find("nothing like it").1.is_empty());
    }

    #[test]
    fn this_edit_shows_cut_pieces_struck_through_with_bring_back() {
        let (mut p, library, t, id) = story();
        let rows = Rows::this_edit(
            &p,
            &library,
            p.timeline(t).unwrap(),
            &lay_out(p.timeline(t).unwrap()),
            60,
        );
        assert_eq!(rows.words.len(), 7);
        let commands = rows.cut(&library, 3..5);
        assert_eq!(commands.len(), 1);
        for c in &commands {
            apply(&mut p, &library, By::PERSON, c).unwrap();
        }
        let timeline = p.timeline(t).unwrap();
        let after = Rows::this_edit(&p, &library, timeline, &lay_out(timeline), 60);
        let gone: Vec<&str> = after
            .words
            .iter()
            .filter(|w| w.gone)
            .map(|w| w.text.as_str())
            .collect();
        assert_eq!(gone, vec!["four", "five"]);
        let back: Vec<&Line> = after
            .lines
            .iter()
            .filter(|l| l.bring_back.is_some())
            .collect();
        assert_eq!(back.len(), 1);
        assert!(matches!(back[0].label, Label::Cut { by_claude: false }));
        // What is cut cannot be cut again.
        let first_gone = after.words.iter().position(|w| w.gone).unwrap();
        assert!(after.cut(&library, first_gone..first_gone + 2).is_empty());
        let _ = id;
    }

    #[test]
    fn the_time_of_a_line_in_this_edit_is_on_the_video_not_in_the_file() {
        let (mut p, library, t, _) = story();
        let rows = Rows::this_edit(
            &p,
            &library,
            p.timeline(t).unwrap(),
            &lay_out(p.timeline(t).unwrap()),
            60,
        );
        let cut = rows.cut(&library, 0..3);
        apply(&mut p, &library, By::PERSON, &cut[0]).unwrap();
        let timeline = p.timeline(t).unwrap();
        let after = Rows::this_edit(&p, &library, timeline, &lay_out(timeline), 60);
        let live = after
            .lines
            .iter()
            .find(|l| matches!(l.label, Label::Time(_)))
            .unwrap();
        // "four" is said 4 s into the file but the first 1 s was cut: it now comes within the first seconds.
        let Label::Time(at) = live.label else {
            unreachable!()
        };
        assert!(at.seconds() < 4.0, "{}", at.seconds());
    }

    #[test]
    fn a_moment_of_a_file_is_found_on_the_video_unless_it_was_cut() {
        let (mut p, library, t, id) = story();
        let at = Ticks::from_seconds(4.5);
        let timeline = p.timeline(t).unwrap();
        assert_eq!(
            frame_of_moment(timeline, &lay_out(timeline), id, at),
            Some(Frames(135))
        );
        let rows = Rows::this_edit(&p, &library, timeline, &lay_out(timeline), 60);
        apply(&mut p, &library, By::PERSON, &rows.cut(&library, 3..5)[0]).unwrap();
        let timeline = p.timeline(t).unwrap();
        assert_eq!(frame_of_moment(timeline, &lay_out(timeline), id, at), None);
        assert_eq!(
            frame_of_moment(timeline, &lay_out(timeline), MediaId(9), at),
            None
        );
    }

    #[test]
    fn picked_words_become_one_stretch_of_one_file() {
        let (p, library, _, id) = story();
        let rows = Rows::whole_file(&p, &library, id, 40);
        let (media, span) = rows.span_of(&library, 3..6).unwrap();
        assert_eq!(media, id);
        assert!(span.from.seconds() <= 4.0 && span.to.seconds() >= 5.3);
        assert!(rows.length_of(3..6).seconds() > 1.0);
    }
}
