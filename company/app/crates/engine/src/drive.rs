//! A test browser that a program can steer: headless Edge with a profile of its own, spoken to through
//! the DevTools protocol on port 4339. Tests and the `editor-drive` command use it, because the browse
//! tool does not start on this computer.
//!
//! Only one at a time: the port is the same for everybody. It closes the browser it opened, by its
//! process id, and never any other.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use base64::Engine as _;
use editor_core::{Refused, refused};
use serde_json::{Value, json};
use tungstenite::{Message, WebSocket};

/// The port for steering a test browser.
pub const PORT: u16 = 4339;

fn problem(text: impl std::fmt::Display) -> Refused {
    refused("drive", text.to_string())
}

/// Where Edge lives. `EDITOR_BROWSER` wins.
pub fn find_edge() -> Result<PathBuf, Refused> {
    if let Some(path) = std::env::var_os("EDITOR_BROWSER") {
        return Ok(path.into());
    }
    let places = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ];
    places
        .iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
        .ok_or_else(|| problem("Edge was not found. Set EDITOR_BROWSER to a browser program."))
}

/// A browser that this program started.
pub struct Browser {
    pub pid: u32,
    profile: PathBuf,
    /// Only for the one that `start` made; the command line program leaves it running.
    child: Option<Child>,
}

impl Browser {
    /// Start a headless Edge with a new, empty profile, and wait until it listens.
    pub fn start() -> Result<Browser, Refused> {
        let profile =
            std::env::temp_dir().join(format!("editor-drive-profile-{}", std::process::id()));
        Browser::start_with_profile(profile, true)
    }

    pub fn start_with_profile(profile: PathBuf, keep_child: bool) -> Result<Browser, Refused> {
        if TcpStream::connect_timeout(&address(), Duration::from_millis(300)).is_ok() {
            return Err(problem(format!(
                "Port {PORT} is already in use: another test browser is running. Wait for it, or stop it with its own process id."
            )));
        }
        let child = Command::new(find_edge()?)
            .args([
                "--headless=new",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                // Nothing a test opens may ever make a sound.
                "--mute-audio",
                "--window-size=1440,900",
            ])
            .arg(format!("--remote-debugging-port={PORT}"))
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| problem(format!("Can't start Edge: {e}")))?;
        let browser = Browser {
            pid: child.id(),
            profile,
            child: keep_child.then_some(child),
        };
        let until = Instant::now() + Duration::from_secs(20);
        while http_get("/json/version").is_err() {
            if Instant::now() > until {
                browser.stop();
                return Err(problem("Edge did not start listening in 20 seconds."));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(browser)
    }

    /// A browser started earlier by `editor-drive start`.
    pub fn attach(pid: u32, profile: PathBuf) -> Browser {
        Browser {
            pid,
            profile,
            child: None,
        }
    }

    pub fn profile(&self) -> &Path {
        &self.profile
    }

    /// The first tab.
    pub fn page(&self) -> Result<Page, Refused> {
        let list: Value = serde_json::from_str(&http_get("/json/list")?).map_err(problem)?;
        let target = list
            .as_array()
            .and_then(|all| all.iter().find(|t| t["type"] == "page"))
            .ok_or_else(|| problem("The browser has no tab."))?;
        let url = target["webSocketDebuggerUrl"]
            .as_str()
            .ok_or_else(|| problem("The tab can not be steered."))?;
        let stream =
            TcpStream::connect_timeout(&address(), Duration::from_secs(5)).map_err(problem)?;
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .map_err(problem)?;
        let (socket, _) = tungstenite::client(url, stream).map_err(problem)?;
        let mut page = Page { socket, next: 1 };
        page.call("Page.enable", json!({}))?;
        Ok(page)
    }

    /// Close it and everything it started, by process id: the founder has browsers of their own.
    pub fn stop(mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        // Edge starts helpers of its own. This ends the tree under this one id, nothing else.
        let _ = Command::new("taskkill")
            .args(["/PID", &self.pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        // The profile can stay locked for a moment while the helpers end.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.profile).is_ok() || !self.profile.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

fn address() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], PORT))
}

/// A plain GET to the browser's own address. It does not close the connection after its answer, so the
/// length in the header says when the body is complete.
fn http_get(path: &str) -> Result<String, Refused> {
    let mut stream =
        TcpStream::connect_timeout(&address(), Duration::from_millis(500)).map_err(problem)?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(problem)?;
    let ask = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nConnection: close\r\n\r\n");
    stream.write_all(ask.as_bytes()).map_err(problem)?;
    let mut all = Vec::new();
    let mut part = [0u8; 4096];
    loop {
        let read = stream.read(&mut part).map_err(problem)?;
        all.extend_from_slice(&part[..read]);
        let text = String::from_utf8_lossy(&all).to_string();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let wanted = head.lines().find_map(|l| {
                l.to_lowercase()
                    .strip_prefix("content-length:")
                    .and_then(|n| n.trim().parse::<usize>().ok())
            });
            if read == 0 || wanted.is_some_and(|n| body.len() >= n) {
                return Ok(body.to_string());
            }
        } else if read == 0 {
            return Err(problem("The browser answered nonsense."));
        }
    }
}

/// One tab.
pub struct Page {
    socket: WebSocket<TcpStream>,
    next: u64,
}

impl Page {
    /// Send one command and wait for its answer. Events that come meanwhile are dropped.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, Refused> {
        let id = self.next;
        self.next += 1;
        self.socket
            .send(Message::text(
                json!({ "id": id, "method": method, "params": params }).to_string(),
            ))
            .map_err(problem)?;
        loop {
            let Message::Text(text) = self.socket.read().map_err(problem)? else {
                continue;
            };
            let answer: Value = serde_json::from_str(text.as_str()).map_err(problem)?;
            if answer["id"] != id {
                continue;
            }
            if let Some(error) = answer.get("error") {
                return Err(problem(format!(
                    "{method}: {}",
                    error["message"].as_str().unwrap_or("failed")
                )));
            }
            return Ok(answer["result"].clone());
        }
    }

    pub fn open(&mut self, url: &str) -> Result<(), Refused> {
        self.call("Page.navigate", json!({ "url": url }))?;
        self.wait_for("document.readyState === 'complete'", 30.0)
    }

    /// Run a line of script in the page and give what it returns, as JSON.
    pub fn eval(&mut self, script: &str) -> Result<Value, Refused> {
        let answer = self.call(
            "Runtime.evaluate",
            json!({ "expression": script, "returnByValue": true, "awaitPromise": true }),
        )?;
        if let Some(wrong) = answer.get("exceptionDetails") {
            let text = wrong["exception"]["description"]
                .as_str()
                .or(wrong["text"].as_str())
                .unwrap_or("script failed");
            return Err(problem(format!("The script failed: {text}")));
        }
        Ok(answer["result"]["value"].clone())
    }

    /// Wait until a line of script gives something true.
    pub fn wait_for(&mut self, script: &str, seconds: f64) -> Result<(), Refused> {
        let until = Instant::now() + Duration::from_secs_f64(seconds);
        loop {
            if self.eval(script).is_ok_and(|v| {
                v.as_bool().unwrap_or(false) || (v.is_number() && v.as_f64() != Some(0.0))
            }) {
                return Ok(());
            }
            if Instant::now() > until {
                return Err(problem(format!("Gave up waiting for: {script}")));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The text of the first thing that fits the selector, or of the whole page.
    pub fn text(&mut self, selector: Option<&str>) -> Result<String, Refused> {
        let selector = serde_json::to_string(selector.unwrap_or("body")).map_err(problem)?;
        let found = self.eval(&format!(
            "(document.querySelector({selector}) || {{}}).innerText ?? null"
        ))?;
        found
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| problem(format!("Nothing fits {selector}.")))
    }

    fn mouse(&mut self, kind: &str, x: f64, y: f64, buttons: u32) -> Result<(), Refused> {
        let button = if buttons == 0 && kind != "mouseReleased" && kind != "mousePressed" {
            "none"
        } else {
            "left"
        };
        let params = json!({ "type": kind, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": 1 });
        self.call("Input.dispatchMouseEvent", params).map(|_| ())
    }

    pub fn click(&mut self, x: f64, y: f64) -> Result<(), Refused> {
        self.mouse("mouseMoved", x, y, 0)?;
        self.mouse("mousePressed", x, y, 1)?;
        self.mouse("mouseReleased", x, y, 0)
    }

    /// Press at one place, move in steps, let go at the other.
    pub fn drag(&mut self, from: (f64, f64), to: (f64, f64)) -> Result<(), Refused> {
        self.mouse("mouseMoved", from.0, from.1, 0)?;
        self.mouse("mousePressed", from.0, from.1, 1)?;
        let steps = 12;
        for step in 1..=steps {
            let part = f64::from(step) / f64::from(steps);
            self.mouse(
                "mouseMoved",
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
                1,
            )?;
        }
        self.mouse("mouseReleased", to.0, to.1, 0)
    }

    /// "Delete", "Escape", "Ctrl+Z", "Ctrl+Shift+Z", "a".
    pub fn key(&mut self, chord: &str) -> Result<(), Refused> {
        let mut parts: Vec<&str> = chord.split('+').collect();
        let name = parts.pop().filter(|n| !n.is_empty()).unwrap_or("+");
        let modifiers = parts.iter().fold(0, |all, m| {
            all | match m.to_lowercase().as_str() {
                "alt" => 1,
                "ctrl" | "control" => 2,
                "meta" | "cmd" => 4,
                "shift" => 8,
                _ => 0,
            }
        });
        let (code, key) = match name {
            "Enter" => (13, "Enter".to_string()),
            "Escape" | "Esc" => (27, "Escape".into()),
            "Delete" => (46, "Delete".into()),
            "Backspace" => (8, "Backspace".into()),
            "Tab" => (9, "Tab".into()),
            "Space" => (32, " ".into()),
            "Left" | "ArrowLeft" => (37, "ArrowLeft".into()),
            "Up" | "ArrowUp" => (38, "ArrowUp".into()),
            "Right" | "ArrowRight" => (39, "ArrowRight".into()),
            "Down" | "ArrowDown" => (40, "ArrowDown".into()),
            single if single.chars().count() == 1 => (
                single
                    .to_ascii_uppercase()
                    .bytes()
                    .next()
                    .map_or(0, i32::from),
                single.to_string(),
            ),
            other => return Err(problem(format!("Don't know the key {other}."))),
        };
        // Typed text only without Ctrl or Alt; shortcuts must not type a letter.
        let types = key.chars().count() == 1 && modifiers & 3 == 0;
        let mut event =
            json!({ "key": key, "windowsVirtualKeyCode": code, "modifiers": modifiers });
        if types {
            event["text"] = json!(key);
        }
        event["type"] = json!(if types { "keyDown" } else { "rawKeyDown" });
        self.call("Input.dispatchKeyEvent", event.clone())?;
        event["type"] = json!("keyUp");
        self.call("Input.dispatchKeyEvent", event).map(|_| ())
    }

    pub fn screenshot(&mut self, to: &Path) -> Result<(), Refused> {
        let shot = self.call("Page.captureScreenshot", json!({ "format": "png" }))?;
        let data = shot["data"]
            .as_str()
            .ok_or_else(|| problem("No picture came."))?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(problem)?;
        std::fs::write(to, bytes).map_err(problem)
    }
}
