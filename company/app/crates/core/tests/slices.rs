//! The base for slices (SLICES.md): old projects still open, slices travel with undo, and where a
//! slice plays.

mod common;

use std::sync::Arc;

use common::*;
use editor_core::apply::By;
use editor_core::change::{compare, play, reversed};
use editor_core::*;

fn a_slice(id: u32, name: &str) -> Slice {
    Slice {
        id: SliceId(id),
        name: name.into(),
        why: "she orders 80 nuggets".into(),
        source: None,
        state: SliceState::Idea,
        by_hand: Vec::new(),
    }
}

/// The stream cut into three clips at 10 s and 20 s.
fn three_clips() -> Project {
    let (mut project, _) = with_stream(30.0, 720);
    for at in [10.0, 20.0] {
        let clip = project.timelines[0].main.last().unwrap().id;
        apply(
            &mut project,
            &Library::default(),
            By::PERSON,
            &Command::Split {
                clip,
                at: seconds(at),
            },
        )
        .unwrap();
    }
    assert_eq!(project.timelines[0].main.len(), 3);
    project
}

#[test]
fn a_project_from_before_slices_still_opens() {
    let project = three_clips();
    let mut saved = serde_json::to_value(&project).unwrap();
    for timeline in saved["timelines"].as_array_mut().unwrap() {
        timeline.as_object_mut().unwrap().remove("slices");
        for clip in timeline["main"].as_array_mut().unwrap() {
            clip.as_object_mut().unwrap().remove("slice");
        }
    }
    let opened: Project = serde_json::from_value(saved).unwrap();
    assert_eq!(opened, project);
}

#[test]
fn slices_are_undone_and_redone_with_their_timeline() {
    let old = three_clips();
    let mut new = old.clone();
    let t = Arc::make_mut(&mut new.timelines[0]);
    t.slices.push(a_slice(50, "the 80 nuggets order"));
    t.main[1].slice = Some(SliceId(50));

    let changes = compare(&old, &new);
    let mut redone = old.clone();
    play(&mut redone, &changes);
    assert_eq!(redone, new);
    play(&mut redone, &reversed(&changes));
    assert_eq!(redone, old);
}

#[test]
fn a_slice_plays_from_its_first_live_clip_to_its_last() {
    let mut project = three_clips();
    let t = Arc::make_mut(&mut project.timelines[0]);
    t.slices.push(a_slice(50, "the 80 nuggets order"));
    t.main[1].slice = Some(SliceId(50));
    t.main[2].slice = Some(SliceId(50));
    let layout = lay_out(t);
    let stretch = layout.slice(t, SliceId(50)).unwrap();
    assert_eq!(stretch.from, layout.clips[1].from);
    assert_eq!(stretch.to, layout.clips[2].to);
    assert_eq!(
        project.timeline_with_slice(SliceId(50)).unwrap().id,
        TimelineId(1)
    );

    // Nothing of it plays once its clips are cut.
    let t = Arc::make_mut(&mut project.timelines[0]);
    for clip in &mut t.main[1..] {
        clip.cut = Some(CutNote {
            by: Author::Person,
            why: String::new(),
            whole: true,
        });
    }
    assert_eq!(lay_out(t).slice(t, SliceId(50)), None);
    assert_eq!(lay_out(t).slice(t, SliceId(51)), None);
}
