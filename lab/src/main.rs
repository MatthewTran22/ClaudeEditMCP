// A video editor that Claude drives through MCP with two tools: "search" looks up what is possible, and "execute"
// runs a small script that does many steps at once. The slow work happens in the background.
mod help;
mod page;
mod project;
mod script;
mod video;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::{Router, routing::get};
use base64::{Engine, engine::general_purpose::STANDARD};
use project::{Clip, Project};
use rmcp::{
    ErrorData, ServerHandler,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    schemars, tool, tool_handler, tool_router,
    transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager},
};
use serde::Deserialize;

/// An export that takes longer than this is stuck.
const LONGEST_EXPORT: std::time::Duration = std::time::Duration::from_secs(1800);

/// The video that is open, and what is happening to it.
#[derive(Default)]
pub struct Desk {
    pub folder: PathBuf,
    pub project: Project,
    /// What is happening now, in plain words. None when idle.
    pub working: Option<String>,
    pub problem: Option<String>,
}

pub type Shared = Arc<Mutex<Desk>>;

#[derive(Clone)]
struct Editor {
    desk: Shared,
    /// Exports wait for each other here
    export_line: Arc<tokio::sync::Mutex<()>>,
    /// Scripts wait for each other here
    script_line: Arc<tokio::sync::Mutex<()>>,
    handle: tokio::runtime::Handle,
    tools: PathBuf,
    library: PathBuf,
}

type Answer = Result<CallToolResult, ErrorData>;

fn say(text: impl Into<String>) -> Answer {
    Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
}

/// Something Claude can fix by calling differently.
fn problem(text: impl Into<String>) -> Answer {
    Ok(CallToolResult::error(vec![ContentBlock::text(text)]))
}

fn failed(e: impl std::fmt::Display) -> ErrorData {
    ErrorData::internal_error(e.to_string(), None)
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SearchArgs {
    /// A command or a subject, like "vertical video"
    query: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExecuteArgs {
    /// JavaScript. End with return.
    code: String,
}

#[tool_router]
impl Editor {
    #[tool(
        description = "Look up the details of a command or option of execute, or how to do something. Not needed for simple jobs.",
        annotations(read_only_hint = true)
    )]
    async fn search(&self, Parameters(a): Parameters<SearchArgs>) -> Answer {
        say(help::search(&a.query))
    }

    #[tool(description = include_str!("execute.txt"), annotations(destructive_hint = true, open_world_hint = false))]
    async fn execute(&self, Parameters(a): Parameters<ExecuteArgs>) -> Answer {
        // One script at a time, so two can never overwrite each other's clips.
        let turn = self.script_line.clone().lock_owned().await;
        let (editor, handle) = (self.clone(), self.handle.clone());
        let result = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            script::run(editor, &a.code, handle)
        });
        match result.await.map_err(failed)? {
            Err(e) => problem(e),
            Ok(done) => {
                let mut content = vec![ContentBlock::text(done.text)];
                for (title, jpeg) in done.pictures {
                    if !title.is_empty() {
                        content.push(ContentBlock::text(title));
                    }
                    content.push(ContentBlock::image(STANDARD.encode(jpeg), "image/jpeg"));
                }
                Ok(CallToolResult::success(content))
            }
        }
    }
}

impl Editor {
    /// The slow first step of a new video, in the background.
    fn start_listening(&self, source: PathBuf, folder: PathBuf) {
        let (desk, tools) = (self.desk.clone(), self.tools.clone());
        self.handle.spawn(async move {
            let result = listen(&desk, &source, &folder, &tools).await;
            if let Ok(mut d) = desk.lock() {
                d.working = None;
                d.problem = result.err().map(|e| format!("Could not finish listening to the video: {e}"));
            }
        });
    }

    /// Exports run one at a time, in the background, so a tool call never waits for one.
    fn start_export(&self, clip: Clip) {
        let (desk, line) = (self.desk.clone(), self.export_line.clone());
        self.handle.spawn(async move {
            let _turn = line.lock().await;
            let same = |c: &Clip| c.name == clip.name && c.pieces == clip.pieces && c.captions == clip.captions && c.shape == clip.shape && c.file.is_none();
            let Ok((project, folder)) = desk.lock().map(|d| (d.project.clone(), d.folder.clone())) else { return };
            if !project.clips.iter().any(same) {
                return; // changed or deleted while waiting
            }
            let safe: String = clip.name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).take(40).collect();
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_millis() % 100_000_000);
            let file = format!("{safe}-{now}.mp4");
            let total = clip.pieces.len();
            let work = video::export(&project, &clip, &folder, &file, |i| {
                if let Ok(mut d) = desk.lock() {
                    d.working = Some(format!("making \"{}\", part {} of {total}", clip.name, i + 1));
                }
            });
            let result = tokio::time::timeout(LONGEST_EXPORT, work).await.unwrap_or_else(|_| Err(std::io::Error::other("it took too long")));
            let Ok(mut d) = desk.lock() else { return };
            d.working = None;
            if d.folder != folder {
                return; // another video was opened meanwhile
            }
            if let Err(e) = result {
                d.problem = Some(format!("Could not make \"{}\": {e}", clip.name));
                return;
            }
            match d.project.clips.iter_mut().find(|c| same(c)) {
                Some(c) => c.file = Some(file),
                None => { let _ = std::fs::remove_file(folder.join(file)); } // changed while it was being made
            }
            if let Err(e) = d.project.save(&folder) {
                d.problem = Some(format!("Could not save: {e}"));
            }
        });
    }
}

#[tool_handler]
impl ServerHandler for Editor {}

fn not_ready(d: &Desk) -> Option<String> {
    if d.project.length == 0.0 {
        return Some("No video is open. Use open_video first.".into());
    }
    if d.project.loudness.is_empty() {
        return Some(d.problem.clone().unwrap_or_else(|| "Still listening to the video. Wait with status({wait: 100}).".into()));
    }
    None
}

/// The slow first step: turn the whole video into words, once.
async fn listen(desk: &Shared, source: &Path, folder: &Path, tools: &Path) -> std::io::Result<()> {
    let wav = video::extract_audio(source, folder).await?;
    if let Ok(mut d) = desk.lock() {
        d.working = Some("listening to every word".into());
    }
    let words = video::hear(&wav, folder, tools).await?;
    let sound = wav.clone();
    let loudness = tokio::task::spawn_blocking(move || video::loudness(&sound)).await.map_err(std::io::Error::other)??;
    std::fs::remove_file(&wav)?;
    let mut d = desk.lock().map_err(|_| std::io::Error::other("the editor is in a bad state"))?;
    d.project.words = words;
    d.project.loudness = loudness;
    d.project.save(folder)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Started from the folder that holds "tools". Videos and clips are kept in "library" next to it.
    let home = std::env::current_dir()?;
    let library = home.join("library");
    std::fs::create_dir_all(&library)?;
    let desk = Shared::default();
    // The lab has no tools of its own, so it borrows the ones from the demo next to it.
    let tools = [home.join("tools"), home.join("../editor/tools")].into_iter().find(|t| t.is_dir()).unwrap_or_default();
    let editor = Editor { desk: desk.clone(), export_line: Default::default(), script_line: Default::default(), handle: tokio::runtime::Handle::current(), tools, library: library.clone() };
    let mcp = StreamableHttpService::new(move || Ok(editor.clone()), LocalSessionManager::default().into(), StreamableHttpServerConfig::default());
    let app = Router::new()
        .route("/", get(page::page))
        .nest_service("/library", tower_http::services::ServeDir::new(library))
        .route_service("/mcp", mcp)
        .with_state(desk);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:4350").await?;
    println!("Editor open on http://localhost:4350");
    axum::serve(listener, app).await?;
    Ok(())
}
