//! The warnings of `check`: each one is shown a case that must warn and a case that must not.

mod common;

use common::*;
use editor_core::apply::By;
use editor_core::check::{Warning, WarningKind, check};
use editor_core::*;

fn sentences() -> Vec<(f64, f64, &'static str)> {
    vec![
        (10.0, 14.0, "the alarm goes off right now."),
        (16.0, 20.0, "we are fine, we are fine."),
        (30.0, 34.0, "so the alarm goes off again."),
        (40.0, 44.0, "and that was the end of it."),
    ]
}

fn setup(height: u32) -> (Project, Library, MediaId) {
    let (mut project, media) = with_stream(60.0, height);
    let library = library_with(media, talk(&sentences()));
    // Start from an empty edit: tests put in the pieces they want.
    let clip = project.timelines[0].main[0].id;
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::Delete {
            clips: vec![clip],
            leave_gap: false,
            why: String::new(),
        },
    );
    (project, library, media)
}

fn put(
    project: &mut Project,
    library: &Library,
    media: MediaId,
    pieces: &[(f64, f64)],
) -> Vec<ClipId> {
    let pieces = pieces
        .iter()
        .map(|(a, b)| NewPiece {
            source: Source::Media(media),
            span: span(*a, *b),
        })
        .collect();
    run(
        project,
        library,
        By::PERSON,
        Command::Insert {
            timeline: TimelineId(1),
            pieces,
            at: InsertAt::End,
            slice: None,
        },
    )
    .clips
}

fn warnings(project: &Project, library: &Library) -> Vec<Warning> {
    let t = &project.timelines[0];
    check(project, library, t, &lay_out(t))
}

fn kinds(found: &[Warning]) -> Vec<WarningKind> {
    found.iter().map(|w| w.kind).collect()
}

fn effect(what: What, clip: ClipId, at: f64, frames: i64) -> Command {
    let item = Item {
        id: ItemId(0),
        lane: LaneKind::Effects,
        row: 0,
        start: Anchor::Moment {
            clip,
            at: seconds(at),
        },
        end: End::After(Frames(frames)),
        what,
        by_hand: vec![],
        inside: None,
    };
    Command::AddItem {
        timeline: TimelineId(1),
        item,
    }
}

#[test]
fn a_cut_inside_a_sentence_warns_and_one_between_sentences_does_not() {
    let (mut project, library, media) = setup(360);
    // Whole sentences, with air around them: no warning.
    put(&mut project, &library, media, &[(9.8, 14.2), (29.8, 34.2)]);
    assert!(
        !kinds(&warnings(&project, &library)).contains(&WarningKind::MidSentence),
        "{:?}",
        warnings(&project, &library)
    );
    // The second piece starts at "goes off again", in the middle of its sentence.
    let (mut project, library, media) = setup(360);
    put(&mut project, &library, media, &[(9.8, 14.2), (31.5, 34.2)]);
    let found = warnings(&project, &library);
    assert!(
        kinds(&found).contains(&WarningKind::MidSentence),
        "{found:?}"
    );
    // The first piece ends after "off", before "right now.".
    let (mut project, library, media) = setup(360);
    put(&mut project, &library, media, &[(9.8, 12.0), (29.8, 34.2)]);
    assert!(kinds(&warnings(&project, &library)).contains(&WarningKind::MidSentence));
}

#[test]
fn two_pieces_of_one_shot_with_the_same_framing_are_a_jump_cut() {
    let (mut project, library, media) = setup(360);
    let ids = put(&mut project, &library, media, &[(9.8, 14.2), (29.8, 34.2)]);
    assert!(kinds(&warnings(&project, &library)).contains(&WarningKind::JumpCut));
    // A change of framing hides it.
    let mut closer = project.clone();
    let to = ClipChange {
        framing: Some(Framing {
            scale: 1.3,
            x: 0.5,
            y: 0.4,
        }),
        ..Default::default()
    };
    run(
        &mut closer,
        &library,
        By::PERSON,
        Command::ChangeClips {
            clips: vec![ids[1]],
            to,
        },
    );
    assert!(!kinds(&warnings(&closer, &library)).contains(&WarningKind::JumpCut));
    // A zoom that begins at the join does too.
    let mut zoomed = project.clone();
    run(
        &mut zoomed,
        &library,
        By::PERSON,
        effect(
            What::Zoom {
                amount: 1.2,
                x: 0.5,
                y: 0.5,
                arrive: Frames(0),
                leave: Frames(0),
                ease: Ease::Soft,
            },
            ids[1],
            29.8,
            60,
        ),
    );
    assert!(!kinds(&warnings(&zoomed, &library)).contains(&WarningKind::JumpCut));
    // Footage that carries on without a cut is not a jump.
    let (mut project, library, media) = setup(360);
    put(&mut project, &library, media, &[(9.8, 14.2)]);
    put(&mut project, &library, media, &[(14.2, 20.2)]);
    assert!(!kinds(&warnings(&project, &library)).contains(&WarningKind::JumpCut));
}

#[test]
fn zooming_past_what_small_footage_can_bear_warns() {
    let (mut project, library, media) = setup(360);
    let ids = put(&mut project, &library, media, &[(9.8, 14.2)]);
    run(
        &mut project,
        &library,
        By::PERSON,
        effect(
            What::Zoom {
                amount: 1.5,
                x: 0.5,
                y: 0.5,
                arrive: Frames(10),
                leave: Frames(10),
                ease: Ease::Soft,
            },
            ids[0],
            10.0,
            60,
        ),
    );
    assert!(
        !kinds(&warnings(&project, &library)).contains(&WarningKind::Soft),
        "1.5x of 360p is fine"
    );
    let to = ClipChange {
        framing: Some(Framing {
            scale: 1.3,
            x: 0.5,
            y: 0.5,
        }),
        ..Default::default()
    };
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::ChangeClips {
            clips: vec![ids[0]],
            to,
        },
    );
    let found = warnings(&project, &library);
    let soft: Vec<&Warning> = found
        .iter()
        .filter(|w| w.kind == WarningKind::Soft)
        .collect();
    assert_eq!(soft.len(), 1, "1.3 x 1.5 is 1.95x: {found:?}");
    assert!(soft[0].item.is_some());
    // The same zoom on a 1080p video is sharp.
    let (mut hd, library, media) = setup(1080);
    let ids = put(&mut hd, &library, media, &[(9.8, 14.2)]);
    run(
        &mut hd,
        &library,
        By::PERSON,
        effect(
            What::Zoom {
                amount: 2.0,
                x: 0.5,
                y: 0.5,
                arrive: Frames(10),
                leave: Frames(10),
                ease: Ease::Soft,
            },
            ids[0],
            10.0,
            60,
        ),
    );
    assert!(!kinds(&warnings(&hd, &library)).contains(&WarningKind::Soft));
}

fn sound_at(
    project: &mut Project,
    library: &Library,
    clip: ClipId,
    at: f64,
    volume: u16,
    talk: u16,
    lane: LaneKind,
) {
    let kind = MediaKind::Sound {
        length: seconds(3.0),
    };
    let media = Media {
        id: MediaId(0),
        name: "boom.wav".into(),
        path: "boom.wav".into(),
        fingerprint: format!("boom{volume}{talk}"),
        kind,
        word_fixes: vec![],
    };
    let id = run(project, library, By::PERSON, Command::AddMedia { media }).media[0];
    let what = What::Sound {
        media: id,
        from: Ticks::ZERO,
        volume,
        fade_in: Frames(0),
        fade_out: Frames(0),
        talk_percent: talk,
        under_talk_percent: 100,
    };
    let item = Item {
        id: ItemId(0),
        lane,
        row: 0,
        start: Anchor::Moment {
            clip,
            at: seconds(at),
        },
        end: End::After(Frames(60)),
        what,
        by_hand: vec![],
        inside: None,
    };
    run(
        project,
        library,
        By::PERSON,
        Command::AddItem {
            timeline: TimelineId(1),
            item,
        },
    );
}

#[test]
fn a_sound_that_buries_the_words_or_cannot_be_heard_warns() {
    let (mut project, library, media) = setup(360);
    let ids = put(&mut project, &library, media, &[(9.8, 20.2)]);
    // Over "goes off right" at full volume, with the talking turned down to 30%.
    sound_at(
        &mut project,
        &library,
        ids[0],
        11.0,
        100,
        30,
        LaneKind::SoundEffects,
    );
    let found = warnings(&project, &library);
    let overlaps: Vec<&Warning> = found
        .iter()
        .filter(|w| w.kind == WarningKind::Overlap)
        .collect();
    assert_eq!(overlaps.len(), 1, "{found:?}");
    assert!(overlaps[0].message.contains("louder"));
    // A sound that is quiet next to full talking is not heard.
    sound_at(
        &mut project,
        &library,
        ids[0],
        17.0,
        15,
        100,
        LaneKind::SoundEffects,
    );
    let found = warnings(&project, &library);
    assert!(
        found.iter().any(|w| w.message.contains("hardly be heard")),
        "{found:?}"
    );
    // Music at a low level under the talking is what music is for.
    let (mut project, library, media) = setup(360);
    let ids = put(&mut project, &library, media, &[(9.8, 20.2)]);
    sound_at(
        &mut project,
        &library,
        ids[0],
        11.0,
        40,
        100,
        LaneKind::Music,
    );
    assert!(!kinds(&warnings(&project, &library)).contains(&WarningKind::Overlap));
    // The same loud effect where nobody talks is fine.
    let (mut project, library, media) = setup(360);
    let ids = put(&mut project, &library, media, &[(0.0, 9.5)]);
    sound_at(
        &mut project,
        &library,
        ids[0],
        2.0,
        100,
        30,
        LaneKind::SoundEffects,
    );
    assert!(!kinds(&warnings(&project, &library)).contains(&WarningKind::Overlap));
}

#[test]
fn two_texts_on_top_of_each_other_warn() {
    let (mut project, library, media) = setup(360);
    let ids = put(&mut project, &library, media, &[(9.8, 20.2)]);
    let text = |at: f64, y: f32| {
        let what = What::Text {
            text: "Wait".into(),
            look: TextLook::default(),
            place: Place {
                y,
                ..Place::default()
            },
            enter: Motion::default(),
            leave: Motion::default(),
        };
        Command::AddItem {
            timeline: TimelineId(1),
            item: Item {
                id: ItemId(0),
                lane: LaneKind::Text,
                row: 0,
                start: Anchor::Moment {
                    clip: ids[0],
                    at: seconds(at),
                },
                end: End::After(Frames(90)),
                what,
                by_hand: vec![],
                inside: None,
            },
        }
    };
    run(&mut project, &library, By::PERSON, text(10.0, 0.2));
    run(&mut project, &library, By::PERSON, text(11.0, 0.8));
    assert!(
        !kinds(&warnings(&project, &library)).contains(&WarningKind::Overlap),
        "different places"
    );
    run(&mut project, &library, By::PERSON, text(11.5, 0.2));
    assert!(kinds(&warnings(&project, &library)).contains(&WarningKind::Overlap));
}

#[test]
fn it_is_quick_with_a_thousand_clips() {
    let (mut project, library, media) = setup(360);
    let pieces: Vec<(f64, f64)> = (0..1000)
        .map(|i| (i as f64 * 0.05, i as f64 * 0.05 + 0.04))
        .collect();
    put(&mut project, &library, media, &pieces);
    let start = std::time::Instant::now();
    let found = warnings(&project, &library);
    println!(
        "check of 1,000 clips: {:?}, {} warnings",
        start.elapsed(),
        found.len()
    );
    assert!(start.elapsed().as_millis() < 500);
}

#[test]
fn footage_whose_words_were_never_made_warns_and_made_words_do_not() {
    // Words made for the first 30 seconds only: a piece from 40 to 44 has none.
    let (mut project, _, media) = setup(360);
    let mut speech = talk(&sentences());
    speech.finished = false;
    speech.heard = vec![span(0.0, 30.0)];
    let library = library_with(media, speech);
    put(&mut project, &library, media, &[(9.8, 14.2), (39.8, 44.2)]);
    let found = warnings(&project, &library);
    let no_words: Vec<&Warning> = found
        .iter()
        .filter(|w| w.kind == WarningKind::NoWords)
        .collect();
    assert_eq!(no_words.len(), 1, "{found:?}");
    assert!(no_words[0].message.contains("not made"), "{no_words:?}");
    // Nothing was heard at all: also a warning, and the captions are named when they are on.
    let (mut project, _, media) = setup(360);
    let library = Library::default();
    put(&mut project, &library, media, &[(9.8, 14.2)]);
    assert!(kinds(&warnings(&project, &library)).contains(&WarningKind::NoWords));
    // The words are there (a project from before words were made on request): no warning.
    let (mut project, library, media) = setup(360);
    put(&mut project, &library, media, &[(9.8, 14.2), (39.8, 44.2)]);
    assert!(!kinds(&warnings(&project, &library)).contains(&WarningKind::NoWords));
}

#[test]
fn speech_knows_which_stretches_were_heard() {
    let mut speech = talk(&sentences());
    speech.finished = false;
    speech.heard = vec![span(0.0, 30.0), span(30.0, 60.0), span(100.0, 130.0)];
    assert!(speech.covers(seconds(5.0), seconds(55.0)), "parts that meet join");
    assert!(!speech.covers(seconds(55.0), seconds(105.0)));
    assert!(speech.covers(seconds(100.0), seconds(130.0)));
    assert_eq!(speech.heard_within(seconds(0.0), seconds(200.0)), seconds(90.0));
    assert_eq!(speech.heard_within(seconds(50.0), seconds(110.0)), seconds(20.0));
    assert_eq!(
        speech.heard_stretches(),
        vec![span(0.0, 60.0), span(100.0, 130.0)]
    );
    // A file that is finished is covered everywhere, whatever its list of parts says (older projects).
    speech.finished = true;
    speech.heard.clear();
    assert!(speech.covers(seconds(0.0), seconds(9000.0)));
}
