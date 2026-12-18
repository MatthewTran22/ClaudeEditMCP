//! Slice K0b: whole-sentence moments (T1), the story outline (T12), words printed on the picture (T9) and
//! grouped warnings (T11).

mod common;

use common::*;
use editor_core::apply::By;
use editor_core::check::{WarningKind, check, grouped};
use editor_core::words::{snap_to_sentences, story_outline};
use editor_core::*;

fn speech() -> Speech {
    // Two sentences, a pause, a third. 0-3 s: "so the plan is to build a game."; 4-6: "it doesn't work!"
    talk(&[
        (0.0, 3.0, "so the plan is to build a game."),
        (4.0, 6.0, "it doesn't work!"),
        (8.0, 10.0, "okay let's try again."),
    ])
}

#[test]
fn a_moment_starts_where_its_sentence_starts_and_ends_where_it_ends() {
    let s = speech();
    // From the middle of the first sentence to the middle of the second.
    let snapped = snap_to_sentences(&s, seconds(1.5), seconds(5.0));
    assert!(
        snapped.span.from <= seconds(0.0) + Ticks::from_seconds(0.2),
        "{:?}",
        snapped.span
    );
    assert!(
        snapped.span.to >= seconds(6.0) && snapped.span.to <= seconds(8.0),
        "{:?}",
        snapped.span
    );
    assert!(snapped.from_moved > Ticks::ZERO && snapped.to_moved > Ticks::ZERO);
    // Already whole sentences: only the air moves, and nothing is moved in.
    let whole = snap_to_sentences(&s, seconds(4.0), seconds(6.0));
    assert!(whole.span.from <= seconds(4.0) && whole.span.to >= seconds(6.0));
    assert!(
        whole.span.from >= seconds(3.0) && whole.span.to <= seconds(8.0),
        "{:?}",
        whole.span
    );
    // Never moves inwards.
    for (a, b) in [(0.5, 2.5), (4.5, 5.5), (8.5, 9.5)] {
        let n = snap_to_sentences(&s, seconds(a), seconds(b));
        assert!(n.span.from <= seconds(a) && n.span.to >= seconds(b));
    }
    // No words there: it stays.
    let none = snap_to_sentences(&Speech::default(), seconds(1.0), seconds(2.0));
    assert_eq!(
        none.span,
        Span {
            from: seconds(1.0),
            to: seconds(2.0)
        }
    );
    assert_eq!((none.from_moved, none.to_moved), (Ticks::ZERO, Ticks::ZERO));
}

#[test]
fn the_story_outline_says_what_they_plan_how_it_went_laughs_and_long_quiet() {
    let mut s = talk(&[
        (0.0, 3.0, "so the plan is to build a game."),
        (4.0, 6.0, "it doesn't work!"),
        (6.5, 7.5, "lol haha."),
        (8.0, 10.0, "we did it finally."),
        (700.0, 702.0, "back again."),
    ]);
    s.quiet.push(span(10.5, 400.0));
    let lines = story_outline(&s, seconds(600.0));
    assert_eq!(lines.len(), 2);
    let first = &lines[0];
    assert_eq!(first.at, Ticks::ZERO);
    assert!(first.plans[0].contains("the plan is to build a game"));
    assert!(first.results.iter().any(|r| r.contains("it doesn't work")));
    assert!(first.results.iter().any(|r| r.contains("we did it")));
    assert_eq!(first.laughs, 2);
    assert_eq!(first.away, Some(seconds(690.0)));
    assert!(
        first.text.contains("plan:")
            && first.text.contains("went:")
            && first.text.contains("laughs 2")
            && first.text.contains("away 11:30"),
        "{}",
        first.text
    );
    assert!(!first.text.contains("fun"), "a fact, not a ranking");
    assert!(lines[1].plans.is_empty() && lines[1].laughs == 0 && lines[1].away.is_none());
}

fn with_band() -> (Project, Library) {
    let (mut project, media) = with_stream(60.0, 1080);
    let mut library = Library::default();
    library.facts.insert(
        media,
        Facts {
            words_on_picture: Some(true),
            words_band: Some((0.80, 0.95)),
            face_box: None,
        },
    );
    let clip = project.timelines[0].main[0].id;
    let add = |project: &mut Project, y: f32| {
        let item = Item {
            id: ItemId(0),
            lane: LaneKind::Text,
            row: 0,
            start: Anchor::Moment {
                clip,
                at: seconds(1.0),
            },
            end: End::After(Frames(90)),
            what: What::Text {
                text: "label".into(),
                look: TextLook::default(),
                place: Place {
                    y,
                    ..Place::default()
                },
                enter: Motion::default(),
                leave: Motion::default(),
            },
            by_hand: vec![],
            inside: None,
        };
        apply(
            project,
            &Library::default(),
            By::PERSON,
            &Command::AddItem {
                timeline: TimelineId(1),
                item,
            },
        )
        .unwrap();
    };
    add(&mut project, 0.75);
    add(&mut project, 0.2);
    (project, library)
}

#[test]
fn a_label_on_the_words_the_stream_printed_is_warned_about_and_one_above_it_is_not() {
    let (project, library) = with_band();
    let t = &project.timelines[0];
    let said: Vec<_> = check(&project, &library, t, &lay_out(t))
        .into_iter()
        .filter(|w| w.message.contains("covers the words printed"))
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].kind, WarningKind::Creative);
    // Without the fact nothing is said.
    let none = check(&project, &Library::default(), t, &lay_out(t));
    assert!(
        !none
            .iter()
            .any(|w| w.message.contains("covers the words printed"))
    );
}

#[test]
fn warnings_of_one_kind_are_one_entry_with_a_count_and_what_they_point_at() {
    let (project, library) = with_band();
    let t = &project.timelines[0];
    let warnings = check(&project, &library, t, &lay_out(t));
    let one_kind = |k| warnings.iter().filter(|w| w.kind == k).count();
    let groups = grouped(&warnings);
    for g in &groups {
        assert_eq!(g.count, one_kind(g.kind));
        assert_eq!(
            groups.iter().filter(|o| o.kind == g.kind).count(),
            1,
            "one entry a kind"
        );
        assert!(g.at <= g.to);
    }
    let by = |kind| groups.iter().find(|g| g.kind == kind);
    assert_eq!(
        by(WarningKind::Creative).map(|g| g.count),
        Some(one_kind(WarningKind::Creative))
    );
    assert!(grouped(&[]).is_empty());
}
