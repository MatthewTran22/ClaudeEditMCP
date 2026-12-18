//! Everything for Claude. The editor does not know this crate; it only offers `editor_engine::Assistant`.
//!
//! Ways in (`mcp`, `cli`, `bridge`) only receive a script and say who sent it. They never run anything
//! themselves: `door::run_script_as` is the one place where scripts run, and where access is
//! checked before a video is made.

mod bridge;
mod clean;
mod commands;
pub mod cli;
pub mod door;
mod edits;
mod help;
mod host;
mod loud;
mod mcp;
mod receipt;
mod reel;
mod sandbox;
mod slices;
mod store;
mod story;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use editor_core::{Refused, refused};
use editor_engine::{Assistant, Engine};
use editor_messages::{AssistantOrder, AssistantState, AssistantStatus, Connection, Event, JobId};

pub use door::Who;
pub use receipt::{Outcome, Receipt};
pub use store::Settings;

/// The port Claude connects to. Not the one of the page: that one changes at every start.
pub const PORT: u16 = 4340;
/// The bridge has no session. After this many seconds without a call, the next one starts a new visit.
const BRIDGE_QUIET: u64 = 30 * 60;

/// What a test or the app may choose. `Default` is what the app uses.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Where connections, limits and receipts are kept. Default: the home of the engine.
    pub home: Option<PathBuf>,
    /// Default: `EDITOR_CLAUDE_PORT`, else 4340. Zero lets the system choose, for tests.
    pub port: Option<u16>,
    /// Do not start the MCP address (for tests of the door alone).
    pub no_server: bool,
}

pub struct Claude {
    pub(crate) engine: Arc<Engine>,
    /// `<home>/claude`
    pub(crate) folder: PathBuf,
    state: Mutex<AssistantState>,
    result: Mutex<Option<String>>,
    connections: Mutex<Vec<Connection>>,
    /// Signalled when the person answers "Allow".
    answered: Condvar,
    pub(crate) settings: Mutex<Settings>,
    /// Set by Stop. A running script notices it within a few milliseconds.
    pub(crate) abort: Arc<AtomicBool>,
    /// Pause or Stop was pressed. Claude may still read, but not change or export.
    paused: AtomicBool,
    /// One script at a time, so two never undo each other's work.
    pub(crate) script_line: Mutex<()>,
    /// The last step the person had made when Claude last looked, to tell Claude what changed since.
    pub(crate) seen_step: Mutex<u64>,
    /// When each video was started, for "videos per hour".
    pub(crate) exports: Mutex<Vec<u64>>,
    /// When each saved script made how many changes, for "changes per hour".
    pub(crate) changes: Mutex<Vec<(u64, usize)>>,
    /// The exports Claude started while the app runs, so that Stop can cancel them too.
    pub(crate) started_jobs: Mutex<Vec<JobId>>,
    /// For each connection: the session and the time of its last call, to tell where a visit begins.
    visits: Mutex<HashMap<String, (Option<String>, u64)>>,
    pub(crate) port: AtomicU16,
    /// For `editor-do`, which reads it from the endpoint file. Never shown to anyone else.
    pub(crate) secret: String,
    /// Our own threads for the servers, so that they do not depend on the runtime of the app.
    pub(crate) runtime: tokio::runtime::Runtime,
    pub(crate) bridge: Mutex<Option<bridge::Running>>,
    /// Called with the number of the try, right before a script is committed. For tests only: they use it
    /// to be the person who edits at the worst moment.
    pub(crate) before_commit: Mutex<Option<BeforeCommit>>,
}

/// See `before_commit` above.
pub(crate) type BeforeCommit = Arc<dyn Fn(u32) + Send + Sync>;

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Give this to `editor_desktop::run` or `editor_engine::dev::run`.
pub fn start(engine: &Arc<Engine>) -> Result<(), Refused> {
    start_with(engine, Options::default()).map(|_| ())
}

/// The same, and gives back what was started, so that a test can talk to it.
pub fn start_with(engine: &Arc<Engine>, options: Options) -> Result<Arc<Claude>, Refused> {
    let claude = Claude::new(engine, &options)?;
    engine.set_assistant(claude.clone());
    if !options.no_server {
        let port = options
            .port
            .or_else(|| std::env::var("EDITOR_CLAUDE_PORT").ok()?.parse().ok())
            .unwrap_or(PORT);
        mcp::serve(&claude, port);
    }
    bridge::resume(&claude);
    Ok(claude)
}

impl Claude {
    fn new(engine: &Arc<Engine>, options: &Options) -> Result<Arc<Claude>, Refused> {
        let home = options
            .home
            .clone()
            .unwrap_or_else(|| engine.home().to_path_buf());
        let folder = home.join("claude");
        std::fs::create_dir_all(&folder).map_err(|e| {
            refused(
                "cannot_open",
                format!("Can't use {}: {e}", folder.display()),
            )
        })?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("claude")
            .build()
            .map_err(|e| refused("cannot_start", e.to_string()))?;
        // After a restart an allowed Claude is still known. It must show in the window, where the person
        // can remove it, before it has run a script.
        // A question nobody was waiting for any more is not asked again after a restart: the Claude
        // that asked comes back and asks for itself.
        let mut known = store::read_connections(&folder);
        known.retain(|c| c.allowed);
        let first_state = if known.iter().any(|c| c.allowed) {
            AssistantState::Connected
        } else {
            AssistantState::NotConnected
        };
        let secret = format!("{:032x}", rand::random::<u128>());
        let claude = Claude {
            engine: engine.clone(),
            state: Mutex::new(first_state),
            result: Mutex::new(None),
            connections: Mutex::new(known),
            answered: Condvar::new(),
            settings: Mutex::new(Settings::load(&folder)),
            abort: Arc::new(AtomicBool::new(false)),
            paused: AtomicBool::new(false),
            script_line: Mutex::new(()),
            seen_step: Mutex::new(engine.open().desk.now().step),
            exports: Mutex::new(store::recent_exports(&folder)),
            changes: Mutex::new(store::recent_changes(&folder)),
            started_jobs: Mutex::new(Vec::new()),
            visits: Mutex::new(HashMap::new()),
            port: AtomicU16::new(0),
            secret,
            runtime,
            bridge: Mutex::new(None),
            before_commit: Mutex::new(None),
            folder,
        };
        Ok(Arc::new(claude))
    }

    pub(crate) fn set_state(&self, state: AssistantState) {
        // A script that ends must not undo the person's Pause.
        let state = if self.is_paused() {
            AssistantState::Paused
        } else {
            state
        };
        *lock(&self.state) = state;
        self.tell();
    }

    pub(crate) fn set_result(&self, text: Option<String>) {
        *lock(&self.result) = text;
        self.tell();
    }

    pub(crate) fn tell(&self) {
        self.engine
            .open()
            .desk
            .tell(Event::Assistant(self.status()));
    }

    /// Claude may still read while paused, but not change or export.
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    /// What the connection of Claude to the editor is called in the window.
    pub fn address(&self) -> String {
        match self.port.load(Ordering::Relaxed) {
            0 => "not available: the port is in use".to_string(),
            port => format!("http://127.0.0.1:{port}/mcp"),
        }
    }

    // ---- Connections ----

    /// A new Claude is written down and waits for "Allow". The window is opened so that the person sees it.
    pub(crate) fn admit(&self, who: &Who, longest: Duration) -> Result<(), Refused> {
        self.admit_at(who, longest, editor_desk::seconds_now())
    }

    /// `Connection.since` is the start of the present visit: a new MCP session, or for the bridge a call
    /// after 30 minutes of quiet. "Put everything back to before this Claude came" goes back to it.
    fn admit_at(&self, who: &Who, longest: Duration, now: u64) -> Result<(), Refused> {
        let mut all = lock(&self.connections);
        let new_visit = {
            let mut seen = lock(&self.visits);
            let before = seen.insert(who.id.clone(), (who.visit.clone(), now));
            match before {
                None => true,
                Some((session, _)) if who.visit.is_some() => session != who.visit,
                Some((_, last)) => who.id == "bridge" && now.saturating_sub(last) > BRIDGE_QUIET,
            }
        };
        if let Some(known) = all.iter_mut().find(|c| c.id == who.id)
            && new_visit
            && known.since != now
        {
            known.since = now;
            store::write_connections(&self.folder, &all);
        }
        if !all.iter().any(|c| c.id == who.id) {
            all.push(Connection {
                id: who.id.clone(),
                name: who.name.clone(),
                since: now,
                allowed: who.trusted,
            });
            store::write_connections(&self.folder, &all);
            drop(all);
            self.tell();
            all = lock(&self.connections);
        }
        // Whoever has to wait for the person, the window is shown (it may be hidden to the tray), so
        // that the question in the middle of it is seen. Not for a Claude that is already allowed.
        if !all.iter().any(|c| c.id == who.id && c.allowed) {
            drop(all);
            self.engine.window().show();
            all = lock(&self.connections);
        }
        let until = Instant::now() + longest;
        loop {
            match all.iter().find(|c| c.id == who.id) {
                Some(c) if c.allowed => return Ok(()),
                None => {
                    return Err(refused(
                        "removed",
                        "The person did not allow this. Nothing was run, and nothing in the project was read or changed. Do not try again unless the person asks you to.",
                    ));
                }
                Some(_) => {}
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                let message = format!(
                    "A new Claude ({}) is waiting for the person to answer in the editor. Nothing was run, and nothing in the project was read or changed. The editor window has been opened for them, also from the tray. Tell the person to press Allow, wait about a minute, then send the same script again: once allowed, it stays allowed.",
                    who.name
                );
                return Err(refused("not_allowed", message));
            }
            all = self
                .answered
                .wait_timeout(all, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    fn answer_connection(&self, id: &str, allow: bool) {
        let mut all = lock(&self.connections);
        if allow {
            if let Some(c) = all.iter_mut().find(|c| c.id == id) {
                c.allowed = true;
            }
        } else {
            all.retain(|c| c.id != id);
        }
        store::write_connections(&self.folder, &all);
        drop(all);
        self.answered.notify_all();
        self.tell();
    }

    /// Stops the program that runs scripts, in the middle of a script too.
    fn stop(&self) {
        self.paused.store(true, Ordering::Relaxed);
        self.abort.store(true, Ordering::Relaxed);
        // Stop from the tray must not leave a video of Claude's being made. A job that is done
        // already is not changed by a cancel.
        let media = self.engine.open().media;
        for job in std::mem::take(&mut *lock(&self.started_jobs)) {
            media.cancel(job);
        }
        self.set_state(AssistantState::Paused);
    }
}

impl Assistant for Claude {
    fn status(&self) -> AssistantStatus {
        let state = lock(&self.state).clone();
        let changes = self
            .engine
            .open()
            .desk
            .review()
            .iter()
            .filter(|r| !r.undone)
            .count();
        AssistantStatus {
            state,
            address: self.address(),
            changes,
            result: lock(&self.result).clone(),
            connections: lock(&self.connections).clone(),
        }
    }

    fn order(&self, order: AssistantOrder) {
        match order {
            AssistantOrder::Stop => self.stop(),
            AssistantOrder::Pause => {
                self.paused.store(true, Ordering::Relaxed);
                self.set_state(AssistantState::Paused);
            }
            AssistantOrder::Continue => {
                self.paused.store(false, Ordering::Relaxed);
                self.abort.store(false, Ordering::Relaxed);
                self.set_state(AssistantState::Connected);
            }
            AssistantOrder::Allow { connection } => self.answer_connection(&connection, true),
            AssistantOrder::Remove { connection } => self.answer_connection(&connection, false),
        }
    }
}

impl Claude {
    /// For tests: something to do right before each commit, as the person would.
    pub fn before_commit(&self, hook: impl Fn(u32) + Send + Sync + 'static) {
        *lock(&self.before_commit) = Some(Arc::new(hook));
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod reel_tests;
#[cfg(test)]
mod slice_tests;

#[cfg(test)]
mod tools_tests;
#[cfg(test)]
mod fix_tests;
#[cfg(test)]
mod creative_tests;
#[cfg(test)]
mod character_tests;
#[cfg(test)]
mod animation_tests;
#[cfg(test)]
mod allow_tests;
