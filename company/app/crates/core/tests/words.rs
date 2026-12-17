//! Finding words and the places to cut between them.

mod common;

use common::*;
use editor_core::apply::By;
use editor_core::words::*;
use editor_core::*;

fn speech() -> Speech {
    talk(&[
        (10.0, 13.0, "the alarm goes off right now."),
        (14.0, 17.0, "we are fine, we are fine."),
        (30.0, 33.0, "so the alarm goes off again."),
        (36.0, 38.0, "we are fine."),
    ])
}

#[test]
fn a_phrase_said_once_is_found_and_twice_is_refused_until_near_is_given() {
    let speech = speech();
    let found = find_near(&speech, "Right, now", None).unwrap();
    assert_eq!(found.text, "right now.");
    assert!((found.from.seconds() - 12.0).abs() < 0.1);
    let twice = find_near(&speech, "the alarm goes off", None).unwrap_err();
    assert_eq!(twice.code, "words_found_twice");
    assert!(
        twice.message.contains("0:10")
            && twice.message.contains("0:30")
            && twice.message.contains("Add near"),
        "{twice}"
    );
    let near = find_near(&speech, "the alarm goes off", Some(seconds(31.0))).unwrap();
    assert!(
        (near.from.seconds() - 30.6).abs() < 0.5,
        "{}",
        near.from.seconds()
    );
    assert_eq!(near.places, 2);
    assert_eq!(
        find_near(&speech, "never said", None).unwrap_err().code,
        "words_not_found"
    );
}

#[test]
fn a_range_runs_from_the_first_words_to_the_next_time_the_last_words_are_said() {
    let speech = speech();
    let found = find_range(&speech, "so the alarm", "we are fine", Some(seconds(30.0))).unwrap();
    assert_eq!(found.text, "so the alarm goes off again. we are fine.");
    let missing = find_range(&speech, "we are fine", "the alarm", Some(seconds(36.0))).unwrap_err();
    assert_eq!(missing.code, "words_not_found");
}

#[test]
fn a_cut_between_two_words_is_in_the_quietest_moment_of_the_pause() {
    let mut speech = speech();
    // The quietest 10 ms of the pause between "now." (ends 13.0) and "we" (14.0).
    speech.loudness[1362] = 0;
    for bin in 1300..1400 {
        if bin != 1362 {
            speech.loudness[bin] = 4;
        }
    }
    let second = speech.words.iter().position(|w| w.text == "we").unwrap();
    let at = cut_between(&speech, second);
    assert!((at.seconds() - 13.625).abs() < 0.006, "{}", at.seconds());
}

#[test]
fn a_cut_by_first_and_last_words_never_lands_inside_a_word() {
    let speech = speech();
    let first = find_near(&speech, "so the alarm", None).unwrap();
    let last = find_near(&speech, "again", None).unwrap();
    let cut = span_of_words(&speech, first.first, last.last).unwrap();
    // A little air before the first word and after the last one, and no word is touched.
    assert!(
        cut.from.seconds() < 30.0 && cut.from.seconds() > 29.0 + 0.05,
        "{}",
        cut.from.seconds()
    );
    assert!(
        cut.to.seconds() > 33.0 - 0.05 && cut.to.seconds() < 36.0,
        "{}",
        cut.to.seconds()
    );
    for w in &speech.words {
        let inside = |t: Ticks| t > cut.from && t < cut.to;
        let half = inside(w.start) != inside(w.end);
        assert!(
            !half || w.start >= cut.to || w.end <= cut.from,
            "{} is cut in half",
            w.text
        );
    }
    assert_eq!(
        span_of_words(&speech, last.last, first.first)
            .unwrap_err()
            .code,
        "words_backwards"
    );
}

#[test]
fn a_silence_hidden_inside_a_word_is_found_in_the_sound() {
    // Whisper says "now." lasts until 15.0, but the sound is quiet from 13.0 on.
    let mut speech = speech();
    let i = speech.words.iter().position(|w| w.text == "now.").unwrap();
    speech.words[i].end = seconds(15.0);
    let cut = cut_after(&speech, i);
    assert!(
        cut.seconds() < 13.5,
        "cut at {}, in the silence the sound shows, not at the word's end",
        cut.seconds()
    );
}

#[test]
fn the_outline_is_one_short_line_per_two_minutes() {
    let mut sentences: Vec<(f64, f64, String)> = Vec::new();
    for minute in 0..30 {
        let at = minute as f64 * 60.0;
        let text = if minute == 17 {
            "the frog jumped over the burning submarine".to_string()
        } else {
            "so yeah that was the thing we did".to_string()
        };
        sentences.push((at, at + 5.0, text));
    }
    let owned: Vec<(f64, f64, &str)> = sentences
        .iter()
        .map(|(a, b, t)| (*a, *b, t.as_str()))
        .collect();
    let speech = talk(&owned);
    let lines = outline(&speech, seconds(120.0));
    assert_eq!(lines.len(), 15);
    assert!(lines.iter().all(|l| l.text.len() < 120), "short lines");
    let frog = lines.iter().find(|l| l.at == seconds(960.0)).unwrap();
    assert!(
        frog.text.starts_with("16:00")
            && frog.text.contains("burning")
            && frog.text.contains("submarine"),
        "{}",
        frog.text
    );
    assert!(!lines[0].text.contains('['), "{}", lines[0].text);
}

#[test]
fn the_outline_of_a_long_stream_is_quick() {
    // About 16,000 words over 2.5 hours.
    let sentences: Vec<(f64, f64, String)> = (0..1600)
        .map(|i| {
            (
                i as f64 * 5.6,
                i as f64 * 5.6 + 4.0,
                format!("word{} and a few other words here{} ok.", i % 300, i % 97),
            )
        })
        .collect();
    let owned: Vec<(f64, f64, &str)> = sentences
        .iter()
        .map(|(a, b, t)| (*a, *b, t.as_str()))
        .collect();
    let speech = talk(&owned);
    let start = std::time::Instant::now();
    let lines = outline(&speech, seconds(120.0));
    let found = find_near(&speech, "word77 and a few", Some(seconds(3000.0)));
    println!(
        "outline of {} words in {:?}",
        speech.words.len(),
        start.elapsed()
    );
    assert_eq!(lines.len(), 75);
    assert!(found.is_ok());
    assert!(start.elapsed().as_millis() < 500);
}

#[test]
fn what_a_timeline_will_say_has_a_slash_at_every_cut() {
    let (mut project, media) = with_stream(60.0, 360);
    let library = library_with(media, speech());
    let t = TimelineId(1);
    let clip = project.timelines[0].main[0].id;
    // Keep "the alarm goes off right now." and "we are fine, we are fine.": cut everything else.
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::Cut {
            clip,
            spans: vec![span(0.0, 9.5), span(17.5, 60.0)],
            why: String::new(),
        },
    );
    let tl = project.timeline(t).unwrap();
    let said = will_say(&project, &library, tl, &lay_out(tl));
    assert_eq!(
        will_say_line(&said),
        "the alarm goes off right now. we are fine, we are fine."
    );
    // Cut the pause in the middle out: now there is a join.
    let middle = project.timelines[0]
        .main
        .iter()
        .find(|c| c.is_live() && c.start >= seconds(9.0))
        .unwrap()
        .id;
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::Cut {
            clip: middle,
            spans: vec![span(13.5, 13.8)],
            why: String::new(),
        },
    );
    let tl = project.timeline(t).unwrap();
    let said = will_say(&project, &library, tl, &lay_out(tl));
    assert_eq!(
        will_say_line(&said),
        "the alarm goes off right now. / we are fine, we are fine.",
        "every cut is marked, also one in a silence"
    );
}
