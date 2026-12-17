//! Everything for Claude. The editor does not know this crate; it only offers `editor_engine::Assistant`.

pub mod door;
mod receipt;

use std::sync::{Arc, Mutex, PoisonError};

use editor_core::Refused;
use editor_engine::{Assistant, Engine};
use editor_messages::{AssistantOrder, AssistantState, AssistantStatus, Event};

pub use receipt::{Outcome, Receipt};

/// The port Claude connects to. Not the one of the page: that one changes at every start.
pub const PORT: u16 = 4340;

pub struct Claude {
    engine: Arc<Engine>,
    state: Mutex<AssistantState>,
}

/// Give this to `editor_desktop::run` or `editor_engine::dev::run`.
///
/// For the Claude engineer: ways in and running are separate. A way in only receives a script, checks
/// that its connection is allowed, and calls `door::run_script`. Now there are two: the local MCP address
/// and the command line. Later the bridge becomes the third. Start the MCP server here (a tokio runtime is already entered), and write
/// its port and secret to a file for `editor-do`, the command line program.
pub fn start(engine: &Arc<Engine>) -> Result<(), Refused> {
    let claude = Arc::new(Claude { engine: engine.clone(), state: Mutex::new(AssistantState::NotConnected) });
    engine.set_assistant(claude);
    Ok(())
}

impl Claude {
    fn set_state(&self, state: AssistantState) {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = state;
        self.engine.open().desk.tell(Event::Assistant(self.status()));
    }

    /// Claude may still read while paused, but not change or export.
    pub fn is_paused(&self) -> bool {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) == AssistantState::Paused
    }
}

impl Assistant for Claude {
    fn status(&self) -> AssistantStatus {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let changes = self.engine.open().desk.review().iter().filter(|r| !r.undone).count();
        AssistantStatus { state, address: format!("http://127.0.0.1:{PORT}/mcp"), changes, result: None, connections: Vec::new() }
    }

    fn order(&self, order: AssistantOrder) {
        // For the Claude engineer: Stop must also end the running script.
        self.set_state(match order {
            AssistantOrder::Pause | AssistantOrder::Stop => AssistantState::Paused,
            AssistantOrder::Continue => AssistantState::Connected,
            // For the Claude engineer: remember these in a file beside the projects.
            AssistantOrder::Allow { .. } | AssistantOrder::Remove { .. } => return,
        });
    }
}
