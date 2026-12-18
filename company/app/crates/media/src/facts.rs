//! Does the picture already have captions burnt into it? If so, ours start switched off, and Claude
//! is told, because two sets of words on top of each other cannot be read.
//!
//! There is no text reader in this app (a model would have to be downloaded), so this looks for what
//! captions look like: a thin band near the bottom of the frame, full of small sharp edges, that is
//! in the same place in most of the pictures we look at.

use editor_core::{Facts, Media, MediaKind, Refused};

use crate::work::Shared;

const WIDTH: usize = 320;
const HEIGHT: usize = 180;
const LOOKS: usize = 12;

pub fn look(shared: &Shared, media: &Media) -> Result<(), Refused> {
    let MediaKind::Video { length, .. } = media.kind else {
        return Ok(());
    };
    let mut bands = Vec::new();
    let mut seen = 0;
    for i in 0..LOOKS {
        if shared.stopping() {
            return Ok(());
        }
        let at = length.seconds() * (i as f64 + 0.5) / LOOKS as f64;
        let mut command = shared.tools.ffmpeg();
        command
            .args(["-ss", &format!("{at:.2}"), "-i"])
            .arg(&media.path);
        command.args([
            "-frames:v",
            "1",
            "-vf",
            &format!("scale={WIDTH}:{HEIGHT},format=gray"),
            "-f",
            "rawvideo",
            "-",
        ]);
        let Ok(frame) = shared.procs.run_ok(command) else {
            continue;
        };
        if frame.len() == WIDTH * HEIGHT {
            seen += 1;
            bands.push(caption_band(&frame, WIDTH, HEIGHT));
        }
    }
    let answer = decide(&bands, seen);
    shared.desk.learn(
        media.id,
        Facts {
            words_on_picture: Some(answer),
            ..Default::default()
        },
    );
    shared.lock().facts_known.insert(media.id);
    Ok(())
}

/// Captions if most pictures have a band in about the same row.
pub fn decide(bands: &[Option<usize>], seen: usize) -> bool {
    if seen < 4 {
        return false;
    }
    let rows: Vec<usize> = bands.iter().flatten().copied().collect();
    let best = rows
        .iter()
        .map(|r| rows.iter().filter(|o| o.abs_diff(*r) <= 6).count())
        .max()
        .unwrap_or(0);
    best * 10 >= seen * 6
}

/// The row of the strongest band of small sharp edges in the lower part of the frame, if any.
pub fn caption_band(gray: &[u8], width: usize, height: usize) -> Option<usize> {
    // Per row: how many of the pixels have a hard edge beside them.
    let edges: Vec<usize> = (0..height)
        .map(|y| {
            let row = &gray[y * width..(y + 1) * width];
            row.windows(2).filter(|p| p[0].abs_diff(p[1]) > 70).count()
        })
        .collect();
    let band = 10;
    let (mut best, mut best_row) = (0, None);
    for y in height * 55 / 100..height - band {
        let rows = &edges[y..y + band];
        // Text has edges in nearly every row of its band, and bands of it are narrow: the rows
        // above and below are much calmer.
        let calm = (edges[y.saturating_sub(4)..y].iter().sum::<usize>()
            + edges[y + band..(y + band + 4).min(height)]
                .iter()
                .sum::<usize>())
            / 8;
        let inside = rows.iter().sum::<usize>() / band;
        let every_row = rows.iter().filter(|&&e| e >= width / 25).count() >= band * 7 / 10;
        if every_row && inside > calm * 2 && inside > best {
            (best, best_row) = (inside, Some(y + band / 2));
        }
    }
    best_row
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain() -> Vec<u8> {
        (0..WIDTH * HEIGHT)
            .map(|i| (60 + (i / WIDTH) / 4) as u8)
            .collect()
    }

    fn with_text(row: usize) -> Vec<u8> {
        let mut frame = plain();
        // Letters: white strokes 2 px wide, spaced out, filling a band of 10 rows.
        for y in row..row + 10 {
            for x in (30..290).filter(|x| x % 6 < 2) {
                frame[y * WIDTH + x] = 245;
            }
        }
        frame
    }

    #[test]
    fn finds_a_band_of_text_and_not_a_plain_picture() {
        assert_eq!(caption_band(&plain(), WIDTH, HEIGHT), None);
        let found = caption_band(&with_text(140), WIDTH, HEIGHT).unwrap_or(0);
        assert!((140..150).contains(&found), "{found}");
    }

    #[test]
    fn needs_most_pictures_to_agree() {
        assert!(decide(
            &[
                Some(145),
                Some(147),
                Some(143),
                Some(146),
                None,
                Some(144),
                None,
                Some(145)
            ],
            8
        ));
        assert!(!decide(
            &[Some(100), None, None, Some(150), None, None, None, None],
            8
        ));
        assert!(!decide(&[Some(145)], 1));
    }
}
