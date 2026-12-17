//! Every program we start is written down here by its process id, so that `stop` can end exactly those
//! and nothing else. The founder has ffmpeg and other programs of their own running.

use std::collections::HashSet;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use editor_core::{Refused, refused};

#[derive(Default)]
pub struct Procs {
    running: Mutex<HashSet<u32>>,
    stopping: AtomicBool,
}

/// What a finished program left behind.
pub struct Output {
    pub stdout: Vec<u8>,
    pub stderr: String,
    pub ok: bool,
}

impl Procs {
    pub fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    fn ids(&self) -> std::sync::MutexGuard<'_, HashSet<u32>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Start a program and write down its id. Refuses once we are stopping.
    pub fn spawn(&self, command: &mut Command) -> Result<Child, Refused> {
        if self.is_stopping() {
            return Err(refused("stopping", "The editor is closing."));
        }
        let child = command.spawn().map_err(|e| {
            refused(
                "tool_missing",
                format!("Can't start {:?}: {e}", command.get_program()),
            )
        })?;
        self.ids().insert(child.id());
        // Closing may have begun between the check and the insert.
        if self.is_stopping() {
            kill(child.id());
        }
        Ok(child)
    }

    pub fn finished(&self, id: u32) {
        self.ids().remove(&id);
    }

    /// Run to the end, with all of its output. Fine for output up to a few megabytes.
    pub fn run(&self, mut command: Command) -> Result<Output, Refused> {
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = self.spawn(&mut command)?;
        let id = child.id();
        let mut stderr = child.stderr.take();
        let reader = std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(pipe) = stderr.as_mut() {
                let mut bytes = Vec::new();
                let _ = pipe.read_to_end(&mut bytes);
                text = String::from_utf8_lossy(&bytes).to_string();
            }
            text
        });
        let mut stdout = Vec::new();
        if let Some(pipe) = child.stdout.as_mut() {
            // A read error means the program was killed; the status below says so.
            let _ = pipe.read_to_end(&mut stdout);
        }
        let status = child.wait();
        self.finished(id);
        let stderr = reader.join().unwrap_or_default();
        Ok(Output {
            stdout,
            stderr,
            ok: status.map(|s| s.success()).unwrap_or(false),
        })
    }

    /// Like `run`, but a failure is an error with the last lines of what the program said.
    pub fn run_ok(&self, command: Command) -> Result<Vec<u8>, Refused> {
        let out = self.run(command)?;
        if out.ok {
            return Ok(out.stdout);
        }
        Err(refused("tool_failed", last_lines(&out.stderr)))
    }

    /// Ends every program we started, and refuses to start more.
    pub fn stop_all(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        let ids: Vec<u32> = self.ids().iter().copied().collect();
        for id in ids {
            kill(id);
        }
    }

    pub fn running_count(&self) -> usize {
        self.ids().len()
    }
}

pub fn last_lines(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(3)
        .collect();
    lines.into_iter().rev().collect::<Vec<_>>().join(" | ")
}

/// End one program, and the programs it started, by its id.
pub fn kill(id: u32) {
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("taskkill");
        c.args(["/PID", &id.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000);
        c
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut c = Command::new("kill");
        c.args(["-9", &id.to_string()]);
        c
    };
    // If it is already gone there is nothing to end, so the answer does not matter.
    let _ = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}
