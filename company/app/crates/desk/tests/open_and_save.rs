use editor_core::{Command, Refused, Shape};
use editor_desk::Desk;

fn desk(folder: &std::path::Path) -> Result<Desk, Refused> {
    Desk::open(folder, "Test", tokio::sync::broadcast::channel(100).0)
}

fn new_edit(name: &str) -> [Command; 1] {
    [Command::NewTimeline {
        name: name.into(),
        shape: Some(Shape::Tall),
    }]
}

#[test]
fn a_project_opens_as_it_was_left_and_undo_survives() {
    let folder = std::env::temp_dir().join(format!("editor-desk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);

    let first = desk(&folder).unwrap();
    assert!(desk(&folder).is_err_and(|e| e.code == "open_elsewhere"));
    for name in ["one", "two", "three"] {
        first.edit("New edit", &new_edit(name)).unwrap();
    }
    first.undo().unwrap();
    let left = first.now().project;
    drop(first);

    let second = desk(&folder).unwrap();
    assert_eq!(second.now().project.timelines, left.timelines);
    second.redo().unwrap();
    assert_eq!(second.now().project.timelines.len(), 4);
    second.undo().unwrap();
    second.undo().unwrap();
    second.edit("New edit", &new_edit("four")).unwrap();
    second.save_whole();
    let left = second.now().project;
    drop(second);

    let third = desk(&folder).unwrap();
    assert_eq!(third.now().project, left);
    assert!(third.redo().is_err(), "a new edit drops what was undone");
    third.undo().unwrap();
    assert_eq!(third.now().project.timelines.len(), 2);
    drop(third);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_draft_is_refused_when_the_person_was_faster() {
    let folder = std::env::temp_dir().join(format!("editor-draft-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let desk = desk(&folder).unwrap();
    let draft = desk.draft();
    desk.edit("New edit", &new_edit("by hand")).unwrap();
    assert!(
        desk.commit(draft, "Claude", Default::default())
            .is_err_and(|e| e.code == "moved_on")
    );
    drop(desk);
    std::fs::remove_dir_all(&folder).unwrap();
}
