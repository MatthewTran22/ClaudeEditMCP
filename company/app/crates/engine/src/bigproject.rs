//! A big project for tests: the long video cut into 1,000 pieces that are kept, 1,000 that are cut
//! out, 500 things on the other lanes and 16,539 words. It is what the speed goals are measured on.

use std::path::Path;
use std::sync::Arc;

use editor_core::*;

use serde::Serialize;

pub const KEPT: usize = 1000;
pub const CUT: usize = 1000;
pub const ITEMS: usize = 500;
pub const WORDS: usize = 16_539;

#[derive(Debug)]
pub struct Made {
    pub clips: usize,
    pub items: usize,
    pub words: usize,
}

/// A file that `Saved` in the desk crate reads. Written here the same way, so that opening it is the
/// real thing.
#[derive(Serialize)]
struct Saved<'a> {
    project: &'a Project,
    now: u64,
    kept: u64,
    line: u64,
}

/// Write the project into `folder`, which must not be open. `video` is what `probe` said about the file.
pub fn make(folder: &Path, video: Media) -> Result<Made, Refused> {
    let cannot =
        |e: std::io::Error| refused("cannot_write", format!("Can't write the big project: {e}"));
    let length = video
        .kind
        .length()
        .ok_or_else(|| refused("not_a_video", "The test file has no length."))?;
    let media_id = MediaId(2);
    let video = Media {
        id: media_id,
        ..video
    };

    // Every pair is a piece that stays and a piece that was cut out, next to each other in the file.
    let rate = Rate::THIRTY;
    let pair_frames = (length.seconds() * 30.0 / KEPT as f64).floor() as i64;
    let kept_frames = (pair_frames * 55 / 100).max(1);
    let cut_frames = (pair_frames - kept_frames).max(1);
    let mut timeline = Timeline::new(TimelineId(1), "Edit 1");
    let mut next = 3;
    let mut take = || {
        next += 1;
        next - 1
    };
    for n in 0..KEPT.min(CUT) {
        let from = Frames(n as i64 * pair_frames);
        timeline.main.push(Clip::new(
            ClipId(take()),
            Source::Media(media_id),
            Ticks(rate.footage(from, 100).0),
            Frames(kept_frames),
        ));
        let mut cut = Clip::new(
            ClipId(take()),
            Source::Media(media_id),
            Ticks(rate.footage(from + Frames(kept_frames), 100).0),
            Frames(cut_frames),
        );
        cut.cut = Some(CutNote {
            by: Author::Claude,
            why: "silence".into(),
            whole: false,
        });
        timeline.main.push(cut);
    }
    let main_length = KEPT as i64 * kept_frames;
    let every = main_length / (ITEMS as i64 / 2);
    for n in 0..ITEMS / 2 {
        let at = Frames(n as i64 * every);
        let text = What::Text {
            text: format!("Moment {n}"),
            look: TextLook::default(),
            place: Place::default(),
            enter: Motion::default(),
            leave: Motion::default(),
        };
        let zoom = What::Zoom {
            amount: 1.3,
            x: 0.5,
            y: 0.5,
            arrive: Frames(12),
            leave: Frames(12),
            ease: Ease::Soft,
        };
        for (lane, what, start) in [
            (LaneKind::Text, text, at),
            (LaneKind::Effects, zoom, at + Frames(every / 2)),
        ] {
            let item = Item {
                id: ItemId(take()),
                lane,
                row: 0,
                start: Anchor::Timeline(start),
                end: End::After(Frames(60)),
                what,
                by_hand: Vec::new(),
                inside: None,
            };
            timeline.items.push(item);
        }
    }
    timeline.items.sort_by_key(|i| i.id);

    let project = Project {
        format: 1,
        name: "Big project".into(),
        media: vec![Arc::new(video)],
        timelines: vec![Arc::new(timeline.clone())],
        bin: Vec::new(),
        next_id: next,
        figures: Vec::new(),
    };
    // Words, spread over the whole file.
    let say = [
        "so", "the", "thing", "is", "that", "chat", "really", "wanted", "to", "see", "what",
        "happens", "when", "we", "press", "this",
    ];
    let spacing = length.seconds() / WORDS as f64;
    let words = (0..WORDS)
        .map(|i| Word {
            start: Ticks::from_seconds(i as f64 * spacing),
            end: Ticks::from_seconds(i as f64 * spacing + spacing * 0.7),
            text: say[i % say.len()].into(),
            unsure: false,
        })
        .collect();
    let speech = Speech {
        words,
        loudness: Vec::new(),
        quiet: Vec::new(),
        heard: vec![Span {
            from: Ticks::ZERO,
            to: length,
        }],
        finished: true,
    };

    std::fs::create_dir_all(folder.join("words")).map_err(cannot)?;
    let saved = Saved {
        project: &project,
        now: 0,
        kept: 0,
        line: 0,
    };
    std::fs::write(
        folder.join("project.json"),
        serde_json::to_vec(&saved).map_err(|e| refused("cannot_write", e.to_string()))?,
    )
    .map_err(cannot)?;
    std::fs::write(
        folder.join("words").join("m2.json"),
        serde_json::to_vec(&speech).map_err(|e| refused("cannot_write", e.to_string()))?,
    )
    .map_err(cannot)?;
    // No steps: the project starts from the file.
    let _ = std::fs::remove_file(folder.join("steps.jsonl"));
    Ok(Made {
        clips: timeline.main.len(),
        items: timeline.items.len(),
        words: WORDS,
    })
}

/// A project shaped like the founder's long edit, for the memory budget: the whole recording as raw
/// footage after a reel of 55 clips (about 29 minutes), 15 texts, and 46,308 words over the file (the
/// size of a real 8.5 hour recording's words). Sounds are put in afterwards by a script, because they
/// need the app's own sound files. `video` is what `probe` said about the file.
pub const LIKE_CLIPS: usize = 55;
pub const LIKE_TEXTS: usize = 15;
pub const LIKE_WORDS: usize = 46_308;

pub fn make_like_a_real_edit(folder: &Path, video: Media) -> Result<Made, Refused> {
    let cannot =
        |e: std::io::Error| refused("cannot_write", format!("Can't write the project: {e}"));
    let length = video
        .kind
        .length()
        .ok_or_else(|| refused("not_a_video", "The test file has no length."))?;
    let media_id = MediaId(2);
    let video = Media {
        id: media_id,
        ..video
    };
    let rate = Rate::THIRTY;
    let mut timeline = Timeline::new(TimelineId(1), "Edit 1");
    let mut next = 3;
    let mut take = || {
        next += 1;
        next - 1
    };
    let step = length.seconds() / LIKE_CLIPS as f64;
    let clip_frames = 32 * 30;
    for n in 0..LIKE_CLIPS {
        let from = Frames((n as f64 * step * 30.0) as i64);
        timeline.main.push(Clip::new(
            ClipId(take()),
            Source::Media(media_id),
            Ticks(rate.footage(from, 100).0),
            Frames(clip_frames),
        ));
    }
    let main_length = LIKE_CLIPS as i64 * clip_frames;
    for n in 0..LIKE_TEXTS {
        let at = Frames(n as i64 * (main_length / LIKE_TEXTS as i64));
        timeline.items.push(Item {
            id: ItemId(take()),
            lane: LaneKind::Text,
            row: 0,
            start: Anchor::Timeline(at),
            end: End::After(Frames(90)),
            what: What::Text {
                text: format!("Moment {n}"),
                look: TextLook::default(),
                place: Place::default(),
                enter: Motion::default(),
                leave: Motion::default(),
            },
            by_hand: Vec::new(),
            inside: None,
        });
    }
    timeline.raw.push(RawPart {
        media: media_id,
        span: Span {
            from: Ticks::ZERO,
            to: length,
        },
    });
    let project = Project {
        format: 1,
        name: "Memory test".into(),
        media: vec![Arc::new(video)],
        timelines: vec![Arc::new(timeline.clone())],
        bin: Vec::new(),
        figures: Vec::new(),
        next_id: next,
    };
    // About 3,000 different words, in a made-up speech, spread over the whole file in bursts.
    let syllables = [
        "ba", "ko", "ri", "te", "mu", "la", "so", "ne", "vi", "do", "pa", "ke", "chi", "no", "ta",
        "ru", "ge", "fa", "ni", "bo",
    ];
    let vocabulary: Vec<String> = (0..3000usize)
        .map(|i| {
            let n = 1 + i % 3;
            (0..n)
                .map(|k| syllables[(i / (k + 1) * 7 + k * 3) % syllables.len()])
                .collect::<String>()
        })
        .collect();
    let spacing = length.seconds() / LIKE_WORDS as f64;
    let mut seed = 12345u64;
    let words = (0..LIKE_WORDS)
        .map(|i| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let pick = (seed >> 33) as usize % vocabulary.len();
            Word {
                start: Ticks::from_seconds(i as f64 * spacing),
                end: Ticks::from_seconds(i as f64 * spacing + spacing * 0.7),
                text: vocabulary[pick].clone(),
                unsure: false,
            }
        })
        .collect();
    // Loudness of every 10 ms, as a real file has it, and some thousands of quiet stretches.
    let loudness: Vec<u8> = (0..(length.seconds() * 100.0) as usize)
        .map(|i| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) % 70) as u8 + (i % 7) as u8
        })
        .collect();
    let quiet: Vec<Span> = (0..8000)
        .map(|i| Span {
            from: Ticks::from_seconds(i as f64 * 3.8),
            to: Ticks::from_seconds(i as f64 * 3.8 + 0.4),
        })
        .collect();
    let speech = Speech {
        words,
        loudness,
        quiet,
        heard: vec![Span {
            from: Ticks::ZERO,
            to: length,
        }],
        finished: true,
    };
    std::fs::create_dir_all(folder.join("words")).map_err(cannot)?;
    let saved = Saved {
        project: &project,
        now: 0,
        kept: 0,
        line: 0,
    };
    std::fs::write(
        folder.join("project.json"),
        serde_json::to_vec(&saved).map_err(|e| refused("cannot_write", e.to_string()))?,
    )
    .map_err(cannot)?;
    std::fs::write(
        folder.join("words").join("m2.json"),
        serde_json::to_vec(&speech).map_err(|e| refused("cannot_write", e.to_string()))?,
    )
    .map_err(cannot)?;
    let _ = std::fs::remove_file(folder.join("steps.jsonl"));
    Ok(Made {
        clips: timeline.main.len(),
        items: timeline.items.len(),
        words: LIKE_WORDS,
    })
}
