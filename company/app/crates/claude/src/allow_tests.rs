//! A Claude the person has not allowed can do nothing: not search, not run, not read the project. The call
//! waits for the answer, and is refused if the answer is no or never comes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use editor_core::{Refused, refused};
use editor_engine::{Clipboard, Engine, Options as EngineOptions, Window};
use editor_media::Tools;
use editor_messages::{AssistantOrder, Connection};

use crate::door::{self, Who};
use crate::{Claude, Options, start_with, store};

/// A window that only counts how often it was asked to show itself.
struct CountingWindow(Arc<AtomicUsize>);

impl Window for CountingWindow {
    fn is_open(&self) -> bool {
        false
    }
    fn show(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
    fn pick_files(&self) -> Result<Option<Vec<PathBuf>>, Refused> {
        Err(refused("no_window", "test"))
    }
    fn pick_file(&self, _: &str) -> Result<Option<PathBuf>, Refused> {
        Err(refused("no_window", "test"))
    }
    fn pick_folder(&self) -> Result<Option<PathBuf>, Refused> {
        Err(refused("no_window", "test"))
    }
    fn show_in_folder(&self, _: &Path) -> Result<(), Refused> {
        Ok(())
    }
    fn open_file(&self, _: &Path) -> Result<(), Refused> {
        Ok(())
    }
    fn clipboard(&self) -> Result<Clipboard, Refused> {
        Ok(Clipboard::Empty)
    }
    fn mark_clipboard(&self) {}
}

struct Room {
    engine: Arc<Engine>,
    claude: Arc<Claude>,
    shown: Arc<AtomicUsize>,
    home: PathBuf,
}

impl Drop for Room {
    fn drop(&mut self) {
        self.engine.close();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

fn room(name: &str) -> Room {
    let home = std::env::temp_dir().join(format!("editor-allow-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let shown = Arc::new(AtomicUsize::new(0));
    let engine = Engine::start(EngineOptions {
        home: home.clone(),
        project: None,
        window: Box::new(CountingWindow(shown.clone())),
        tools: Tools::find(),
    })
    .expect("engine");
    let claude = start_with(
        &engine,
        Options {
            home: Some(home.clone()),
            port: None,
            no_server: true,
        },
    )
    .expect("claude");
    Room {
        engine,
        claude,
        shown,
        home,
    }
}

fn wait_until(mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < until, "waited too long");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn connections(room: &Room) -> Vec<Connection> {
    editor_engine::Assistant::status(room.claude.as_ref()).connections
}

fn timeline_name(room: &Room) -> String {
    room.engine.open().desk.now().project.timelines[0]
        .name
        .clone()
}

fn answer(room: &Room, who: &Who, allow: bool) {
    let connection = who.id.clone();
    let order = if allow {
        AssistantOrder::Allow { connection }
    } else {
        AssistantOrder::Remove { connection }
    };
    editor_engine::Assistant::order(room.claude.as_ref(), order);
}

const CHANGE: &str = r#"timeline("Changed by test"); return 1"#;

/// A new client calls both tools at once. Returns the two waiting calls.
fn two_calls(
    room: &Room,
    who: &Who,
) -> (
    std::thread::JoinHandle<door::Answer>,
    std::thread::JoinHandle<Result<String, Refused>>,
) {
    let (c1, w1) = (room.claude.clone(), who.clone());
    let (c2, w2) = (room.claude.clone(), who.clone());
    let run = std::thread::spawn(move || door::run_script_as(&c1, &w1, CHANGE));
    let search = std::thread::spawn(move || door::search_as(&c2, &w2, "zoom"));
    (run, search)
}

#[test]
fn a_client_nobody_allowed_waits_and_changes_nothing_until_allowed() {
    let room = room("waits");
    let who = Who::mcp("test");
    let (run, search) = two_calls(&room, &who);
    wait_until(|| !connections(&room).is_empty());
    std::thread::sleep(Duration::from_millis(300));
    assert!(!connections(&room)[0].allowed);
    assert!(
        !run.is_finished() && !search.is_finished(),
        "nothing runs before the answer"
    );
    assert_eq!(
        timeline_name(&room),
        "Edit 1",
        "nothing changed before the answer"
    );
    assert!(
        room.shown.load(Ordering::Relaxed) >= 1,
        "the window is shown for the question"
    );
    answer(&room, &who, true);
    let ran = run.join().expect("thread");
    assert!(!ran.failed(), "{}", ran.text);
    assert!(search.join().expect("thread").is_ok());
    assert_eq!(timeline_name(&room), "Changed by test");
    assert!(connections(&room)[0].allowed);
}

#[test]
fn a_client_that_is_not_allowed_is_refused_and_nothing_changes() {
    let room = room("refused");
    let who = Who::mcp("test");
    let (run, search) = two_calls(&room, &who);
    wait_until(|| !connections(&room).is_empty());
    answer(&room, &who, false);
    let ran = run.join().expect("thread");
    assert!(ran.failed());
    assert!(ran.text.contains("did not allow"), "{}", ran.text);
    assert!(!ran.text.contains("removed:"), "no code word in front: {}", ran.text);
    let searched = search.join().expect("thread").expect_err("refused");
    assert!(
        searched.message.contains("did not allow"),
        "{}",
        searched.message
    );
    assert_eq!(timeline_name(&room), "Edit 1");
    assert!(
        connections(&room).is_empty(),
        "no record of an allowed client"
    );
}

#[test]
fn an_unanswered_question_ends_in_a_refusal_and_the_window_is_shown_each_time() {
    let room = room("silence");
    let who = Who::mcp("test");
    let now = editor_desk::seconds_now();
    let first = room.claude.admit_at(&who, Duration::from_millis(50), now);
    let message = first.expect_err("not allowed").message;
    assert!(message.contains("Nothing was run"), "{message}");
    assert!(
        !message.contains(":\\") && !message.contains(".json"),
        "no file names for Claude: {message}"
    );
    assert!(!connections(&room)[0].allowed);
    let after_first = room.shown.load(Ordering::Relaxed);
    assert!(after_first >= 1);
    // Asking again while the question is still open shows the window again.
    assert!(
        room.claude
            .admit_at(&who, Duration::from_millis(50), now)
            .is_err()
    );
    assert!(room.shown.load(Ordering::Relaxed) > after_first);
    assert_eq!(timeline_name(&room), "Edit 1");
}

#[test]
fn an_allowed_client_does_not_bring_the_window_up() {
    let room = room("quiet");
    let who = Who::mcp("test");
    let first = {
        let (claude, who) = (room.claude.clone(), who.clone());
        std::thread::spawn(move || door::search_as(&claude, &who, "zoom"))
    };
    wait_until(|| !connections(&room).is_empty());
    answer(&room, &who, true);
    assert!(first.join().expect("thread").is_ok());
    let before = room.shown.load(Ordering::Relaxed);
    assert!(door::search_as(&room.claude, &who, "zoom").is_ok());
    assert_eq!(room.shown.load(Ordering::Relaxed), before);
}

#[test]
fn after_a_restart_an_allowed_client_stays_and_an_open_question_is_gone() {
    let room = room("restart");
    store::write_connections(
        &room.claude.folder,
        &[
            Connection {
                id: "mcp:kept".into(),
                name: "kept".into(),
                since: 1,
                allowed: true,
            },
            Connection {
                id: "mcp:asked".into(),
                name: "asked".into(),
                since: 2,
                allowed: false,
            },
        ],
    );
    let again = Claude::new(
        &room.engine,
        &Options {
            home: Some(room.home.clone()),
            port: None,
            no_server: true,
        },
    )
    .expect("claude");
    let all = editor_engine::Assistant::status(again.as_ref()).connections;
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].id, "mcp:kept");
    assert!(all[0].allowed);
    // It still works without a new question.
    assert!(door::search_as(&again, &Who::mcp("kept"), "zoom").is_ok());
}
