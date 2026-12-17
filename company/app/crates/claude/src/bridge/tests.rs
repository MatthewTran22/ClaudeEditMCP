//! The helper code, now inside the app, against a pretend bridge that speaks the protocol. The real
//! bridge was tested with the same helper code in the bridge folder.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use editor_messages::AssistantOrder;
use protocol::{FromApp, FromBridge, NewPerson, Outcome, Part};
use tokio::sync::mpsc;

use crate::tests::{lab, library, video};

struct Pretend {
    /// What the app said.
    heard: Mutex<Option<mpsc::UnboundedReceiver<FromApp>>>,
    said: mpsc::UnboundedSender<FromApp>,
    /// What the pretend bridge says to the app.
    speak: Mutex<Option<mpsc::UnboundedReceiver<FromBridge>>>,
}

async fn socket(
    upgrade: WebSocketUpgrade,
    State(pretend): State<Arc<Pretend>>,
) -> impl IntoResponse {
    upgrade.on_upgrade(move |ws| talk(ws, pretend))
}

async fn talk(mut ws: WebSocket, pretend: Arc<Pretend>) {
    let Some(mut speak) = pretend
        .speak
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
    else {
        return;
    };
    loop {
        tokio::select! {
            Some(message) = speak.recv() => {
                if ws.send(Message::text(serde_json::to_string(&message).unwrap_or_default())).await.is_err() {
                    return;
                }
            }
            incoming = ws.recv() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    if let Ok(message) = serde_json::from_str::<FromApp>(&text) {
                        let _ = pretend.said.send(message);
                    }
                }
                Some(Ok(_)) => {}
                _ => return,
            }
        }
    }
}

fn next(
    heard: &mut mpsc::UnboundedReceiver<FromApp>,
    runtime: &tokio::runtime::Runtime,
) -> FromApp {
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(20), heard.recv())
            .await
            .expect("the app said something")
            .expect("open")
    })
}

#[test]
fn off_until_set_up_then_runs_calls_and_asks_for_a_permit() {
    let lab = lab("bridge");
    library(&lab);
    video(
        &lab,
        "Stream.mp4",
        600.0,
        &[
            (100.0, "So the alarm goes off."),
            (104.0, "And we are fine."),
        ],
    );
    // Off: nothing connected, nothing written.
    assert!(crate::bridge::set(&lab.claude, "status").starts_with("Off"));
    assert!(crate::lock(&lab.claude.bridge).is_none());

    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let (said, mut heard) = mpsc::unbounded_channel();
    let (speak, listen) = mpsc::unbounded_channel();
    let pretend = Arc::new(Pretend {
        heard: Mutex::new(None),
        said,
        speak: Mutex::new(Some(listen)),
    });
    let app = Router::new()
        .route(
            "/people",
            post(|| async {
                axum::Json(NewPerson {
                    person: "p1".into(),
                    helper_secret: "s1".into(),
                    link: "http://127.0.0.1/none".into(),
                })
            }),
        )
        .route("/app", get(socket))
        .with_state(pretend.clone());
    let listener = runtime
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .expect("bind");
    let port = listener.local_addr().expect("address").port();
    runtime.spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let _ = &pretend.heard;

    assert!(
        crate::bridge::set(&lab.claude, &format!("on http://127.0.0.1:{port}"))
            .starts_with("Connecting")
    );
    let FromApp::Hello {
        protocol: version,
        tools,
        ..
    } = next(&mut heard, &runtime)
    else {
        panic!("the first message is Hello")
    };
    assert_eq!(version, protocol::PROTOCOL);
    let tools = tools.expect("the descriptions go with hello");
    assert!(tools.execute.contains("t.add") && !tools.search.is_empty());
    speak
        .send(FromBridge::Welcome {
            person: "p1".into(),
            access_until: None,
            free_left: 1,
        })
        .expect("send");

    // The person presses Allow for the bridge, once.
    let over = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let person = {
        let (claude, over) = (lab.claude.clone(), over.clone());
        std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(20);
            while Instant::now() < until && !over.load(std::sync::atomic::Ordering::Relaxed) {
                for c in editor_engine::Assistant::status(claude.as_ref())
                    .connections
                    .iter()
                    .filter(|c| !c.allowed)
                {
                    editor_engine::Assistant::order(
                        claude.as_ref(),
                        AssistantOrder::Allow {
                            connection: c.id.clone(),
                        },
                    );
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        })
    };
    let first = lab.engine.open().desk.now().project.media[0].id.0;
    let script = format!(
        r#"const t = timeline("Web"); return t.add("m{first}", {{from: "so the alarm goes off", to: "we are fine"}})"#
    );
    speak
        .send(FromBridge::Call {
            id: 1,
            tool: "execute".into(),
            input: script,
        })
        .expect("send");
    let FromApp::Result { id, outcome, parts } = next(&mut heard, &runtime) else {
        panic!("a result")
    };
    assert_eq!((id, outcome), (1, Outcome::Worked));
    assert!(
        matches!(&parts[0], Part::Text { text } if text.contains("alarm goes off")),
        "{parts:?}"
    );

    speak
        .send(FromBridge::Call {
            id: 2,
            tool: "search".into(),
            input: "zoom".into(),
        })
        .expect("send");
    let FromApp::Result { id, outcome, .. } = next(&mut heard, &runtime) else {
        panic!("a result")
    };
    assert_eq!((id, outcome), (2, Outcome::Worked));

    // A video: the door asks for a permit first, and without access nothing is changed.
    let step = lab.engine.open().desk.now().step;
    let script = format!(
        r#"const t = timeline("Web"); t.add("m{first}", {{from: "and we are fine", to: "we are fine"}}); t.export({{name: "Web"}}); return 1"#
    );
    speak
        .send(FromBridge::Call {
            id: 3,
            tool: "execute".into(),
            input: script,
        })
        .expect("send");
    let FromApp::Permit { jobs } = next(&mut heard, &runtime) else {
        panic!("a permit is asked for")
    };
    assert_eq!(jobs.len(), 1);
    assert!(
        !jobs[0].edit.is_empty(),
        "the bridge needs to know the edit"
    );
    speak
        .send(FromBridge::PermitAnswer {
            jobs: jobs.into_iter().map(|j| j.job).collect(),
            allowed: false,
            message: "The free video of this account is used and there is no access.".into(),
        })
        .expect("send");
    let FromApp::Result { id, outcome, parts } = next(&mut heard, &runtime) else {
        panic!("a result")
    };
    assert_eq!((id, outcome), (3, Outcome::NoAccess));
    assert!(
        matches!(&parts[0], Part::Text { text } if text.contains("no access")),
        "{parts:?}"
    );
    assert_eq!(
        lab.engine.open().desk.now().step,
        step,
        "nothing was changed"
    );

    // Off again.
    assert!(crate::bridge::set(&lab.claude, "off").starts_with("Not connected"));
    assert!(crate::lock(&lab.claude.settings).bridge.is_none());
    over.store(true, std::sync::atomic::Ordering::Relaxed);
    person.join().expect("person");
}

#[test]
fn after_a_crash_a_job_is_finished_when_its_video_is_there_and_failed_when_it_is_not() {
    let folder = std::env::temp_dir().join(format!("editor-claude-crash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("exports")).expect("folder");
    let job = |clip: &str| super::store::Job {
        id: "j".into(),
        folder: folder.to_string_lossy().to_string(),
        clip: clip.into(),
        began: super::store::now() - 5,
        stage: super::store::Stage::Open,
    };
    assert!(
        !super::videos::video_is_there(&job("Best of")),
        "no file: failed"
    );
    std::fs::write(folder.join("exports").join("Best of 2.mp4"), b"video").expect("write");
    assert!(
        super::videos::video_is_there(&job("Best of")),
        "the file is there, with a number added: finished"
    );
    assert!(
        !super::videos::video_is_there(&job("Best")),
        "another name is not ours"
    );
    // A file that was there long before the job is not its video.
    let old = super::store::Job {
        began: super::store::now() + 3600,
        ..job("Best of")
    };
    assert!(!super::videos::video_is_there(&old));
    let _ = std::fs::remove_dir_all(&folder);
}
