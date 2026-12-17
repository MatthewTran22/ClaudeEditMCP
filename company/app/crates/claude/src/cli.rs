//! The command line: `editor-do`. The program sends to the running app over a second route of the same
//! address, with a secret from a file that only this person can read. It is another way in, like MCP.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use base64::Engine as _;
use serde_json::{Value, json};

use crate::door::{self, Who};
use crate::{Claude, bridge, store};

pub fn routes(claude: Arc<Claude>, port: u16) -> Router {
    Router::new()
        .route("/do", post(handle))
        .with_state((claude, port))
}

/// Body: `{"tool": "execute" | "search" | "bridge", "input": "..."}`.
async fn handle(
    State((claude, port)): State<(Arc<Claude>, u16)>,
    headers: HeaderMap,
    body: String,
) -> (StatusCode, String) {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
    };
    let host_ok = [format!("127.0.0.1:{port}"), format!("localhost:{port}")]
        .iter()
        .any(|h| h == header("host"));
    // A web page always sends Origin. This is only for programs.
    if !host_ok || headers.contains_key("origin") {
        return reply(
            StatusCode::FORBIDDEN,
            json!({ "ok": false, "text": "Not allowed from here." }),
        );
    }
    if header("authorization") != format!("Bearer {}", claude.secret) {
        return reply(
            StatusCode::UNAUTHORIZED,
            json!({ "ok": false, "text": "Wrong secret. editor-do reads it from endpoint.json in the app's folder." }),
        );
    }
    let Ok(request) = serde_json::from_str::<Value>(&body) else {
        return reply(
            StatusCode::BAD_REQUEST,
            json!({ "ok": false, "text": "Send {tool, input} as JSON." }),
        );
    };
    let input = request["input"].as_str().unwrap_or("").to_string();
    let tool = request["tool"].as_str().unwrap_or("").to_string();
    let done = tokio::task::spawn_blocking(move || -> Value {
        match tool.as_str() {
            "execute" => {
                let answer = door::run_script_as(&claude, &Who::cli(), &input);
                let pictures: Vec<String> = answer
                    .pictures
                    .iter()
                    .map(|p| base64::engine::general_purpose::STANDARD.encode(p))
                    .collect();
                json!({ "ok": !answer.failed(), "text": answer.text, "pictures": pictures })
            }
            "search" => match door::search_as(&claude, &Who::cli(), &input) {
                Ok(text) => json!({ "ok": true, "text": text }),
                Err(problem) => json!({ "ok": false, "text": problem.message }),
            },
            "bridge" => json!({ "ok": true, "text": bridge::set(&claude, &input) }),
            other => json!({ "ok": false, "text": format!("There is no tool {other}.") }),
        }
    })
    .await;
    reply(
        StatusCode::OK,
        done.unwrap_or_else(
            |_| json!({ "ok": false, "text": "The editor stopped in the middle." }),
        ),
    )
}

fn reply(status: StatusCode, value: Value) -> (StatusCode, String) {
    (status, value.to_string())
}

// ---- The program ----

const HELP: &str = "editor-do run <script.js | ->     run a script on the open project
editor-do search <words>           look up how to do something
editor-do bridge on <address>      connect to the bridge (off unless you do this)
editor-do bridge off | status
Setting: --home <folder>, or EDITOR_HOME. The app writes claude/endpoint.json there.";

/// For the program `editor-do`. Gives the exit code.
pub fn main() -> i32 {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let home = match args.iter().position(|a| a == "--home") {
        Some(at) if at + 1 < args.len() => {
            let home = args.remove(at + 1);
            args.remove(at);
            Some(PathBuf::from(home))
        }
        _ => None,
    };
    let (tool, input) = match args.first().map(String::as_str) {
        Some("run") => {
            let source = args.get(1).map(String::as_str).unwrap_or("-");
            let text = if source == "-" {
                read_all(std::io::stdin())
            } else {
                std::fs::read_to_string(source).map_err(|e| format!("Cannot read {source}: {e}"))
            };
            match text {
                Ok(text) => ("execute", text),
                Err(e) => return fail(&e),
            }
        }
        Some("search") => ("search", args[1..].join(" ")),
        Some("bridge") => ("bridge", args[1..].join(" ")),
        _ => {
            println!("{HELP}");
            return 0;
        }
    };
    match send(home, tool, &input) {
        Ok(answer) => {
            println!("{}", answer["text"].as_str().unwrap_or(""));
            if let Some(n) = answer["pictures"].as_array().filter(|p| !p.is_empty()) {
                println!(
                    "({} pictures were made; this program does not show them)",
                    n.len()
                );
            }
            if answer["ok"] == true { 0 } else { 1 }
        }
        Err(e) => fail(&e),
    }
}

fn fail(text: &str) -> i32 {
    eprintln!("{text}");
    1
}

fn read_all(mut from: impl Read) -> Result<String, String> {
    let mut text = String::new();
    from.read_to_string(&mut text).map_err(|e| e.to_string())?;
    Ok(text)
}

pub(crate) fn send(home: Option<PathBuf>, tool: &str, input: &str) -> Result<Value, String> {
    let home = home
        .or_else(|| std::env::var_os("EDITOR_HOME").map(PathBuf::from))
        .unwrap_or_else(|| std::env::temp_dir().join("editor-dev"));
    let file = home.join("claude").join(store::ENDPOINT);
    let text = std::fs::read_to_string(&file).map_err(|_| {
        format!(
            "The editor is not running (no {}). Start it first.",
            file.display()
        )
    })?;
    let endpoint: store::Endpoint =
        serde_json::from_str(&text).map_err(|e| format!("{} is damaged: {e}", file.display()))?;
    let body = json!({ "tool": tool, "input": input }).to_string();
    let mut stream = TcpStream::connect(("127.0.0.1", endpoint.port))
        .map_err(|_| "editor_closed: the editor is not running. Start it first.".to_string())?;
    // A script may wait for a video for 200 seconds.
    stream
        .set_read_timeout(Some(Duration::from_secs(260)))
        .map_err(|e| e.to_string())?;
    let request = format!(
        "POST /do HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        endpoint.port,
        endpoint.secret,
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .map_err(|e| e.to_string())?;
    let response = String::from_utf8_lossy(&response);
    let json = response.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    serde_json::from_str(json.trim()).map_err(|_| {
        format!(
            "The editor answered something unexpected: {}",
            response.chars().take(200).collect::<String>()
        )
    })
}
