//! The whole editor without a window. Whoever wants something from it asks `Engine::answer`.

mod answer;
pub mod bigproject;
pub mod dev;
pub mod drive;
mod import;
mod keep;
mod log;
mod projects;
mod server;
mod window;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use editor_core::{Clipping, Refused, refused};
use editor_desk::{Desk, Events};
use editor_media::{MediaRoom, Tools};
use editor_messages::{AssistantOrder, AssistantStatus, Event, RecentProject, Watching};
use projects::{find_project, recent_that_exist};

pub use log::Log;
pub use server::{Server, serve};
pub use window::{Clipboard, NoWindow, Window};

/// What the engine needs to start.
pub struct Options {
    /// Where projects are kept when the person does not choose a folder.
    pub home: PathBuf,
    /// Open this project. None opens the last one, or starts a new one.
    pub project: Option<PathBuf>,
    pub window: Box<dyn Window>,
    pub tools: Tools,
}

pub struct Engine {
    home: PathBuf,
    tools: Tools,
    window: Box<dyn Window>,
    events: Events,
    open: RwLock<Open>,
    copied: Mutex<Option<Clipping>>,
    assistant: OnceLock<Arc<dyn Assistant>>,
    log: Log,
    settings_lock: Mutex<()>,
    /// What the person watches now, as the page last said. Only in memory: it means nothing later.
    watching: Mutex<Option<Watching>>,
    /// Pages that listen to the events now.
    pages: AtomicUsize,
}

/// See `Engine::page_listens`.
pub struct PageListens(Arc<Engine>);

impl Drop for PageListens {
    fn drop(&mut self) {
        self.0.pages.fetch_sub(1, Ordering::Relaxed);
    }
}

/// The open project: the edit, and the files behind it.
#[derive(Clone)]
pub struct Open {
    pub desk: Arc<Desk>,
    pub media: Arc<MediaRoom>,
}

/// The engine knows only this much about Claude, and works without it. The Claude crate fills it in.
pub trait Assistant: Send + Sync {
    fn status(&self) -> AssistantStatus;
    fn order(&self, order: AssistantOrder);
}

impl Engine {
    pub fn start(options: Options) -> Result<Arc<Engine>, Refused> {
        let Options {
            home,
            project,
            window,
            tools,
        } = options;
        std::fs::create_dir_all(&home)
            .map_err(|e| refused("cannot_open", format!("Can't use {}: {e}", home.display())))?;
        let log = Log::open(&home);
        // Enough for a burst of changes. A page that falls further behind asks for everything again.
        let events: Events = tokio::sync::broadcast::channel(512).0;
        let last = || {
            recent_that_exist(&home)
                .first()
                .map(|r| PathBuf::from(&r.folder))
        };
        let folder = project
            .or_else(last)
            .unwrap_or_else(|| free_folder(&home, "My project"));
        // A folder given from the command line may be relative; the person and Claude see it whole.
        let folder = std::path::absolute(&folder).unwrap_or(folder);
        let started = std::time::Instant::now();
        let open = open_folder(&folder, &tools, &events)?;
        log.write(
            "engine",
            "info",
            &format!("opened a project in {} ms", started.elapsed().as_millis()),
        );
        let engine = Engine {
            home,
            tools,
            window,
            events,
            open: RwLock::new(open),
            copied: Mutex::default(),
            assistant: OnceLock::new(),
            log,
            settings_lock: Mutex::new(()),
            watching: Mutex::default(),
            pages: AtomicUsize::new(0),
        };
        engine.remember_project(&folder);
        let engine = Arc::new(engine);
        watch_for_finished_exports(&engine);
        Ok(engine)
    }

    /// One line in the log file. Never pass what people say.
    pub fn log(&self, who: &str, level: &str, text: &str) {
        self.log.write(who, level, text);
    }

    pub fn log_path(&self) -> &Path {
        self.log.path()
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// An export is waiting or running. Closing the window then asks first.
    pub fn export_running(&self) -> bool {
        use editor_messages::{JobKind, JobState};
        let busy =
            |s: &JobState| matches!(s, JobState::Waiting | JobState::Running | JobState::Paused);
        self.open()
            .media
            .jobs()
            .iter()
            .any(|j| matches!(j.kind, JobKind::Export { .. }) && busy(&j.state))
    }

    /// The open project. Keep it for one job only: the person may open another one.
    pub fn open(&self) -> Open {
        self.open
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// What the person watches now, for Claude's `project()`. None until the page has said.
    pub fn watching(&self) -> Option<Watching> {
        *self.watching.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn events(&self) -> Events {
        self.events.clone()
    }

    pub fn window(&self) -> &dyn Window {
        self.window.as_ref()
    }

    /// Whether the person can see the editor now. In the app that is its window, whose page also listens
    /// while it is hidden in the tray; without one, any page open in a browser.
    pub fn is_seen(&self) -> bool {
        if self.window.is_real() {
            self.window.is_open()
        } else {
            self.pages.load(Ordering::Relaxed) > 0
        }
    }

    /// Counts a page while it listens to the events. Dropping the guard counts it out.
    pub fn page_listens(self: &Arc<Self>) -> PageListens {
        self.pages.fetch_add(1, Ordering::Relaxed);
        PageListens(self.clone())
    }

    /// Called once, by the Claude crate.
    pub fn set_assistant(&self, assistant: Arc<dyn Assistant>) {
        let _ = self.assistant.set(assistant);
    }

    /// Save everything and stop every program that was started.
    pub fn close(&self) {
        let open = self.open();
        open.media.stop();
        open.desk.save_whole();
        open.desk.wait_until_saved();
    }

    fn switch_to(&self, folder: &Path) -> Result<(), Refused> {
        if self.open().desk.folder() == folder {
            return Ok(());
        }
        let new = open_folder(folder, &self.tools, &self.events)?;
        self.close();
        *self.open.write().unwrap_or_else(PoisonError::into_inner) = new;
        self.remember_project(folder);
        let _ = self.events.send(Event::Reopened);
        Ok(())
    }

    fn remember_project(&self, folder: &Path) {
        let mut recent = read_recent(&self.home);
        let name = self.open().desk.now().project.name.clone();
        let folder = folder.to_string_lossy().to_string();
        let opened = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        recent.retain(|r| r.folder != folder);
        recent.insert(
            0,
            RecentProject {
                name,
                folder,
                opened,
            },
        );
        recent.truncate(20);
        if let Ok(text) = serde_json::to_string_pretty(&recent) {
            // Only a convenience: the project itself is safe without it.
            let _ = std::fs::write(self.home.join("recent.json"), text);
        }
    }
}

fn open_folder(folder: &Path, tools: &Tools, events: &Events) -> Result<Open, Refused> {
    let name = folder
        .file_name()
        .map_or("My project".into(), |n| n.to_string_lossy().to_string());
    let desk = Arc::new(Desk::open(folder, &name, events.clone())?);
    desk.set_sounds(editor_media::library_sounds(tools));
    let media = MediaRoom::start(desk.clone(), tools.clone());
    Ok(Open { desk, media })
}

fn read_recent(home: &Path) -> Vec<RecentProject> {
    let text = std::fs::read_to_string(home.join("recent.json")).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// "My project", or "My project 2" when there is one already.
fn free_folder(home: &Path, name: &str) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| {
            if r#"<>:"/\|?*"#.contains(c) || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let safe = safe.trim().trim_end_matches('.');
    let first = home.join(if safe.is_empty() { "My project" } else { safe });
    let mut number = 2;
    let mut folder = first.clone();
    while folder.exists() {
        folder = PathBuf::from(format!("{} {number}", first.display()));
        number += 1;
    }
    folder
}

/// Writes down every export that finishes, so that "finished videos" survives a restart. A plain thread
/// that looks twice a second: it stops by itself when the engine is gone.
fn watch_for_finished_exports(engine: &Arc<Engine>) {
    let (weak, mut events) = (Arc::downgrade(engine), engine.events().subscribe());
    let looking = std::thread::Builder::new()
        .name("finished".into())
        .spawn(move || {
            loop {
                match events.try_recv() {
                    Ok(Event::Jobs(jobs)) => match weak.upgrade() {
                        Some(engine) => engine.note_finished(&jobs),
                        None => return,
                    },
                    Ok(_) | Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::TryRecvError::Empty) => {
                        if weak.strong_count() == 0 {
                            return;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                    Err(tokio::sync::broadcast::error::TryRecvError::Closed) => return,
                }
            }
        });
    if let Err(error) = looking {
        engine.log(
            "engine",
            "warn",
            &format!("can't watch for finished exports: {error}"),
        );
    }
}

impl Engine {
    /// What Claude is doing, for the tray. None in a build without Claude.
    pub fn assistant_status(&self) -> Option<AssistantStatus> {
        self.assistant.get().map(|a| a.status())
    }

    /// An order to Claude's side, for the tray. Does nothing in a build without Claude.
    pub fn order_assistant(&self, order: AssistantOrder) {
        if let Some(assistant) = self.assistant.get() {
            assistant.order(order);
        }
    }
}
