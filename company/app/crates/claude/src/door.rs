//! The one door. Every script, from MCP or the command line, goes through `run_script`. A credit check
//! can be added here later, and nowhere else.

use editor_core::refused;

use crate::{Claude, Outcome, Receipt};

/// What goes back to Claude.
#[derive(Clone, Debug)]
pub struct Answer {
    /// Short. Includes the new step and what was left alone.
    pub text: String,
    /// JPEG sheets, only when the script asked for them.
    pub pictures: Vec<Vec<u8>>,
    pub receipt: Receipt,
}

/// Runs a script on a draft, and commits it as one step. If the person changed something meanwhile, it
/// runs again on the new project, at most three times. Blocks, so never call it from async code directly.
///
/// For the Claude engineer:
/// 1. `desk.wait_for_hand(5 s)`, then `desk.draft()`.
/// 2. Run the script in `rquickjs` with 64 MB and 5 s. Its edits are `editor_core::apply` on the draft,
///    with `By::CLAUDE`.
/// 3. `desk.commit`. On `moved_on`, go to 1. Then `desk.wait_until_saved()`.
/// 4. Pictures and exports start after that, from the saved project. Wait for them here, but answer
///    within 200 seconds: a call from the web must be over in 240. Slow work goes on in the background,
///    and the answer names the job, so that a later script can wait for it.
/// 5. Write the receipt, also when it failed.
pub fn run_script(_claude: &Claude, script: &str) -> Answer {
    let problem = refused("not_built", "Scripts are not built yet.");
    let text = problem.to_string();
    let receipt = Receipt {
        time: 0,
        script: script.to_string(),
        outcome: Outcome::Failed(problem),
        step: None,
        commands: Vec::new(),
        seconds_read: 0.0,
        seconds_changed: 0.0,
        seconds_exported: 0.0,
        answer_length: text.len(),
    };
    Answer { text, pictures: Vec::new(), receipt }
}
