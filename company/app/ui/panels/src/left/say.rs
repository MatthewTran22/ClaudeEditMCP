//! The words and small decisions of the left panel, apart from the drawing so they can be tested.

use std::collections::HashMap;

use editor_core::*;
use editor_messages::{Job, JobKind, JobState, MediaStatus, WordsStatus};

/// The four filters over the media list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Video,
    Images,
    Sound,
}

impl Filter {
    pub const EACH: [Filter; 4] = [Filter::All, Filter::Video, Filter::Images, Filter::Sound];

    pub fn name(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Video => "Video",
            Filter::Images => "Images",
            Filter::Sound => "Sound",
        }
    }

    pub fn takes(self, kind: &MediaKind) -> bool {
        match self {
            Filter::All => true,
            Filter::Video => matches!(kind, MediaKind::Video { .. } | MediaKind::Loop { .. }),
            Filter::Images => matches!(kind, MediaKind::Image { .. }),
            Filter::Sound => matches!(kind, MediaKind::Sound { .. }),
        }
    }
}

/// "1.8 s", "3:42", "1280 x 800".
pub fn length_text(kind: &MediaKind) -> String {
    match kind {
        MediaKind::Image { width, height } => format!("{width} x {height}"),
        MediaKind::Video { length, .. }
        | MediaKind::Loop { length, .. }
        | MediaKind::Sound { length } => {
            if length.seconds() < 20.0 {
                format!("{:.1} s", length.seconds())
            } else {
                editor_core::words::clock(*length)
            }
        }
    }
}

/// Whether a name has what the person typed in the search box, without caring about capitals.
pub fn has_text(name: &str, needle: &str) -> bool {
    let needle = needle.trim().to_lowercase();
    needle.is_empty() || name.to_lowercase().contains(&needle)
}

/// What stands where the length does, while there is something to say. A problem is `bad`.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub text: String,
    pub bad: bool,
    /// The whole message, for the tooltip.
    pub more: Option<String>,
}

fn state(text: &str) -> Option<State> {
    Some(State {
        text: text.into(),
        bad: false,
        more: None,
    })
}

/// `music`: a sound file with no picture, where nobody needs to speak.
pub fn state_of(status: &MediaStatus, has_sound: bool, music: bool) -> Option<State> {
    if status.missing {
        return Some(State {
            text: "File missing".into(),
            bad: true,
            more: None,
        });
    }
    if status.ready < 100 {
        return state(&format!("Getting ready {}%", status.ready));
    }
    if !has_sound {
        return None;
    }
    match &status.words {
        WordsStatus::Working { percent } => state(&format!("Getting the words {percent}%")),
        WordsStatus::Partial { percent } => state(&format!("Words made for {percent}%")),
        // Made when someone asks. Never "No words" for what was not listened to.
        WordsStatus::NotStarted => state("Words not made yet"),
        WordsStatus::NoSpeech => state("No words"),
        WordsStatus::Done => None,
        WordsStatus::Failed { message } => Some(State {
            // Music without words is no problem: the reason stays on hover, quietly.
            text: if music {
                "No words".into()
            } else {
                words_badge(message).into()
            },
            bad: !music,
            more: Some(format!(
                "{message} To try again, right-click and choose Get all the words."
            )),
        }),
    }
}

/// "Getting the words 34%" for the first of these files whose words are being made, so that the
/// Words tab can say why a list is short.
pub fn words_progress(
    statuses: &HashMap<MediaId, MediaStatus>,
    files: &[MediaId],
) -> Option<String> {
    files.iter().find_map(|id| match &statuses.get(id)?.words {
        WordsStatus::Working { percent } => Some(format!("Getting the words {percent}%")),
        _ => None,
    })
}

/// The two or three words that stand in a row for a long problem with the words.
pub fn words_badge(message: &str) -> &'static str {
    let lower = message.to_lowercase();
    if lower.contains("model") && (lower.contains("missing") || lower.contains("not found")) {
        "Speech model missing"
    } else {
        "Words failed"
    }
}

/// How many times an edit uses a file: clips, and things on the other lanes. Raw footage that nobody
/// edited yet is not use.
pub fn used(t: &Timeline, media: MediaId) -> usize {
    let clips = t
        .main
        .iter()
        .filter(|c| c.is_live() && c.source == Source::Media(media))
        .count();
    clips
        + t.items
            .iter()
            .filter(|i| i.what.media() == Some(media))
            .count()
}

/// The line at the bottom of the panel: what is shown always, and what only a wide panel has room for.
pub fn job_line(job: &Job) -> (String, Option<String>) {
    let short = format!("{}, {}%", job.title, job.percent);
    let left = job.seconds_left.map(|s| match s {
        0..=59 => format!(", about {s} s left"),
        s => format!(", about {} min left", s.div_ceil(60)),
    });
    match job.state {
        JobState::Paused => (format!("{short}, paused"), None),
        _ => (short, left),
    }
}

/// The job that the line at the bottom is about: the running one, else the first that waits. Exports
/// have their own place in the top bar.
pub fn shown_job(jobs: &[Job]) -> Option<&Job> {
    let works = |j: &&Job| {
        matches!(j.kind, JobKind::GettingReady { .. } | JobKind::Words { .. })
            && matches!(
                j.state,
                JobState::Running | JobState::Waiting | JobState::Paused
            )
    };
    jobs.iter()
        .filter(works)
        .find(|j| j.state == JobState::Running)
        .or_else(|| jobs.iter().find(works))
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_messages::{JobId, PlayFrom};

    fn status(ready: u8, words: WordsStatus, missing: bool) -> MediaStatus {
        MediaStatus {
            id: MediaId(1),
            missing,
            plays: PlayFrom::Unknown,
            ready,
            words,
            app_sound: false,
            words_heard: Vec::new(),
        }
    }

    #[test]
    fn a_row_says_one_thing_at_a_time_and_nothing_when_all_is_well() {
        let words = |w| status(100, w, false);
        assert_eq!(state_of(&words(WordsStatus::Done), true, false), None);
        assert_eq!(state_of(&words(WordsStatus::NoSpeech), false, false), None);
        assert_eq!(
            state_of(&words(WordsStatus::Working { percent: 34 }), true, false)
                .unwrap()
                .text,
            "Getting the words 34%"
        );
        assert_eq!(
            state_of(&status(40, WordsStatus::Done, false), true, false)
                .unwrap()
                .text,
            "Getting ready 40%"
        );
        let gone = state_of(&status(100, WordsStatus::Done, true), true, false).unwrap();
        assert!(gone.bad && gone.text == "File missing");
        let failed = state_of(
            &words(WordsStatus::Failed {
                message: "the speech model is missing".into(),
            }),
            true,
            false,
        )
        .unwrap();
        assert_eq!(failed.text, "Speech model missing");
        assert!(failed.bad && failed.more.is_some());
        // Words are made when asked for. What nobody asked for is "not made yet", never "No words".
        assert_eq!(
            state_of(&words(WordsStatus::NotStarted), true, false)
                .unwrap()
                .text,
            "Words not made yet"
        );
        assert_eq!(
            state_of(&words(WordsStatus::Partial { percent: 12 }), true, false)
                .unwrap()
                .text,
            "Words made for 12%"
        );
        assert_eq!(
            state_of(&words(WordsStatus::NoSpeech), true, false)
                .unwrap()
                .text,
            "No words"
        );
        let music = state_of(
            &words(WordsStatus::Failed {
                message: "Whisper wrote no words.".into(),
            }),
            true,
            true,
        )
        .unwrap();
        assert!(!music.bad && music.text == "No words");
        assert!(music.more.unwrap().contains("try again"));
    }

    #[test]
    fn the_words_tab_says_when_the_words_are_still_being_written() {
        let mut all = HashMap::new();
        all.insert(MediaId(1), status(100, WordsStatus::Done, false));
        all.insert(
            MediaId(2),
            status(100, WordsStatus::Working { percent: 34 }, false),
        );
        assert_eq!(words_progress(&all, &[MediaId(1), MediaId(3)]), None);
        assert_eq!(
            words_progress(&all, &[MediaId(1), MediaId(2)]).as_deref(),
            Some("Getting the words 34%")
        );
    }

    #[test]
    fn filters_and_search() {
        let video = MediaKind::Video {
            length: Ticks::from_seconds(5.0),
            rate: Rate::THIRTY,
            width: 2,
            height: 2,
            has_sound: false,
        };
        assert!(
            Filter::Video.takes(&video)
                && !Filter::Sound.takes(&video)
                && Filter::All.takes(&video)
        );
        assert!(Filter::Images.takes(&MediaKind::Image {
            width: 1,
            height: 1
        }));
        assert!(has_text("Flight-Stream.mp4", " stream "));
        assert!(has_text("a", ""));
        assert!(!has_text("lake.jpg", "stream"));
    }

    #[test]
    fn lengths_are_short_for_short_files() {
        let sound = |s| MediaKind::Sound {
            length: Ticks::from_seconds(s),
        };
        assert_eq!(length_text(&sound(1.8)), "1.8 s");
        assert_eq!(length_text(&sound(222.0)), "3:42");
        assert_eq!(
            length_text(&MediaKind::Image {
                width: 1280,
                height: 800
            }),
            "1280 x 800"
        );
    }

    #[test]
    fn use_counts_live_clips_and_things_but_not_raw_footage() {
        let mut t = Timeline::new(TimelineId(1), "Edit");
        t.raw.push(RawPart {
            media: MediaId(1),
            span: library::Span {
                from: Ticks::ZERO,
                to: Ticks::from_seconds(900.0),
            },
        });
        assert_eq!(used(&t, MediaId(1)), 0);
    }

    #[test]
    fn the_job_line_has_a_short_and_a_long_part() {
        let job = |state, seconds_left| Job {
            id: JobId(1),
            kind: JobKind::Words { media: MediaId(1) },
            title: "Getting the words".into(),
            percent: 62,
            seconds_left,
            state,
        };
        let (short, long) = job_line(&job(JobState::Running, Some(230)));
        assert_eq!(
            (short.as_str(), long.as_deref()),
            ("Getting the words, 62%", Some(", about 4 min left"))
        );
        assert_eq!(
            job_line(&job(JobState::Running, Some(40))).1.as_deref(),
            Some(", about 40 s left")
        );
        assert_eq!(
            job_line(&job(JobState::Paused, Some(40))).0,
            "Getting the words, 62%, paused"
        );
        let all = [job(JobState::Waiting, None), job(JobState::Running, None)];
        assert_eq!(shown_job(&all).unwrap().state, JobState::Running);
        assert!(shown_job(&[]).is_none());
    }
}
