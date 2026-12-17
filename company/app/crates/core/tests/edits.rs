//! The promises the rest of the app builds on. The core engineer adds to these.

use editor_core::apply::{By, copy};
use editor_core::change::{compare, play, reversed};
use editor_core::*;

/// One ten minute video on one timeline, as a single clip.
fn stream() -> (Project, Library) {
    let mut project = Project::new("test");
    let kind = MediaKind::Video { length: seconds(600.0), rate: Rate::THIRTY, width: 640, height: 360, has_sound: true };
    let media = Media { id: MediaId(0), name: "stream.mp4".into(), path: "stream.mp4".into(), fingerprint: String::new(), kind, word_fixes: vec![] };
    let library = Library::default();
    let id = apply(&mut project, &library, By::PERSON, &Command::AddMedia { media }).unwrap().media[0];
    let pieces = vec![NewPiece { source: Source::Media(id), span: Span { from: Ticks::ZERO, to: seconds(600.0) } }];
    let insert = Command::Insert { timeline: TimelineId(1), pieces, at: InsertAt::End };
    apply(&mut project, &library, By::PERSON, &insert).unwrap();
    (project, library)
}

fn seconds(s: f64) -> Ticks {
    Ticks::from_seconds(s)
}

fn span(from: f64, to: f64) -> Span {
    Span { from: seconds(from), to: seconds(to) }
}

fn do_it(project: &mut Project, command: Command) -> Made {
    apply(project, &Library::default(), By::PERSON, &command).unwrap()
}

fn first_clip(project: &Project) -> ClipId {
    project.timelines[0].main.iter().find(|c| c.is_live()).unwrap().id
}

fn title_at(clip: ClipId, at: f64, length: i64) -> Item {
    let what = What::Text { text: "Wait".into(), look: TextLook::default(), place: Place::default(), enter: Motion::default(), leave: Motion::default() };
    let start = Anchor::Moment { clip, at: seconds(at) };
    Item { id: ItemId(0), lane: LaneKind::Text, row: 0, start, end: End::After(Frames(length)), what, by_hand: vec![] }
}

#[test]
fn a_thousand_cuts_come_back_without_a_seam() {
    let (mut project, _) = stream();
    let original = project.clone();
    let clip = first_clip(&project);
    let spans = (0..1000).map(|i| span(i as f64 * 0.6, i as f64 * 0.6 + 0.2)).collect();
    let cut = do_it(&mut project, Command::Cut { clip, spans, why: "test".into() });
    assert_eq!(cut.clips.len(), 1000);
    assert_eq!(lay_out(&project.timelines[0]).length, Frames(18000 - 6000));
    do_it(&mut project, Command::BringBack { clips: cut.clips });
    assert_eq!(project.timelines[0].main.len(), 1);
    assert_eq!(project.timelines[0].main[0].length, original.timelines[0].main[0].length);
}

#[test]
fn cutting_a_line_takes_its_title_along_and_brings_it_back() {
    let (mut project, _) = stream();
    let clip = first_clip(&project);
    do_it(&mut project, Command::AddItem { timeline: TimelineId(1), item: title_at(clip, 10.5, 30) });
    do_it(&mut project, Command::AddItem { timeline: TimelineId(1), item: title_at(clip, 11.5, 60) });
    let cut = do_it(&mut project, Command::Cut { clip, spans: vec![span(10.0, 12.0)], why: String::new() });
    let layout = lay_out(&project.timelines[0]);
    // The first lay wholly in the cut. The second reached 1.5 s past it, and now starts at the join.
    assert_eq!(layout.items.len(), 1);
    assert_eq!((layout.items[0].from, layout.items[0].to), (Frames(300), Frames(345)));
    do_it(&mut project, Command::BringBack { clips: cut.clips });
    assert_eq!(lay_out(&project.timelines[0]).items.len(), 2);
}

#[test]
fn the_same_footage_can_be_used_three_times() {
    let (mut project, _) = stream();
    let media = project.media[0].id;
    let piece = NewPiece { source: Source::Media(media), span: span(5.0, 8.0) };
    let made = do_it(&mut project, Command::Insert { timeline: TimelineId(1), pieces: vec![piece.clone(), piece.clone(), piece], at: InsertAt::End });
    do_it(&mut project, Command::Cut { clip: made.clips[1], spans: vec![span(6.0, 7.0)], why: String::new() });
    let t = &project.timelines[0];
    assert_eq!(t.clip(made.clips[0]).unwrap().length, Frames(90));
    assert_eq!(t.clip(made.clips[2]).unwrap().length, Frames(90));
    assert_eq!(lay_out(t).length, Frames(18000 + 90 + 60 + 90));
}

#[test]
fn trimming_in_and_out_again_changes_nothing() {
    for edge in [Edge::Start, Edge::End] {
        let (mut project, _) = stream();
        let clip = first_clip(&project);
        do_it(&mut project, Command::AddItem { timeline: TimelineId(1), item: title_at(clip, 3.0, 30) });
        let before = project.timelines[0].clone();
        let (inward, outward) = if edge == Edge::Start { (4.0, 0.0) } else { (2.0, 600.0) };
        do_it(&mut project, Command::Trim { clip, edge, to: seconds(inward) });
        assert_eq!(lay_out(&project.timelines[0]).items.len(), 0, "the title was trimmed away");
        assert_eq!(project.timelines[0].main.len(), 2, "the trimmed footage is kept, switched off");
        do_it(&mut project, Command::Trim { clip, edge, to: seconds(outward) });
        assert_eq!(project.timelines[0].items, before.items);
        assert_eq!(project.timelines[0].main.len(), 1);
        assert_eq!(project.timelines[0].main[0].length, before.main[0].length);
    }
}

#[test]
fn claude_leaves_alone_what_the_person_set() {
    let (mut project, library) = stream();
    let clip = first_clip(&project);
    let cut = do_it(&mut project, Command::Cut { clip, spans: vec![span(10.0, 12.0)], why: String::new() });
    do_it(&mut project, Command::BringBack { clips: cut.clips });
    do_it(&mut project, Command::ChangeClips { clips: vec![clip], to: ClipChange { volume: Some(50), ..Default::default() } });
    let spans = vec![span(11.0, 13.0), span(20.0, 21.0)];
    let made = apply(&mut project, &library, By::CLAUDE, &Command::Cut { clip, spans, why: String::new() }).unwrap();
    assert_eq!((made.clips.len(), made.left_alone.len()), (1, 1));
    let louder = Command::ChangeClips { clips: vec![clip], to: ClipChange { volume: Some(150), ..Default::default() } };
    apply(&mut project, &library, By::CLAUDE, &louder).unwrap();
    assert_eq!(project.timelines[0].clip(clip).unwrap().volume, 50);
    apply(&mut project, &library, By { person_asked: true, ..By::CLAUDE }, &louder).unwrap();
    assert_eq!(project.timelines[0].clip(clip).unwrap().volume, 150);
}

#[test]
fn claude_can_delete_nothing_for_good() {
    let (mut project, library) = stream();
    apply(&mut project, &library, By::CLAUDE, &Command::DeleteTimeline { timeline: TimelineId(1) }).unwrap();
    assert_eq!(project.bin.len(), 1);
    for command in [Command::EmptyBin, Command::RemoveMedia { media: project.media[0].id, with_clips: true }] {
        assert!(apply(&mut project, &library, By::CLAUDE, &command).is_err_and(|e| e.code == "person_only"));
    }
    do_it(&mut project, Command::RestoreTimeline { timeline: TimelineId(1) });
    assert_eq!(project.timeline(TimelineId(1)).unwrap().main.len(), 1);
}

/// A small random number, the same on every run.
fn dice(seed: &mut u64, sides: usize) -> usize {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*seed >> 33) as usize % sides.max(1)
}

fn random_command(project: &Project, seed: &mut u64) -> Command {
    let t = &project.timelines[dice(seed, project.timelines.len())];
    let timeline = t.id;
    if t.main.is_empty() || dice(seed, 12) == 0 {
        let from = dice(seed, 500) as f64;
        let pieces = vec![NewPiece { source: Source::Media(project.media[0].id), span: span(from, from + 20.0) }];
        return Command::Insert { timeline, pieces, at: InsertAt::Frame(Frames(dice(seed, 9000) as i64)) };
    }
    let clip = &t.main[dice(seed, t.main.len())];
    let inside = |seed: &mut u64| clip.footage_at(Frames(dice(seed, clip.length.0 as usize) as i64), t.rate);
    let id = clip.id;
    match dice(seed, 14) {
        0 => Command::Split { clip: id, at: inside(seed) },
        1 | 2 => Command::Cut { clip: id, spans: vec![Span { from: inside(seed), to: inside(seed) }], why: "dice".into() },
        3 => Command::Delete { clips: vec![id], leave_gap: dice(seed, 2) == 0, why: String::new() },
        4 | 5 => Command::BringBack { clips: vec![id] },
        6 => Command::Trim { clip: id, edge: Edge::Start, to: inside(seed) },
        7 => Command::Trim { clip: id, edge: Edge::End, to: inside(seed) },
        8 => Command::Move { clips: vec![id], after: Some(t.main[dice(seed, t.main.len())].id) },
        9 => Command::AddItem { timeline, item: title_at(id, inside(seed).seconds(), 40) },
        10 => Command::Freeze { clip: id, at: inside(seed), length: Frames(20) },
        11 => Command::Paste { timeline, at: Frames(dice(seed, 5000) as i64), what: copy(t, &[id], &[]) },
        12 if !project.bin.is_empty() => Command::RestoreTimeline { timeline: project.bin[0].timeline.id },
        _ if project.timelines.len() < 4 => Command::CopyTimeline { timeline, name: "copy".into() },
        _ => Command::DeleteTimeline { timeline },
    }
}

#[test]
fn every_random_edit_can_be_undone_and_redone() {
    let (mut project, library) = stream();
    let (mut seed, mut applied) = (7, 0);
    for _ in 0..4000 {
        let command = random_command(&project, &mut seed);
        let mut after = project.clone();
        if apply(&mut after, &library, By::PERSON, &command).is_err() {
            continue;
        }
        applied += 1;
        let changes = compare(&project, &after);
        let mut again = project.clone();
        play(&mut again, &changes);
        again.next_id = after.next_id;
        assert_eq!(again, after, "redo of {command:?}");
        play(&mut again, &reversed(&changes));
        again.next_id = project.next_id;
        assert_eq!(again, project, "undo of {command:?}");
        for t in &after.timelines {
            assert!(t.main.iter().all(|c| c.length > Frames::ZERO), "a clip without length after {command:?}");
            for item in &t.items {
                if let Anchor::Moment { clip, .. } = item.start {
                    assert!(t.clip(clip).is_some(), "an item lost its clip after {command:?}");
                }
            }
        }
        project = after;
    }
    assert!(applied > 2000, "only {applied} edits were allowed");
    let saved = serde_json::to_string(&project).unwrap();
    assert_eq!(serde_json::from_str::<Project>(&saved).unwrap(), project);
}
