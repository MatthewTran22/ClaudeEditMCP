// A video editor that Claude drives through MCP. Built for long videos: Claude reads the words first, which is
// cheap, looks at a few small pictures when it needs to, and the slow work happens in the background.
mod page;
mod project;
mod video;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::{Router, routing::get};
use base64::{Engine, engine::general_purpose::STANDARD};
use project::{Clip, Piece, Project, Shape, clock, plain, seconds};
use rmcp::{
    ErrorData, ServerHandler,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    schemars, tool, tool_handler, tool_router,
    transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager},
};
use serde::Deserialize;

/// How much of the video Claude may read in one go, in seconds.
const MOST_READ: f64 = 30.0 * 60.0;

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
struct OpenArgs {
    /// Full path of the video file on this computer
    path: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Span {
    /// Start time in the original video, like "1:02:03" or "3723.5"
    start: String,
    /// End time in the original video
    end: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SearchArgs {
    /// Words to find, as they would be spoken
    words: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct LookArgs {
    /// Up to 8 times in the original video, like "1:02:03"
    times: Vec<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ClipArgs {
    /// Short title for the clip. Using the name of an existing clip replaces it.
    name: String,
    /// Where the clip starts in the original video. It starts on the first whole word from here.
    start: String,
    /// Where the clip ends. It ends after the last whole word before this.
    end: String,
    /// The first few words to be heard, exactly as read_words shows them. The clip starts right on them, so "start" only has to be roughly right.
    #[serde(default)]
    first_words: Option<String>,
    /// The last few words to be heard, exactly as read_words shows them. The clip ends right after them.
    #[serde(default)]
    last_words: Option<String>,
    /// One sentence for the person: why this moment is worth a clip
    why: String,
    /// Parts inside the clip to leave out, such as rambling or a side topic
    #[serde(default)]
    leave_out: Vec<Span>,
    /// Shorten pauses longer than this many seconds. 0.8 feels snappy. Leave it out to keep the natural timing, which is better for jokes.
    #[serde(default)]
    longest_pause: Option<f64>,
    /// Add captions. Not if the video already has the words on screen: check with look first.
    #[serde(default)]
    captions: bool,
    /// TikTok and Shorts want a tall picture. Use tall_fit if there are words or anything important near the sides.
    #[serde(default)]
    shape: Shape,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct NameArgs {
    /// Name of the clip
    name: String,
}

#[tool_router]
impl Editor {
    #[tool(description = "Open a video file so it can be edited. Any length works. The first time, it listens to the whole video, which takes a few minutes for a long one; call status to see when it is ready.")]
    async fn open_video(&self, Parameters(a): Parameters<OpenArgs>) -> Answer {
        let source = PathBuf::from(a.path.trim().trim_matches('"'));
        if !source.is_file() {
            return problem(format!("There is no file at {}", source.display()));
        }
        let Ok(length) = video::length(&source).await else { return problem("That file is not a video I can read.") };
        let size = std::fs::metadata(&source).map_err(failed)?.len();
        let stem = source.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let short: String = stem.chars().filter(|c| c.is_alphanumeric()).take(24).collect();
        let folder = self.library.join(format!("{short}-{size}"));
        std::fs::create_dir_all(&folder).map_err(failed)?;

        let saved = Project::load(&folder);
        {
            let mut d = self.desk.lock().map_err(failed)?;
            if d.working.is_some() {
                return problem("Still busy with something else. Call status.");
            }
            if let Some(saved) = saved {
                *d = Desk { folder, project: Project { source, ..saved }, ..Default::default() };
                return say(format!("Opened. {}", summary(&d)));
            }
            let project = Project { source: source.clone(), length, ..Default::default() };
            *d = Desk { folder: folder.clone(), project, working: Some("getting the sound out".into()), problem: None };
        }
        let (desk, tools) = (self.desk.clone(), self.tools.clone());
        tokio::spawn(async move {
            let result = listen(&desk, &source, &folder, &tools).await;
            if let Ok(mut d) = desk.lock() {
                d.working = None;
                d.problem = result.err().map(|e| format!("Could not finish listening to the video: {e}"));
            }
        });
        say(format!("Opened a video of {}. Listening to it now. Call status in a minute.", clock(length)))
    }

    #[tool(description = "See what is open, what is still being worked on, and the clips so far.")]
    async fn status(&self) -> Answer {
        let d = self.desk.lock().map_err(failed)?;
        say(summary(&d))
    }

    #[tool(description = "Read what is said between two times, at most 30 minutes per call. Lines start with their time. (loud) marks a sudden jump in sound, often a laugh, a shout or music. To find the best moments in a long video, read all of it in order this way: it is cheap. Speech to text makes mistakes, so trust the sense over odd words.")]
    async fn read_words(&self, Parameters(a): Parameters<Span>) -> Answer {
        let d = self.desk.lock().map_err(failed)?;
        if let Some(wait) = not_ready(&d) {
            return problem(wait);
        }
        let end_of_video = d.project.length;
        let (Some(from), Some(to)) = (seconds(&a.start), seconds(&a.end)) else { return problem("Write times like 1:02:03.") };
        if from >= end_of_video || to <= from {
            return problem(format!("The video runs from 0:00:00 to {}.", clock(end_of_video)));
        }
        let stop = to.min(from + MOST_READ).min(end_of_video);
        let mut text = d.project.transcript(from, stop);
        if text.is_empty() {
            text = "Nobody talks in this part.".into();
        }
        if stop < end_of_video {
            text += &format!("\n\nRead up to {}. The video ends at {}.", clock(stop), clock(end_of_video));
        } else {
            text += "\n\nThat is the end of the video.";
        }
        say(text)
    }

    #[tool(description = "Find every time some words are said. Good for callbacks and for finding something the person remembers.")]
    async fn search_words(&self, Parameters(a): Parameters<SearchArgs>) -> Answer {
        let d = self.desk.lock().map_err(failed)?;
        if let Some(wait) = not_ready(&d) {
            return problem(wait);
        }
        let wanted: Vec<String> = a.words.split_whitespace().map(plain).filter(|w| !w.is_empty()).collect();
        if wanted.is_empty() {
            return problem("Give at least one word.");
        }
        let said: Vec<String> = d.project.words.iter().map(|w| plain(&w.text)).collect();
        let matches = said.windows(wanted.len()).enumerate().filter(|(_, w)| *w == wanted.as_slice());
        let hits: Vec<f64> = matches.map(|(i, _)| d.project.words[i].start).collect();
        let mut text = format!("Said {} times.", hits.len());
        for t in hits.iter().take(25) {
            let near: Vec<&str> = d.project.words_between(t - 4.0, t + 6.0).iter().map(|w| w.text.as_str()).collect();
            text += &format!("\n[{}] ...{}...", clock(*t), near.join(" "));
        }
        if hits.len() > 25 {
            text += "\nOnly the first 25 are shown.";
        }
        say(text)
    }

    #[tool(description = "See small still pictures of up to 8 moments, on one sheet. Read first, and only look when the picture matters.")]
    async fn look(&self, Parameters(a): Parameters<LookArgs>) -> Answer {
        let (source, length) = {
            let d = self.desk.lock().map_err(failed)?;
            (d.project.source.clone(), d.project.length)
        };
        let times: Vec<f64> = a.times.iter().filter_map(|t| seconds(t)).filter(|t| *t < length - 0.1).collect();
        if times.is_empty() || times.len() != a.times.len() || times.len() > 8 {
            return problem(format!("Give 1 to 8 times between 0:00:00 and {}.", clock(length)));
        }
        picture(video::sheet(&source, &times, 320).await.map_err(failed)?, "")
    }

    #[tool(description = "Make a clip, or change one by using the same name. Cuts land between words by themselves. Returns exactly what will be heard, so check that the first line makes sense to a stranger and the ending lands. It also starts making the video file in the background. The original video is never changed.")]
    async fn make_clip(&self, Parameters(a): Parameters<ClipArgs>) -> Answer {
        let name = a.name.trim().to_string();
        if name.is_empty() || name.len() > 100 {
            return problem("Give the clip a short name.");
        }
        if a.longest_pause.is_some_and(|p| !(0.2..=30.0).contains(&p)) {
            return problem("longest_pause must be between 0.2 and 30 seconds.");
        }
        let (Some(mut from), Some(mut to)) = (seconds(&a.start), seconds(&a.end)) else { return problem("Write times like 1:02:03.") };
        let mut leave_out = Vec::new();
        for s in &a.leave_out {
            match (seconds(&s.start), seconds(&s.end)) {
                (Some(start), Some(end)) if end > start => leave_out.push(Piece { start, end }),
                _ => return problem(format!("Cannot leave out {} to {}: the end must come after the start.", s.start, s.end)),
            }
        }
        let (clip, text) = {
            let mut d = self.desk.lock().map_err(failed)?;
            if let Some(wait) = not_ready(&d) {
                return problem(wait);
            }
            if let Some(words) = &a.first_words {
                let Some(found) = d.project.find_phrase(words, from) else { return problem(format!("\"{words}\" is not said within a minute of {}. Copy the words from read_words.", clock(from))) };
                from = found.0;
            }
            if let Some(words) = &a.last_words {
                let Some(found) = d.project.find_phrase(words, to) else { return problem(format!("\"{words}\" is not said within a minute of {}. Copy the words from read_words.", clock(to))) };
                to = found.1;
            }
            let to = to.min(d.project.length);
            if to - from < 1.0 {
                return problem(format!("A clip needs at least a second, inside 0:00:00 to {}.", clock(d.project.length)));
            }
            let pieces = d.project.pieces(from, to, &leave_out, a.longest_pause);
            if pieces.is_empty() {
                return problem("Nothing is left after leaving those parts out.");
            }
            let clip = Clip { name: name.clone(), why: a.why, pieces, captions: a.captions, shape: a.shape, file: None };
            let spoken = d.project.spoken(&clip);
            let words: Vec<&str> = spoken.split(' ').collect();
            // A very long clip is not read back in full, to save tokens.
            let heard = if words.len() > 500 {
                format!("{} ... {}", words[..150].join(" "), words[words.len() - 150..].join(" "))
            } else {
                spoken.clone()
            };
            let text = format!("\"{name}\" is {:.0} seconds long with {} cuts. What is heard:\n{heard}", clip.length(), clip.pieces.len() - 1);
            let old = d.project.clips.iter().position(|c| c.name == name).map(|at| d.project.clips.remove(at));
            if let Some(file) = old.and_then(|c| c.file) {
                let _ = std::fs::remove_file(d.folder.join(file)); // may be open in a player, which is fine
            }
            d.project.clips.push(clip.clone());
            d.project.save(&d.folder).map_err(failed)?;
            (clip, text)
        };
        self.start_export(clip);
        say(text)
    }

    #[tool(description = "See 4 small pictures from a finished clip: the start, two moments in between, and the end. Once per clip at most, when captions, cropping or the first picture matter.")]
    async fn check_clip(&self, Parameters(a): Parameters<NameArgs>) -> Answer {
        let found = {
            let d = self.desk.lock().map_err(failed)?;
            d.project.clips.iter().find(|c| c.name == a.name).map(|c| (c.file.clone(), c.length(), d.folder.clone()))
        };
        let Some((file, length, folder)) = found else { return problem("There is no clip with that name. Call status to see the names.") };
        let Some(file) = file else { return problem("That clip is still being made. Try again in a few seconds.") };
        let times = [0.1, length * 0.33, length * 0.66, (length - 0.4).max(0.2)];
        picture(video::sheet(&folder.join(file), &times, 320).await.map_err(failed)?, "Times here are inside the clip.")
    }

    #[tool(description = "Delete a clip. The original video is not touched.")]
    async fn delete_clip(&self, Parameters(a): Parameters<NameArgs>) -> Answer {
        let mut d = self.desk.lock().map_err(failed)?;
        let Some(at) = d.project.clips.iter().position(|c| c.name == a.name) else { return problem("There is no clip with that name.") };
        let gone = d.project.clips.remove(at);
        if let Some(file) = gone.file {
            let _ = std::fs::remove_file(d.folder.join(file));
        }
        d.project.save(&d.folder).map_err(failed)?;
        say("Deleted.")
    }
}

impl Editor {
    /// Exports run one at a time, in the background, so a tool call never waits for one.
    fn start_export(&self, clip: Clip) {
        let (desk, line) = (self.desk.clone(), self.export_line.clone());
        tokio::spawn(async move {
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
            let result = video::export(&project, &clip, &folder, &file, |i| {
                if let Ok(mut d) = desk.lock() {
                    d.working = Some(format!("making \"{}\", part {} of {total}", clip.name, i + 1));
                }
            })
            .await;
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

fn picture(jpeg: Vec<u8>, note: &str) -> Answer {
    let mut content = vec![ContentBlock::image(STANDARD.encode(jpeg), "image/jpeg")];
    if !note.is_empty() {
        content.push(ContentBlock::text(note));
    }
    Ok(CallToolResult::success(content))
}

fn not_ready(d: &Desk) -> Option<String> {
    if d.project.length == 0.0 {
        return Some("No video is open. Use open_video first.".into());
    }
    if d.project.loudness.is_empty() {
        return Some(d.problem.clone().unwrap_or_else(|| "Still listening to the video. Call status.".into()));
    }
    None
}

fn summary(d: &Desk) -> String {
    if d.project.length == 0.0 {
        return "No video is open.".into();
    }
    let name = d.project.source.file_name().unwrap_or_default().to_string_lossy();
    let mut t = format!("Video: {name}, {} long, {} words.", clock(d.project.length), d.project.words.len());
    match (&d.working, &d.problem) {
        (Some(w), _) => t += &format!("\nNow: {w}."),
        (None, Some(p)) => t += &format!("\nProblem: {p}"),
        (None, None) => t += "\nReady.",
    }
    for c in &d.project.clips {
        let state = c.file.as_ref().map_or("not made yet".into(), |f| format!("finished, saved at {}", d.folder.join(f).display()));
        t += &format!("\nClip \"{}\": {:.0} seconds, from {}, {state}.", c.name, c.length(), clock(c.pieces[0].start));
    }
    t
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
    let editor = Editor { desk: desk.clone(), export_line: Default::default(), tools: home.join("tools"), library: library.clone() };
    let mcp = StreamableHttpService::new(move || Ok(editor.clone()), LocalSessionManager::default().into(), StreamableHttpServerConfig::default());
    let app = Router::new()
        .route("/", get(page::page))
        .nest_service("/library", tower_http::services::ServeDir::new(library))
        .route_service("/mcp", mcp)
        .with_state(desk);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:4318").await?;
    println!("Editor open on http://localhost:4318");
    axum::serve(listener, app).await?;
    Ok(())
}
