//! PRODUCT_DECISIONS.md, "cuts that feel natural": pauses are shortened only between finished sentences,
//! a breath is left, and nothing is cut down to a stutter.

mod common;

use common::*;
use editor_core::apply::By;
use editor_core::change::{compare, play, reversed};
use editor_core::*;

/// Six sentences. Pauses after them: 2.0 s, 0.5 s, 3.0 s, 1.5 s (inside a sentence: a comma), 4.0 s.
fn stream_talk() -> Vec<(f64, f64, &'static str)> {
    vec![
        (1.0, 5.0, "so this is the start of the stream and hello."),
        (7.0, 11.0, "today we are going to do something dumb."),
        (11.5, 16.0, "it will take a while and it will hurt."),
        (19.0, 23.0, "there is a catch though, and it is big,"),
        (24.5, 30.0, "we have no idea what we are doing at all."),
        (34.0, 40.0, "so let us begin the dumb thing right now."),
    ]
}

#[test]
fn gentle_shortening_cuts_only_after_finished_sentences_and_leaves_a_breath() {
    let (mut project, media) = with_stream(45.0, 360);
    let library = library_with(media, talk(&stream_talk()));
    let before = project.clone();
    let before_length = length(&project);
    let made = run(
        &mut project,
        &library,
        By::CLAUDE,
        Command::ShortenPauses {
            timeline: TimelineId(1),
            clips: vec![],
            strength: Strength::Gentle,
        },
    );
    // Gentle touches pauses of 1.2 s or more after a sentence end: after "hello." (2.0), after "hurt." (3.0),
    // and after "all." (4.0). Not the 0.5 s one, and not the 1.5 s one after a comma.
    assert_eq!(made.clips.len(), 3, "{:?}", made.notes);
    let t = &project.timelines[0];
    let cuts: Vec<&Clip> = t.main.iter().filter(|c| !c.is_live()).collect();
    let rate = t.rate;
    for (cut, (pause_from, pause_to)) in cuts.iter().zip([(5.0, 7.0), (16.0, 19.0), (30.0, 34.0)]) {
        let (from, to) = (cut.start.seconds(), cut.end(rate).seconds());
        assert!(
            from >= pause_from + 0.15 && to <= pause_to - 0.15,
            "cut {from}..{to} is not inside the pause {pause_from}..{pause_to}"
        );
        let breath = (pause_to - pause_from) - (to - from);
        assert!(
            (0.4..=0.6).contains(&breath),
            "a breath of {breath} s is left"
        );
        assert_eq!(cut.cut.as_ref().map(|c| c.by), Some(Author::Claude));
    }
    assert!(
        made.notes[0].contains("Shortened 3 pauses"),
        "{:?}",
        made.notes
    );
    let gone = before_length.0 - length(&project).0;
    assert!(
        (gone as f64 / 30.0 - 7.5).abs() < 0.3,
        "about 1.5 + 2.5 + 3.5 s should be gone, got {} s",
        gone as f64 / 30.0
    );

    // One step that undoes and redoes exactly.
    let changes = compare(&before, &project);
    let mut again = before.clone();
    play(&mut again, &changes);
    again.next_id = project.next_id;
    assert_eq!(again, project);
    play(&mut again, &reversed(&changes));
    again.next_id = before.next_id;
    assert_eq!(again, before);

    // And bringing it all back leaves one clip with no seam.
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::BringBack { clips: made.clips },
    );
    assert_eq!(project.timelines[0].main.len(), 1);
    assert_eq!(length(&project), before_length);
}

#[test]
fn stronger_settings_take_more_but_never_the_whole_pause() {
    let (project, media) = with_stream(45.0, 360);
    let library = library_with(media, talk(&stream_talk()));
    let mut taken = Vec::new();
    for strength in [Strength::Gentle, Strength::Medium, Strength::Strong] {
        let mut p = project.clone();
        run(
            &mut p,
            &library,
            By::CLAUDE,
            Command::ShortenPauses {
                timeline: TimelineId(1),
                clips: vec![],
                strength,
            },
        );
        taken.push(length(&project).0 - length(&p).0);
        // Wherever a pause was shortened, at least 0.3 s of it is still there.
        let t = &p.timelines[0];
        for cut in t.main.iter().filter(|c| !c.is_live()) {
            let (from, to) = (cut.start.seconds(), cut.end(t.rate).seconds());
            let pause = stream_talk()
                .windows(2)
                .find(|w| w[0].1 <= from && w[1].0 >= to)
                .map(|w| w[1].0 - w[0].1)
                .unwrap();
            assert!(
                pause - (to - from) >= 0.29,
                "{strength:?} left only {} s",
                pause - (to - from)
            );
        }
    }
    assert!(taken[0] < taken[1] && taken[1] <= taken[2], "{taken:?}");
}

#[test]
fn a_short_piece_is_never_made_so_the_pause_stays() {
    // Three one-second sentences with long pauses between: cutting would make a stutter of short pieces.
    let talk = talk(&[(0.0, 1.0, "yes."), (3.0, 4.0, "no."), (6.0, 7.0, "maybe.")]);
    let (mut project, media) = with_stream(7.5, 360);
    let library = library_with(media, talk);
    let made = run(
        &mut project,
        &library,
        By::CLAUDE,
        Command::ShortenPauses {
            timeline: TimelineId(1),
            clips: vec![],
            strength: Strength::Strong,
        },
    );
    assert!(made.clips.is_empty(), "{:?}", made.notes);
    assert!(made.notes[0].contains("Kept"), "{:?}", made.notes);
    assert_eq!(project.timelines[0].main.len(), 1);
}

#[test]
fn it_says_so_when_the_words_are_not_there_yet() {
    let (mut project, _) = with_stream(30.0, 360);
    let refused = apply(
        &mut project,
        &Library::default(),
        By::CLAUDE,
        &Command::ShortenPauses {
            timeline: TimelineId(1),
            clips: vec![],
            strength: Strength::Gentle,
        },
    )
    .unwrap_err();
    assert_eq!(refused.code, "no_words");
}

#[test]
fn footage_the_person_brought_back_is_not_cut_again() {
    let (mut project, media) = with_stream(45.0, 360);
    let library = library_with(media, talk(&stream_talk()));
    let first = run(
        &mut project,
        &library,
        By::CLAUDE,
        Command::ShortenPauses {
            timeline: TimelineId(1),
            clips: vec![],
            strength: Strength::Gentle,
        },
    );
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::BringBack {
            clips: vec![first.clips[0]],
        },
    );
    let again = run(
        &mut project,
        &library,
        By::CLAUDE,
        Command::ShortenPauses {
            timeline: TimelineId(1),
            clips: vec![],
            strength: Strength::Gentle,
        },
    );
    // The first pause came back by hand, so only the other two are shortened.
    assert_eq!(
        project.timelines[0]
            .main
            .iter()
            .filter(|c| !c.is_live())
            .count(),
        2,
        "{:?}",
        again.notes
    );
    assert!(!again.left_alone.is_empty());
}
