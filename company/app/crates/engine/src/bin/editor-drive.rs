//! Steers a headless Edge on port 4339. One command each time; the browser stays between them.
//!
//! ```text
//! editor-drive start                 starts it, prints its process id
//! editor-drive open <url>            click <x> <y>      drag <x1> <y1> <x2> <y2>      key <Ctrl+Z>
//! editor-drive text [selector]       eval <script>      wait <script> [seconds]       shot <file.png>
//! editor-drive stop                  ends the browser it started, by process id
//! ```

use std::path::PathBuf;

use editor_core::{Refused, refused};
use editor_engine::drive::Browser;

fn state_file() -> PathBuf {
    std::env::temp_dir().join("editor-drive-state.json")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(text) if text.is_empty() => {}
        Ok(text) => println!("{text}"),
        Err(problem) => {
            eprintln!("{}", problem.message);
            std::process::exit(1);
        }
    }
}

fn number(args: &[String], at: usize) -> Result<f64, Refused> {
    args.get(at).and_then(|a| a.parse().ok()).ok_or_else(|| {
        refused(
            "usage",
            "A number is missing. See the top of editor-drive.rs.",
        )
    })
}

fn text(args: &[String], at: usize) -> Result<&str, Refused> {
    args.get(at).map(String::as_str).ok_or_else(|| {
        refused(
            "usage",
            "Something is missing. See the top of editor-drive.rs.",
        )
    })
}

fn run(args: &[String]) -> Result<String, Refused> {
    let command = args.first().map_or("", String::as_str);
    if command == "start" {
        let profile = std::env::temp_dir().join("editor-drive-profile-cli");
        let browser = Browser::start_with_profile(profile.clone(), false)?;
        let saved = serde_json::json!({ "pid": browser.pid, "profile": profile });
        std::fs::write(state_file(), saved.to_string())
            .map_err(|e| refused("drive", e.to_string()))?;
        return Ok(format!("browser {}", browser.pid));
    }
    let saved = std::fs::read_to_string(state_file())
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let saved =
        saved.ok_or_else(|| refused("drive", "No browser was started. Run: editor-drive start"))?;
    let pid = saved["pid"].as_u64().unwrap_or(0) as u32;
    let browser = Browser::attach(pid, PathBuf::from(saved["profile"].as_str().unwrap_or("")));
    if command == "stop" {
        browser.stop();
        let _ = std::fs::remove_file(state_file());
        return Ok(String::new());
    }
    let mut page = browser.page()?;
    match command {
        "open" => page.open(text(args, 1)?).map(|()| String::new()),
        "click" => page
            .click(number(args, 1)?, number(args, 2)?)
            .map(|()| String::new()),
        "drag" => page
            .drag(
                (number(args, 1)?, number(args, 2)?),
                (number(args, 3)?, number(args, 4)?),
            )
            .map(|()| String::new()),
        "key" => page.key(text(args, 1)?).map(|()| String::new()),
        "text" => page.text(args.get(1).map(String::as_str)),
        "eval" => page.eval(text(args, 1)?).map(|v| v.to_string()),
        "wait" => page
            .wait_for(
                text(args, 1)?,
                args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10.0),
            )
            .map(|()| String::new()),
        "shot" => page
            .screenshot(&PathBuf::from(text(args, 1)?))
            .map(|()| String::new()),
        _ => Err(refused(
            "usage",
            "Commands: start open click drag key text eval wait shot stop",
        )),
    }
}
