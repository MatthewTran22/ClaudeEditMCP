//! Small builders shared by the tests: a project with one long video, and speech that is said at known times.
#![allow(dead_code)]

use editor_core::apply::By;
use editor_core::*;

pub fn seconds(s: f64) -> Ticks {
    Ticks::from_seconds(s)
}

pub fn span(from: f64, to: f64) -> Span {
    Span {
        from: seconds(from),
        to: seconds(to),
    }
}

pub fn video(name: &str, length: f64, height: u32) -> Media {
    let kind = MediaKind::Video {
        length: seconds(length),
        rate: Rate::THIRTY,
        width: height * 16 / 9,
        height,
        has_sound: true,
    };
    Media {
        id: MediaId(0),
        name: name.into(),
        path: name.into(),
        fingerprint: name.into(),
        kind,
        word_fixes: vec![],
    }
}

/// A project whose first edit holds one clip of the whole video, and the id of that video.
pub fn with_stream(length: f64, height: u32) -> (Project, MediaId) {
    let mut project = Project::new("test");
    let library = Library::default();
    let id = apply(
        &mut project,
        &library,
        By::PERSON,
        &Command::AddMedia {
            media: video("stream.mp4", length, height),
        },
    )
    .unwrap()
    .media[0];
    let pieces = vec![NewPiece {
        source: Source::Media(id),
        span: span(0.0, length),
    }];
    apply(
        &mut project,
        &library,
        By::PERSON,
        &Command::Insert {
            timeline: TimelineId(1),
            pieces,
            at: InsertAt::End,
            slice: None,
        },
    )
    .unwrap();
    (project, id)
}

/// Speech from sentences `(from, to, text)`: the words share the time evenly, the sound is loud while
/// they are said and quiet between them, and every quiet stretch of 120 ms or more is listed.
pub fn talk(sentences: &[(f64, f64, &str)]) -> Speech {
    let mut words = Vec::new();
    for (from, to, text) in sentences {
        let each: Vec<&str> = text.split_whitespace().collect();
        let step = (to - from) / each.len() as f64;
        for (i, w) in each.iter().enumerate() {
            let start = from + step * i as f64;
            words.push(Word {
                start: seconds(start),
                end: seconds(start + step - 0.04),
                text: w.to_string(),
                unsure: false,
            });
        }
    }
    let end = sentences.last().map_or(1.0, |s| s.1) + 3.0;
    let mut loudness = vec![3u8; (end * 100.0) as usize];
    for (from, to, _) in sentences {
        loudness[(from * 100.0) as usize..(to * 100.0) as usize].fill(60);
    }
    let mut quiet = Vec::new();
    let mut last = 0.0;
    for (from, to, _) in sentences {
        if from - last >= 0.12 {
            quiet.push(span(last, *from));
        }
        last = *to;
    }
    quiet.push(span(last, end));
    Speech {
        words,
        loudness,
        quiet,
        heard: vec![span(0.0, end)],
        finished: true,
    }
}

pub fn library_with(media: MediaId, speech: Speech) -> Library {
    let mut library = Library::default();
    library.speech.insert(media, std::sync::Arc::new(speech));
    library
}

pub fn run(project: &mut Project, library: &Library, by: By, command: Command) -> Made {
    apply(project, library, by, &command).unwrap_or_else(|e| panic!("{command:?}: {e}"))
}

pub fn length(project: &Project) -> Frames {
    lay_out(&project.timelines[0]).length
}
