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
