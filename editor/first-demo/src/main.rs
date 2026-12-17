// A video editor that Claude drives. Claude calls the tools, the page shows every change live.
mod page;
mod video;

use std::sync::{Arc, Mutex};

use axum::{Json, Router, extract::State, http::{HeaderMap, StatusCode}, routing::{get, post}};
use base64::{Engine, engine::general_purpose::STANDARD};
use rmcp::{
    ErrorData, ServerHandler,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    schemars, tool, tool_handler, tool_router,
    transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager},
};
use serde::{Deserialize, Serialize};

const FOLDER: &str = "footage";

/// One spoken line in the raw footage.
#[derive(Clone, Serialize, Deserialize)]
pub struct Line { pub start: f64, pub end: f64, pub text: String }

/// One piece of the raw footage that stays in the finished video.
#[derive(Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Clip {
    /// Start time in the raw footage, in seconds
    pub start: f64,
    /// End time in the raw footage, in seconds
    pub end: f64,
    /// Words shown on screen during this clip. Correct any words the speech recognizer got wrong. Empty for none.
    #[serde(default)]
    pub caption: String,
    /// 1.0 is normal, up to 1.5 is closer. Changing it between clips hides the jump of a cut.
    #[serde(default = "normal_zoom")]
    pub zoom: f64,
}
fn normal_zoom() -> f64 { 1.0 }

#[derive(Clone, Default, Serialize)]
pub struct Project {
    length: f64,
    lines: Vec<Line>,
    clips: Vec<Clip>,
    /// What Claude says it did, shown to the person
    note: String,
    /// What the person changed by hand since Claude last looked
    person_changes: Vec<String>,
    version: u32,
    exported: bool,
}

type Shared = Arc<Mutex<Project>>;

#[derive(Clone)]
struct Editor { project: Shared }

#[derive(Deserialize, schemars::JsonSchema)]
struct LookArgs {
    /// Time in the raw footage, in seconds
    at: f64,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct EditArgs {
    /// Every piece to keep, in the order it should play. Anything not listed is cut. Replaces the previous edit.
    clips: Vec<Clip>,
    /// One or two plain sentences telling the person what you cut and why
    note: String,
}

#[tool_router]
impl Editor {
    #[tool(description = "See the raw footage: numbered still frames with their times, every spoken line with exact times, the silent gaps, and the current edit. Call this first, and again whenever the person may have changed something by hand.")]
    async fn watch_footage(&self) -> Result<CallToolResult, ErrorData> {
        let (text, length) = {
            let mut p = self.project.lock().map_err(failed)?;
            let text = describe(&p);
            p.person_changes.clear();
            (text, p.length)
        };
        let sheet = video::contact_sheet(FOLDER, length).await.map_err(failed)?;
        Ok(CallToolResult::success(vec![ContentBlock::text(text), ContentBlock::image(STANDARD.encode(sheet), "image/jpeg")]))
    }

    #[tool(description = "See one frame of the raw footage up close. Use it to check what is in the picture at a moment you are unsure about.")]
    async fn look_closer(&self, Parameters(a): Parameters<LookArgs>) -> Result<CallToolResult, ErrorData> {
        let length = self.project.lock().map_err(failed)?.length;
        if !(0.0..length).contains(&a.at) {
            return Ok(problem(format!("The footage runs from 0 to {length:.1} seconds.")));
        }
        let frame = video::frame(FOLDER, a.at).await.map_err(failed)?;
        Ok(CallToolResult::success(vec![ContentBlock::image(STANDARD.encode(frame), "image/jpeg")]))
    }

    #[tool(description = "Set the edit. The person sees it at once in the editor and can play it. The raw footage is never changed, so this is always safe and can be redone.")]
    async fn edit_video(&self, Parameters(a): Parameters<EditArgs>) -> Result<CallToolResult, ErrorData> {
        let mut p = self.project.lock().map_err(failed)?;
        if a.clips.is_empty() { return Ok(problem("Keep at least one clip.".into())); }
        for (i, c) in a.clips.iter().enumerate() {
            let fits = c.start >= 0.0 && c.end <= p.length + 0.05 && c.end - c.start >= 0.2;
            if !fits { return Ok(problem(format!("Clip {} ({:.2} to {:.2}) is too short or outside the footage, which is {:.2} seconds long.", i + 1, c.start, c.end, p.length))); }
            if !(1.0..=1.5).contains(&c.zoom) { return Ok(problem(format!("Clip {}: zoom must be between 1.0 and 1.5.", i + 1))); }
        }
        p.clips = a.clips;
        p.note = a.note;
        p.person_changes.clear();
        p.exported = false;
        p.version += 1;
        let kept: f64 = p.clips.iter().map(|c| c.end - c.start).sum();
        let mut text = format!("Edit is live. {:.1} seconds of footage became {kept:.1}.", p.length);
        for l in cut_in_half(&p) { text += &format!("\nWarning: a cut lands in the middle of the line at {:.2}-{:.2}: \"{}\"", l.start, l.end, l.text); }
        Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
    }

    #[tool(description = "Make the finished video file from the current edit. Takes a few seconds. Only do this once the person is happy with the edit.")]
    async fn export_video(&self) -> Result<CallToolResult, ErrorData> {
        let clips = self.project.lock().map_err(failed)?.clips.clone();
        if clips.is_empty() { return Ok(problem("There is no edit yet. Use edit_video first.".into())); }
        let seconds = video::export(FOLDER, &clips).await.map_err(failed)?;
        let mut p = self.project.lock().map_err(failed)?;
        p.exported = true;
        p.version += 1;
        Ok(CallToolResult::success(vec![ContentBlock::text(format!("Done: finished.mp4, {seconds:.1} seconds long. The person can download it in the editor."))]))
    }
}

#[tool_handler]
impl ServerHandler for Editor {}

fn failed(e: impl std::fmt::Display) -> ErrorData { ErrorData::internal_error(e.to_string(), None) }
fn problem(text: String) -> CallToolResult { CallToolResult::error(vec![ContentBlock::text(text)]) }

fn overlap(l: &Line, c: &Clip) -> f64 { (l.end.min(c.end) - l.start.max(c.start)).max(0.0) }

fn cut_in_half(p: &Project) -> Vec<&Line> {
    p.lines.iter().filter(|l| {
        let kept: f64 = p.clips.iter().map(|c| overlap(l, c)).sum();
        let part = kept / (l.end - l.start);
        part > 0.1 && part < 0.9
    }).collect()
}

/// The footage written out so an AI can follow it.
fn describe(p: &Project) -> String {
    let mut t = format!("Raw footage: {:.2} seconds.\nSpoken lines, from a speech recognizer that makes mistakes:\n", p.length);
    let mut last = 0.0;
    for l in &p.lines {
        if l.start - last > 0.6 { t += &format!("  (silent for {:.1}s)\n", l.start - last); }
        t += &format!("{:.2}-{:.2} {}\n", l.start, l.end, l.text);
        last = l.end;
    }
    if p.clips.is_empty() { t += "\nNo edit yet: everything is still in.\n"; } else {
        t += "\nCurrent edit:\n";
        for c in &p.clips { t += &format!("{:.2}-{:.2} zoom {:.2} \"{}\"\n", c.start, c.end, c.zoom, c.caption); }
    }
    if !p.person_changes.is_empty() { t += &format!("\nThe person changed this by hand, so respect it:\n{}\n", p.person_changes.join("\n")); }
    t
}

async fn state(State(project): State<Shared>) -> Result<Json<Project>, StatusCode> {
    project.lock().map(|p| Json(p.clone())).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

#[derive(Deserialize)]
struct Toggle { line: usize }

/// The person clicked a line in the transcript: put it back, or take it out.
async fn toggle(State(project): State<Shared>, headers: HeaderMap, Json(t): Json<Toggle>) -> StatusCode {
    let origin = headers.get("origin").and_then(|o| o.to_str().ok()).unwrap_or("");
    if origin != "http://localhost:4318" && origin != "http://127.0.0.1:4318" { return StatusCode::FORBIDDEN; }
    let Ok(mut p) = project.lock() else { return StatusCode::INTERNAL_SERVER_ERROR };
    let Some(line) = p.lines.get(t.line).cloned() else { return StatusCode::BAD_REQUEST };
    let before = p.clips.len();
    // Take the line out of every clip that holds it, keeping what is on either side.
    let mut clips = Vec::new();
    let mut was_in = false;
    for c in &p.clips {
        if overlap(&line, c) < 0.5 * (line.end - line.start) { clips.push(c.clone()); continue; }
        was_in = true;
        let nothing_else = !p.lines.iter().enumerate().any(|(i, l)| i != t.line && overlap(l, c) > 0.1);
        if nothing_else { continue; }
        if line.start - c.start > 0.3 { clips.push(Clip { end: line.start - 0.05, caption: String::new(), ..c.clone() }); }
        if c.end - line.end > 0.3 { clips.push(Clip { start: line.end + 0.05, caption: String::new(), ..c.clone() }); }
    }
    if was_in && clips.is_empty() { return StatusCode::CONFLICT; } // never leave an empty video
    if !was_in {
        let clip = Clip { start: (line.start - 0.1).max(0.0), end: (line.end + 0.15).min(p.length), caption: line.text.clone(), zoom: 1.0 };
        let at = clips.iter().position(|c| c.start > clip.start).unwrap_or(before);
        clips.insert(at, clip);
    }
    p.clips = clips;
    let what = if was_in { "took out" } else { "put back" };
    p.person_changes.push(format!("{what} the line at {:.2}: \"{}\"", line.start, line.text));
    p.exported = false;
    p.version += 1;
    StatusCode::NO_CONTENT
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let lines: Vec<Line> = serde_json::from_str(&std::fs::read_to_string(format!("{FOLDER}/transcript.json"))?)?;
    let length = video::length(&format!("{FOLDER}/raw.mp4")).await?;
    let project: Shared = Arc::new(Mutex::new(Project { length, lines, ..Default::default() }));

    let editor = Editor { project: project.clone() };
    let mcp = StreamableHttpService::new(move || Ok(editor.clone()), LocalSessionManager::default().into(), StreamableHttpServerConfig::default());
    let app = Router::new()
        .route("/", get(page::page))
        .route("/state", get(state))
        .route("/toggle", post(toggle))
        .route_service("/raw.mp4", tower_http::services::ServeFile::new(format!("{FOLDER}/raw.mp4")))
        .route_service("/finished.mp4", tower_http::services::ServeFile::new(format!("{FOLDER}/finished.mp4")))
        .route_service("/mcp", mcp)
        .with_state(project);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:4318").await?;
    println!("Editor open on http://localhost:4318");
    axum::serve(listener, app).await?;
    Ok(())
}
