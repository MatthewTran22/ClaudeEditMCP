//! The separate programs: ffmpeg, ffprobe and Whisper.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use editor_core::{Refused, refused};

#[derive(Clone, Debug)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    /// Holds `whisper/whisper-cli.exe` and `models/turbo.bin`.
    pub whisper: PathBuf,
}

impl Tools {
    /// From the settings EDITOR_FFMPEG, EDITOR_FFPROBE and EDITOR_TOOLS; then beside the program; then
    /// from the PATH, and for Whisper from the repository's `tools` folder while we are building.
    pub fn find() -> Tools {
        let beside = |name: &str| {
            std::env::current_exe()
                .ok()
                .and_then(|exe| Some(exe.parent()?.join(name)))
                .filter(|p| p.exists())
        };
        let find = |setting: &str, name: &str| {
            std::env::var_os(setting)
                .map(PathBuf::from)
                .or_else(|| beside(name))
        };
        // While we are building. Written out in full, so a message shows a path a person can open.
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../tools");
        let repo = std::fs::canonicalize(&repo)
            .map(|p| plain_path(&p))
            .unwrap_or(repo);
        Tools {
            ffmpeg: find("EDITOR_FFMPEG", "ffmpeg.exe").unwrap_or_else(|| "ffmpeg".into()),
            ffprobe: find("EDITOR_FFPROBE", "ffprobe.exe").unwrap_or_else(|| "ffprobe".into()),
            whisper: find("EDITOR_TOOLS", "tools").unwrap_or(repo),
        }
    }

    pub fn ffmpeg(&self) -> Command {
        let mut command = quiet(&self.ffmpeg);
        command.args(["-y", "-v", "error", "-nostdin"]);
        command
    }

    /// ffmpeg that reads its pictures from our pipe, so no `-nostdin`.
    pub fn ffmpeg_pipe(&self) -> Command {
        let mut command = quiet(&self.ffmpeg);
        command.args(["-y", "-v", "error"]);
        command
    }

    /// Where Whisper and its model are.
    pub fn whisper_cli(&self) -> PathBuf {
        self.whisper.join("whisper").join("whisper-cli.exe")
    }

    pub fn whisper_model(&self) -> PathBuf {
        self.whisper.join("models").join("turbo.bin")
    }

    /// Whether Whisper has a graphics-card part beside it. Without one it runs on the processor alone,
    /// which is more than a hundred times slower (measured: 33 s for each 30 s of speech, with 4 threads).
    pub fn whisper_on_gpu(&self) -> bool {
        let beside = self.whisper.join("whisper");
        ["ggml-cuda.dll", "ggml-vulkan.dll"]
            .iter()
            .any(|name| beside.join(name).exists())
    }

    /// Why Whisper cannot start, in words for a person, or None if it can.
    pub fn whisper_missing(&self) -> Option<String> {
        let model = self.whisper_model();
        if !model.exists() {
            return Some(format!(
                "The speech model is missing, so words cannot be written down yet. Put the Whisper model file turbo.bin in {}, then try again. Cutting by time still works.",
                plain_path(model.parent().unwrap_or(&model)).display()
            ));
        }
        if !self.whisper_cli().exists() {
            return Some(format!(
                "Whisper (the program that writes down speech) is not installed. It should be at {}.",
                plain_path(&self.whisper_cli()).display()
            ));
        }
        None
    }

    pub fn ffprobe(&self) -> Command {
        quiet(&self.ffprobe)
    }
}

/// `-ss` for an input file. Left out for a picture and for the very start: ffmpeg finds no frame at all
/// when it is told to seek in a JPEG, even to 0, so every JPEG failed to show or export.
pub fn seek(command: &mut Command, at_seconds: f64, is_picture: bool) {
    if !is_picture && at_seconds > 0.0005 {
        command.arg("-ss").arg(format!("{at_seconds:.4}"));
    }
}

/// A program without a black window popping up.
pub fn quiet(program: &PathBuf) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Run to the end and give back what it wrote.
pub fn run(mut command: Command) -> Result<Vec<u8>, Refused> {
    let out = command.output().map_err(|e| {
        refused(
            "tool_missing",
            format!("Can't start {:?}: {e}", command.get_program()),
        )
    })?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let text = String::from_utf8_lossy(&out.stderr);
    let end: Vec<&str> = text.lines().rev().take(3).collect();
    Err(refused("tool_failed", end.join(" | ")))
}

/// A program of our own choosing (Whisper), without the black window.
pub fn quiet_command(mut command: Command) -> Result<Command, String> {
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    Ok(command)
}

/// Windows gives full paths as `\\?\C:\...`, which people do not recognise.
pub fn plain_path(path: &std::path::Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}
