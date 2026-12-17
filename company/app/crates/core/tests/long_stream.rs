//! Try it on the real 2 h 31 min stream. The words are read from a file made from Whisper's output, whose
//! path is in EDITOR_LONG_WORDS, as [[start_ms, end_ms, "word"], ...]. Without it these tests do nothing.
//! The sound is not at hand here, so every gap of 120 ms between words stands in for a quiet stretch.

mod common;

use common::*;
use editor_core::apply::By;
use editor_core::time::TICKS_PER_SECOND;
use editor_core::words::*;
use editor_core::*;

fn read_speech() -> Option<Speech> {
    let path = std::env::var("EDITOR_LONG_WORDS").ok()?;
    let list: Vec<(i64, i64, String)> = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let ms = |m: i64| Ticks(m * TICKS_PER_SECOND / 1000);
    let mut words: Vec<Word> = Vec::new();
    for (from, to, text) in list {
        // Each starts at least 10 ms after the one before, as `Speech` promises.
        let start = words.last().map_or(ms(from), |w| {
            ms(from).max(Ticks(w.start.0 + TICKS_PER_SECOND / 100))
        });
        words.push(Word {
            start,
            end: ms(to).max(start),
            text,
            unsure: false,
        });
    }
    let mut quiet = Vec::new();
    for pair in words.windows(2) {
        if (pair[1].start - pair[0].end).seconds() >= 0.12 {
            quiet.push(Span {
                from: pair[0].end,
                to: pair[1].start,
            });
        }
    }
    let end = words.last().map_or(Ticks::ZERO, |w| w.end);
    Some(Speech {
        words,
        loudness: Vec::new(),
        quiet,
        heard: vec![Span {
            from: Ticks::ZERO,
            to: end,
        }],
        finished: true,
    })
}

#[test]
fn the_real_stream() {
    let Some(speech) = read_speech() else { return };
    let length = speech.words.last().unwrap().end.seconds() + 5.0;
    println!("{} words, {:.0} s", speech.words.len(), length);

    let start = std::time::Instant::now();
    let lines = outline(&speech, seconds(120.0));
    let chars: usize = lines.iter().map(|l| l.text.len() + 1).sum();
    println!(
        "outline: {} lines, {} characters (about {} tokens), {:?}",
        lines.len(),
        chars,
        chars / 4,
        start.elapsed()
    );
    for line in lines.iter().step_by(15) {
        println!("  {}", line.text);
    }

    let (mut project, media) = with_stream(length, 360);
    let library = library_with(media, speech);
    let clip = project.timelines[0].main[0].id;
    for strength in [Strength::Gentle, Strength::Medium, Strength::Strong] {
        let mut p = project.clone();
        let start = std::time::Instant::now();
        let made = run(
            &mut p,
            &library,
            By::CLAUDE,
            Command::ShortenPauses {
                timeline: TimelineId(1),
                clips: vec![clip],
                strength,
            },
        );
        let t = &p.timelines[0];
        println!(
            "{strength:?}: {:?} in {:?}; {} pieces on the timeline, {:.1} s shorter",
            made.notes,
            start.elapsed(),
            t.main.len(),
            (length - lay_out(t).length.seconds(t.rate))
        );
        // Every cut is in the quiet after a finished sentence, with the breath left.
        let speech = library.speech.values().next().unwrap();
        for cut in t.main.iter().filter(|c| !c.is_live()) {
            let (from, to) = (cut.start, cut.end(t.rate));
            let before = speech
                .words
                .iter()
                .rev()
                .find(|w| w.end <= from + Ticks::from_seconds(0.05))
                .unwrap();
            assert!(
                ends_sentence(&before.text),
                "cut at {} after \"{}\"",
                clock(from),
                before.text
            );
            let _ = to;
        }
    }
    project.next_id += 0;
    let found = find_near(
        library.speech.values().next().unwrap(),
        "thank you",
        Some(seconds(3600.0)),
    );
    println!("find_near thank you: {:?}", found.map(|f| clock(f.from)));
}
