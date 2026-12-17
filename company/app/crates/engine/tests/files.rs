//! Missing files and moved projects.

use std::path::{Path, PathBuf};

use editor_engine::{Engine, NoWindow, Options};
use editor_media::Tools;
use editor_messages::{ImportTo, Reply, Request};

fn start(home: &Path, project: Option<PathBuf>) -> std::sync::Arc<Engine> {
    Engine::start(Options {
        home: home.to_path_buf(),
        project,
        window: Box::new(NoWindow),
        tools: Tools::find(),
    })
    .unwrap()
}

fn fresh(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("editor-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// A real small picture, made by ffmpeg, of the colour asked for, so each file is different.
fn picture(path: &Path, colour: &str) {
    let tools = Tools::find();
    let ok = tools
        .ffmpeg()
        .args(["-f", "lavfi", "-i", &format!("color=c={colour}:s=32x32")])
        .args(["-frames:v", "1"])
        .arg(path)
        .status()
        .unwrap();
    assert!(ok.success());
}

fn media_paths(engine: &Engine) -> Vec<String> {
    engine
        .open()
        .desk
        .now()
        .project
        .media
        .iter()
        .map(|m| m.path.clone())
        .collect()
}

#[test]
fn finding_one_missing_file_finds_the_others_beside_it() {
    let root = fresh("find");
    let (old, new) = (root.join("old"), root.join("new"));
    std::fs::create_dir_all(&old).unwrap();
    for (name, colour) in [("a.png", "red"), ("b.png", "green"), ("c.png", "blue")] {
        picture(&old.join(name), colour);
    }
    let engine = start(&root.join("home"), None);
    let paths: Vec<String> = ["a.png", "b.png", "c.png"]
        .iter()
        .map(|n| old.join(n).to_string_lossy().to_string())
        .collect();
    engine
        .answer(Request::Import {
            paths,
            to: ImportTo::List,
        })
        .unwrap();
    // The folder was moved, and a file that is not part of the project went along.
    std::fs::rename(&old, &new).unwrap();
    picture(&new.join("d.png"), "white");
    assert!(media_paths(&engine).iter().all(|p| !Path::new(p).exists()));

    let first = engine.open().desk.now().project.media[0].id;
    let Reply::Made(made) = engine
        .answer(Request::FindFile {
            media: first,
            path: Some(new.join("a.png").to_string_lossy().to_string()),
        })
        .unwrap()
    else {
        panic!("no answer")
    };
    assert!(
        made.notes.iter().any(|n| n.contains("2 more")),
        "{:?}",
        made.notes
    );
    assert!(
        media_paths(&engine)
            .iter()
            .all(|p| Path::new(p).starts_with(&new) && Path::new(p).exists()),
        "{:?}",
        media_paths(&engine)
    );
    assert_eq!(media_paths(&engine).len(), 3, "d.png was not added");
    // One step to undo, not three.
    let steps = engine.open().desk.history().steps.len();
    engine.answer(Request::Undo).unwrap();
    assert_eq!(engine.open().desk.history().now, steps as u64 - 1);
    assert!(media_paths(&engine).iter().all(|p| !Path::new(p).exists()));
    engine.close();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_file_with_the_same_name_but_other_content_is_not_taken_for_the_missing_one() {
    let root = fresh("impostor");
    let (old, new) = (root.join("old"), root.join("new"));
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&new).unwrap();
    picture(&old.join("a.png"), "red");
    picture(&old.join("b.png"), "green");
    let engine = start(&root.join("home"), None);
    let paths: Vec<String> = ["a.png", "b.png"]
        .iter()
        .map(|n| old.join(n).to_string_lossy().to_string())
        .collect();
    engine
        .answer(Request::Import {
            paths,
            to: ImportTo::List,
        })
        .unwrap();
    std::fs::remove_dir_all(&old).unwrap();
    picture(&new.join("a.png"), "red");
    picture(&new.join("b.png"), "yellow");
    let first = engine.open().desk.now().project.media[0].id;
    engine
        .answer(Request::FindFile {
            media: first,
            path: Some(new.join("a.png").to_string_lossy().to_string()),
        })
        .unwrap();
    let paths = media_paths(&engine);
    assert!(Path::new(&paths[0]).exists());
    assert!(
        !Path::new(&paths[1]).exists(),
        "b.png in the new folder is another picture"
    );
    engine.close();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_moved_project_is_found_again() {
    let root = fresh("moved");
    let (home, first_place, second_place) = (root.join("home"), root.join("one"), root.join("two"));
    std::fs::create_dir_all(&first_place).unwrap();
    std::fs::create_dir_all(&second_place).unwrap();
    let project = first_place.join("Stream");
    let engine = start(&home, Some(project.clone()));
    engine.close();
    drop(engine);
    // The person moves the folder in Explorer.
    std::fs::rename(&project, second_place.join("Stream")).unwrap();

    // The recent list points to the new place, and the next start opens it instead of making a new one.
    let engine = start(&home, None);
    assert_eq!(engine.open().desk.folder(), second_place.join("Stream"));
    let Reply::Recent(list) = engine.answer(Request::RecentProjects).unwrap() else {
        panic!("no list")
    };
    assert_eq!(list.len(), 1);
    assert_eq!(Path::new(&list[0].folder), second_place.join("Stream"));
    // Asking for the old folder by hand works too, now that the project lives beside another known one.
    engine
        .answer(Request::OpenProject {
            folder: Some(project.to_string_lossy().to_string()),
        })
        .unwrap();
    assert_eq!(engine.open().desk.folder(), second_place.join("Stream"));
    engine.close();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn rejected_files_are_all_named_and_a_second_drop_is_said_to_be_a_copy() {
    let root = fresh("rejects");
    let engine = start(&root.join("home"), None);
    let (broken, notes, good) = (
        root.join("broken.mp4"),
        root.join("notes.txt"),
        root.join("pic.png"),
    );
    std::fs::write(
        &broken,
        (0..2000u32)
            .map(|n| (n * 7 % 251) as u8)
            .collect::<Vec<u8>>(),
    )
    .unwrap();
    std::fs::write(&notes, "hello").unwrap();
    picture(&good, "red");
    let say = |paths: Vec<&Path>| {
        engine.answer(Request::Import {
            paths: paths
                .iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect(),
            to: ImportTo::List,
        })
    };
    // Only bad files: one refusal that names both.
    let Err(refusal) = say(vec![&broken, &notes]) else {
        panic!("bad files were accepted");
    };
    assert!(refusal.message.contains("broken.mp4") && refusal.message.contains("notes.txt"));
    // A good file beside them: the notes name both bad ones.
    let Reply::Made(made) = say(vec![&broken, &notes, &good]).unwrap() else {
        panic!("not made");
    };
    assert!(made.notes.iter().any(|n| n.contains("broken.mp4")));
    assert!(made.notes.iter().any(|n| n.contains("notes.txt")));
    // The same picture again, saved under another path as a browser does: it is said to be a copy.
    let again = engine.free_pasted_name("pic", "png", false).unwrap();
    std::fs::copy(&good, &again).unwrap();
    let again2 = engine.free_pasted_name("pic", "png", false).unwrap();
    std::fs::copy(&good, &again2).unwrap();
    assert_eq!(
        again2.file_name().unwrap(),
        "pic.png",
        "the dropped name is kept"
    );
    let Reply::Made(made) = say(vec![&again]).unwrap() else {
        panic!("not made");
    };
    assert!(
        made.notes
            .iter()
            .any(|n| n.contains("pic.png") && n.contains("already"))
    );
}

/// The window shows the notes that come with the announced change, not the ones in the reply to the page
/// that asked. A second copy of a picture must be said to be one in the announcement.
#[test]
fn the_note_about_a_second_copy_is_in_the_announced_change() {
    let root = fresh("twin-event");
    let engine = start(&root.join("home"), None);
    let (first, second) = (root.join("pic.png"), root.join("again.png"));
    picture(&first, "blue");
    std::fs::copy(&first, &second).unwrap();
    let add = |path: &Path| {
        engine
            .answer(Request::Import {
                paths: vec![path.to_string_lossy().to_string()],
                to: ImportTo::List,
            })
            .unwrap();
    };
    add(&first);
    let mut heard = engine.events().subscribe();
    add(&second);
    let mut notes = Vec::new();
    while let Ok(event) = heard.try_recv() {
        if let editor_messages::Event::Changed { notes: n, .. } = event {
            notes.extend(n);
        }
    }
    assert!(
        notes.iter().any(|n| n.contains("already")),
        "no note in the announcement: {notes:?}"
    );
}

#[test]
fn without_a_window_the_editor_is_seen_while_a_page_listens() {
    let home = fresh("seen");
    let engine = start(&home, None);
    assert!(!engine.is_seen());
    let page = engine.page_listens();
    assert!(engine.is_seen());
    drop(page);
    assert!(!engine.is_seen());
}
