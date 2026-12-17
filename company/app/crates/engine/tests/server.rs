//! The real server, started for real, and spoken to over plain TCP like a stranger would.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use editor_engine::{Engine, NoWindow, Options, Server, serve};
use editor_media::Tools;
use editor_messages::{Event, ImportTo, Reply, Request};
use tungstenite::Message;

const KEY: &str = "test-key";
/// A red picture, one pixel big.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

struct Harness {
    runtime: tokio::runtime::Runtime,
    engine: Arc<Engine>,
    server: Server,
    folder: PathBuf,
}

impl Harness {
    fn start(name: &str) -> Harness {
        let folder =
            std::env::temp_dir().join(format!("editor-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let web = folder.join("web");
        std::fs::create_dir_all(&web).unwrap();
        std::fs::write(web.join("index.html"), "<html>the page</html>").unwrap();
        std::fs::write(folder.join("secret.txt"), "not for strangers").unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _inside = runtime.enter();
        let options = Options {
            home: folder.join("home"),
            project: None,
            window: Box::new(NoWindow),
            tools: Tools::find(),
        };
        let engine = Engine::start(options).unwrap();
        let server = runtime
            .block_on(serve(engine.clone(), web, 0, KEY.into()))
            .unwrap();
        Harness {
            runtime,
            engine,
            server,
            folder,
        }
    }

    /// One request, as raw text. Gives the status line's number and the body.
    fn raw(&self, head: &str, body: &[u8]) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.server.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        let mut all = Vec::new();
        let _ = stream.read_to_end(&mut all);
        let text = String::from_utf8_lossy(&all).to_string();
        let status = text
            .split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        (
            status,
            text.split_once("\r\n\r\n")
                .map_or(String::new(), |(_, b)| b.to_string()),
        )
    }

    fn get(&self, path: &str, extra: &str) -> (u16, String) {
        let host = format!("127.0.0.1:{}", self.server.port);
        self.raw(
            &format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{extra}\r\n"),
            b"",
        )
    }

    fn cookie(&self) -> String {
        format!("Cookie: editor_{}={KEY}\r\n", self.server.port)
    }

    fn post(&self, path: &str, kind: &str, body: &[u8]) -> (u16, String) {
        let host = format!("127.0.0.1:{}", self.server.port);
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{}Content-Type: {kind}\r\nContent-Length: {}\r\n\r\n",
            self.cookie(),
            body.len()
        );
        self.raw(&head, body)
    }

    fn ask(&self, request: &Request) -> serde_json::Value {
        let (status, body) = self.post(
            "/api",
            "application/json",
            &serde_json::to_vec(request).unwrap(),
        );
        assert_eq!(status, 200, "{body}");
        serde_json::from_str(&body).unwrap()
    }

    fn finish(self) {
        self.engine.close();
        drop(self.runtime);
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn a_stranger_without_the_cookie_gets_nothing() {
    let h = Harness::start("stranger");
    assert_eq!(h.get("/", "").0, 403);
    assert_eq!(h.get("/index.html", "").0, 403);
    assert_eq!(h.get("/events", "").0, 403);
    let (status, _) = h.post("/api", "application/json", b"\"Everything\"");
    assert_eq!(status, 200, "the post helper sends the cookie");
    // The same, without it.
    let host = format!("127.0.0.1:{}", h.server.port);
    let (status, _) = h.raw(&format!("POST /api HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: 12\r\nConnection: close\r\n\r\n"), b"\"Everything\"");
    assert_eq!(status, 403);
    // A wrong key hands out nothing.
    assert_eq!(h.get("/?key=wrong", "").0, 403);
    // The right key hands out the cookie, and with it the page comes.
    let (status, _) = h.get(&format!("/?key={KEY}"), "");
    assert_eq!(status, 303);
    // The key works on any page of ours, and goes on to that page. A path that looks like another site stays here.
    let host = format!("127.0.0.1:{}", h.server.port);
    let head = format!(
        "GET //evil.example/x?key={KEY} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    );
    let (status, _) = h.raw(&head, b"");
    assert_eq!(status, 303);
    assert_eq!(h.get(&format!("/simple/?key={KEY}"), "").0, 303);
    let (status, body) = h.get("/", &h.cookie());
    assert_eq!((status, body.as_str()), (200, "<html>the page</html>"));
    h.finish();
}

#[test]
fn another_web_page_is_refused_even_with_the_cookie() {
    let h = Harness::start("origin");
    let cookie = h.cookie();
    assert_eq!(
        h.get("/", &format!("{cookie}Origin: http://evil.example\r\n"))
            .0,
        403
    );
    assert_eq!(
        h.get("/", &format!("{cookie}Origin: http://127.0.0.1:1\r\n"))
            .0,
        403,
        "another port is another page"
    );
    assert_eq!(
        h.get(
            "/",
            &format!("{cookie}Origin: http://127.0.0.1:{}\r\n", h.server.port)
        )
        .0,
        200
    );
    // A web page of another site that points its own name at this computer ("DNS rebinding").
    let head = format!(
        "GET / HTTP/1.1\r\nHost: evil.example:{}\r\nConnection: close\r\n{cookie}\r\n",
        h.server.port
    );
    assert_eq!(h.raw(&head, b"").0, 403);
    h.finish();
}

#[test]
fn a_path_with_dots_does_not_leave_the_page_folder() {
    let h = Harness::start("dots");
    let cookie = h.cookie();
    for path in [
        "/../secret.txt",
        "/..%2fsecret.txt",
        "/%2e%2e/secret.txt",
        "/a/../../secret.txt",
        "/..\\secret.txt",
        "/C:/Windows/win.ini",
    ] {
        let (status, body) = h.get(path, &cookie);
        assert!(
            !body.contains("not for strangers"),
            "{path} gave the secret"
        );
        assert!(
            status == 404 || status == 400 || status == 403,
            "{path} gave {status}"
        );
    }
    h.finish();
}

#[test]
fn a_page_that_fell_behind_is_told_to_load_everything_again() {
    let h = Harness::start("missed");
    let cookie = h.cookie();
    let host = format!("127.0.0.1:{}", h.server.port);
    let stream = TcpStream::connect(("127.0.0.1", h.server.port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let request = tungstenite::http::Request::builder()
        .uri(format!("ws://{host}/events"))
        .header("Host", &host)
        .header("Cookie", cookie.trim_end().trim_start_matches("Cookie: "))
        .header("Connection", "Upgrade")
        .header("Upgrade", "websocket")
        .header("Sec-WebSocket-Version", "13")
        .header(
            "Sec-WebSocket-Key",
            tungstenite::handshake::client::generate_key(),
        )
        .body(())
        .unwrap();
    let (mut socket, _) = tungstenite::client(request, stream).unwrap();
    let read = |socket: &mut tungstenite::WebSocket<TcpStream>| -> Event {
        loop {
            if let Message::Text(text) = socket.read().unwrap() {
                return serde_json::from_str(text.as_str()).unwrap();
            }
        }
    };
    assert_eq!(
        read(&mut socket),
        Event::Reopened,
        "the first thing a page hears: load everything"
    );
    // Not reading, while a lot happens. The page that does not keep up must not miss a change quietly.
    let big = "x".repeat(200_000);
    std::thread::sleep(Duration::from_millis(300));
    for _ in 0..1500 {
        let _ = h.engine.events().send(Event::Notice {
            text: big.clone(),
            can_undo: false,
        });
    }
    let mut told = false;
    for _ in 0..1600 {
        if read(&mut socket) == Event::Reopened {
            told = true;
            break;
        }
    }
    assert!(
        told,
        "a page that missed events must be told to ask for everything again"
    );
    h.finish();
}

#[test]
fn a_pasted_picture_and_a_dropped_file_end_up_in_the_project() {
    let h = Harness::start("paste");
    let png = base64::engine::general_purpose::STANDARD
        .decode(PNG)
        .unwrap();
    // What the page in a browser does for a pasted picture: upload the bytes, then import the copy.
    let (status, body) = h.post("/upload?name=image.png", "image/png", &png);
    assert_eq!(status, 200, "{body}");
    let path: serde_json::Value = serde_json::from_str(&body).unwrap();
    let path = path["Ok"]
        .as_str()
        .expect("the upload answers with a path")
        .to_string();
    assert!(path.contains("pasted") && std::fs::read(&path).unwrap() == png);
    h.ask(&Request::Import {
        paths: vec![path],
        to: ImportTo::List,
    });
    // What the app does for a file dropped from Explorer: the path itself, read in place.
    let dropped = h.folder.join("dropped.png");
    std::fs::write(&dropped, &png).unwrap();
    h.ask(&Request::Import {
        paths: vec![dropped.to_string_lossy().to_string()],
        to: ImportTo::List,
    });
    let names: Vec<String> = h
        .engine
        .open()
        .desk
        .now()
        .project
        .media
        .iter()
        .map(|m| m.name.clone())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(
        names.iter().any(|n| n.starts_with("image")) && names.iter().any(|n| n == "dropped.png"),
        "{names:?}"
    );
    // Not undoable by accident: one step each.
    assert_eq!(h.engine.open().desk.history().steps.len(), 2);
    let Reply::Done = h.engine.answer(Request::Undo).map(|_| Reply::Done).unwrap() else {
        panic!()
    };
    h.finish();
}

#[test]
fn settings_and_the_log_are_kept_without_words() {
    let h = Harness::start("log");
    h.ask(&Request::Remember {
        name: "split".into(),
        value: "310".into(),
    });
    let said = h.ask(&Request::Recall {
        name: "split".into(),
    });
    assert_eq!(said["Ok"]["Remembered"], "310");
    h.ask(&Request::Log {
        level: "info".into(),
        text: "page ready".into(),
    });
    let log = std::fs::read_to_string(h.engine.log_path()).unwrap();
    assert!(log.contains("page: page ready"));
    h.finish();
}
