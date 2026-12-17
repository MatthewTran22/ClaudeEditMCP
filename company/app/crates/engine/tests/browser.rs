//! The simple page, in a real (headless) Edge, against the real engine: a pasted picture, a dropped file,
//! files that the app's window reports, and Undo. It needs the page built (`build-page.sh`) and Edge.
//!
//! The folder of the built page: EDITOR_WEB, or `ui/shell/dist`. The tests share the browser port 4339, so
//! run them one at a time: `cargo test -p editor-engine --test browser -- --test-threads=1`.

use std::path::PathBuf;
use std::time::Duration;

use editor_engine::drive::Browser;
use std::sync::{Arc, Mutex};

use editor_engine::{Assistant, Engine, NoWindow, Options, serve};
use editor_media::Tools;
use editor_messages::{
    AssistantOrder, AssistantState, AssistantStatus, Connection, Event, Reply, Request,
};

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

/// None when the page is not built: others run `cargo test` without having built it. Set EDITOR_WEB, or
/// EDITOR_REQUIRE_BROWSER to make a missing page a failure.
fn built_page() -> Option<PathBuf> {
    let web = std::env::var_os("EDITOR_WEB").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui/shell/dist"),
        PathBuf::from,
    );
    if web.join("simple/index.html").exists() {
        return Some(web);
    }
    assert!(
        std::env::var_os("EDITOR_REQUIRE_BROWSER").is_none(),
        "the page is not built in {}: run build-page.sh, and set EDITOR_WEB if it is somewhere else",
        web.display()
    );
    eprintln!("SKIPPED: the page is not built in {}", web.display());
    None
}

fn media_names(engine: &Engine) -> Vec<String> {
    engine
        .open()
        .desk
        .now()
        .project
        .media
        .iter()
        .map(|m| m.name.clone())
        .collect()
}

fn wait_until(what: &str, mut ready: impl FnMut() -> bool) {
    for _ in 0..200 {
        if ready() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("gave up waiting for: {what}");
}

/// JavaScript that builds a File of the little picture, and puts it in a DataTransfer called `dt`.
fn file_in_transfer(name: &str) -> String {
    format!(
        "const bytes = Uint8Array.from(atob('{PNG}'), c => c.charCodeAt(0)); const dt = new DataTransfer(); dt.items.add(new File([bytes], '{name}', {{ type: 'image/png' }}));"
    )
}

#[test]
fn the_simple_page_takes_a_pasted_picture_a_dropped_file_and_undo() {
    let Some(web) = built_page() else { return };
    let home = std::env::temp_dir().join(format!("editor-browser-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let engine = Engine::start(Options {
        home: home.join("home"),
        project: None,
        window: Box::new(NoWindow),
        tools: Tools::find(),
    })
    .unwrap();
    let server = runtime
        .block_on(serve(engine.clone(), web, 0, "k".into()))
        .unwrap();
    let browser = Browser::start().unwrap();
    // Whatever happens, the browser that this test started must end, by its own process id.
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut page = browser.page().unwrap();
        page.open(&format!("http://127.0.0.1:{}/simple/?key=k", server.port))
            .unwrap();
        page.wait_for("document.querySelector('.simple header h1') !== null && document.body.innerText.includes('Media')", 20.0).unwrap();

        // A picture pasted from the clipboard, as the browser reports it.
        let paste = format!(
            "(() => {{ {} document.dispatchEvent(new ClipboardEvent('paste', {{ clipboardData: dt, bubbles: true, cancelable: true }})); return true; }})()",
            file_in_transfer("image.png")
        );
        page.eval(&paste).unwrap();
        wait_until("the pasted picture in the project", || {
            media_names(&engine).iter().any(|n| n.starts_with("image"))
        });
        page.wait_for("document.body.innerText.includes('image')", 10.0)
            .unwrap();

        // A file dropped on the window.
        let drop = format!(
            "(() => {{ {} document.body.dispatchEvent(new DragEvent('drop', {{ dataTransfer: dt, bubbles: true, cancelable: true, clientX: 300, clientY: 300 }})); return true; }})()",
            file_in_transfer("dropped.png")
        );
        page.eval(&drop).unwrap();
        wait_until("the dropped file in the project", || {
            media_names(&engine).iter().any(|n| n == "dropped.png")
        });

        // What the app's window does: it sees the drop itself, and tells the page with real paths.
        let from_explorer = home.join("from explorer.png");
        std::fs::write(&from_explorer, base64_decode(PNG)).unwrap();
        let paths = vec![from_explorer.to_string_lossy().to_string()];
        engine
            .events()
            .send(Event::FilesOver {
                x: 200.0,
                y: 200.0,
                names: vec!["from explorer.png".into()],
            })
            .unwrap();
        page.wait_for("document.querySelector('.drop.over') !== null", 10.0)
            .unwrap();
        engine
            .events()
            .send(Event::FilesDropped {
                x: 200.0,
                y: 200.0,
                paths,
            })
            .unwrap();
        wait_until("the file from the app's window in the project", || {
            media_names(&engine)
                .iter()
                .any(|n| n == "from explorer.png")
        });
        assert_eq!(media_names(&engine).len(), 3, "{:?}", media_names(&engine));
        page.wait_for("document.querySelector('.drop.over') === null", 10.0)
            .unwrap();
        page.wait_for(
            "document.querySelectorAll('.simple .rows .row').length >= 3",
            10.0,
        )
        .unwrap();

        // Undo with the button takes the last file out again.
        page.eval("[...document.querySelectorAll('button')].find(b => b.innerText.trim() === 'Undo').click()").unwrap();
        wait_until("undo", || media_names(&engine).len() == 2);
        page.wait_for(
            "document.querySelectorAll('.simple .rows .row').length === 2",
            10.0,
        )
        .unwrap();
        let shot = std::env::temp_dir().join("editor-simple-page.png");
        page.screenshot(&shot).unwrap();
    }));
    browser.stop();
    engine.close();
    let _ = std::fs::remove_dir_all(&home);
    if let Err(problem) = outcome {
        std::panic::resume_unwind(problem);
    }
}

fn base64_decode(text: &str) -> Vec<u8> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .unwrap()
}

/// A Claude that waits for Allow, and "runs its script" only once it is allowed.
struct Waiting {
    connection: Mutex<Connection>,
    script_ran: Mutex<bool>,
    events: editor_desk::Events,
}

impl Assistant for Waiting {
    fn status(&self) -> AssistantStatus {
        let connection = self.connection.lock().unwrap().clone();
        // As the real one: connected once a script has run. The window lists connections only then.
        let state = if *self.script_ran.lock().unwrap() {
            AssistantState::Connected
        } else {
            AssistantState::NotConnected
        };
        AssistantStatus {
            state,
            address: "http://127.0.0.1:1/".into(),
            changes: 0,
            result: None,
            connections: vec![connection],
        }
    }

    fn order(&self, order: AssistantOrder) {
        if let AssistantOrder::Allow { connection } = order {
            let mut mine = self.connection.lock().unwrap();
            if mine.id == connection {
                mine.allowed = true;
                *self.script_ran.lock().unwrap() = true;
            }
        }
        let _ = self.events.send(Event::Assistant(self.status()));
    }
}

fn click(page: &mut editor_engine::drive::Page, text: &str) {
    page.eval(&format!("[...document.querySelectorAll('button')].find(b => b.innerText.trim() === '{text}').click()")).unwrap();
}

fn name_of(engine: &Engine) -> String {
    engine.open().desk.now().project.name.clone()
}

#[test]
fn a_waiting_claude_is_allowed_and_everything_goes_back_to_before_it_came() {
    let Some(web) = built_page() else { return };
    let home = std::env::temp_dir().join(format!("editor-allow-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let engine = Engine::start(Options {
        home: home.join("home"),
        project: None,
        window: Box::new(NoWindow),
        tools: Tools::find(),
    })
    .unwrap();
    let rename = |name: &str| Request::Edit {
        title: "Rename".into(),
        commands: vec![editor_core::Command::RenameProject { name: name.into() }],
    };
    engine.answer(rename("Before Claude")).unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    // The name is hostile on purpose: it must be shown as text.
    let connection = Connection {
        id: "c1".into(),
        name: "<b>Claude Test</b>".into(),
        since: editor_desk::seconds_now(),
        allowed: false,
    };
    let assistant = Arc::new(Waiting {
        connection: Mutex::new(connection),
        script_ran: Mutex::new(false),
        events: engine.events(),
    });
    engine.set_assistant(assistant.clone());
    let server = runtime
        .block_on(serve(engine.clone(), web, 0, "k".into()))
        .unwrap();
    let browser = Browser::start().unwrap();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut page = browser.page().unwrap();
        page.open(&format!("http://127.0.0.1:{}/simple/?key=k", server.port))
            .unwrap();
        page.wait_for(
            "document.body.innerText.includes('A new Claude wants to use your editor. Allow?')",
            20.0,
        )
        .unwrap();
        page.wait_for(
            "document.querySelector('.waiting').innerText.includes('<b>Claude Test</b>')",
            5.0,
        )
        .unwrap();
        assert!(
            !*assistant.script_ran.lock().unwrap(),
            "nothing may run before Allow"
        );

        click(&mut page, "Allow");
        wait_until("the script runs after Allow", || {
            *assistant.script_ran.lock().unwrap()
        });
        page.wait_for("document.querySelector('.waiting') === null && document.body.innerText.includes('Disconnect')", 10.0).unwrap();

        // Claude makes an edit, then the person changes the name: going back to before Claude takes both.
        // (A change of name alone makes no row in "What Claude changed", so the card would not show.)
        let draft = engine.open().desk.draft();
        let mut draft = draft;
        let made = editor_core::apply(
            &mut draft.project,
            &draft.library,
            editor_core::apply::By::CLAUDE,
            &editor_core::Command::NewTimeline {
                name: "By Claude".into(),
                shape: None,
            },
        )
        .unwrap();
        engine
            .open()
            .desk
            .commit(draft, "New edit by Claude", made)
            .unwrap();
        engine.answer(rename("After Claude")).unwrap();
        page.wait_for(
            "document.querySelector('.simple header h1').innerText === 'After Claude'",
            10.0,
        )
        .unwrap();

        // The list of Claude's changes comes a moment after the change itself.
        let buttons = "[...document.querySelectorAll('button')].map(b => b.innerText.trim())";
        if let Err(problem) =
            page.wait_for("document.body.innerText.includes('Undo all Claude')", 10.0)
        {
            let shown = page.eval(buttons);
            panic!("no Undo all button: {problem:?}; buttons: {shown:?}");
        }
        // The apostrophe is escaped for the page's own quotes.
        click(&mut page, "Undo all Claude\\'s changes");
        page.wait_for("document.querySelector('.notice.asking') !== null && document.body.innerText.includes('Take mine back too')", 10.0).unwrap();
        assert_eq!(
            name_of(&engine),
            "After Claude",
            "nothing may change before the person says yes"
        );
        click(&mut page, "Take mine back too");
        wait_until("everything back to before Claude", || {
            name_of(&engine) == "Before Claude"
        });
        page.wait_for("document.querySelector('.notice.asking') === null", 10.0)
            .unwrap();
        // The engine says the same through the plain request.
        assert!(matches!(
            engine.answer(Request::Everything),
            Ok(Reply::Everything(_))
        ));
        let shot = std::env::temp_dir().join("editor-allow-page.png");
        page.screenshot(&shot).unwrap();
    }));
    browser.stop();
    engine.close();
    let _ = std::fs::remove_dir_all(&home);
    if let Err(problem) = outcome {
        std::panic::resume_unwind(problem);
    }
}
