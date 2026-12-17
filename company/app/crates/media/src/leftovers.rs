//! What a crashed or killed run leaves behind: `.making-<pid>-<job>` folders in the export folder,
//! hundreds of megabytes each, and perhaps an ffmpeg still writing into one. Found by the process id in
//! the name: a folder whose process is gone is stale.

use std::path::Path;
use std::process::Stdio;

use crate::procs::kill;
use crate::tools::quiet;

/// Remove the stale work folders of `folder`, and end any ffmpeg still writing into one. Gives the
/// number of folders removed. A folder of a program that is still running is left alone.
pub fn sweep(folder: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(pid) = owner_of(&name) else { continue };
        // Our own folders are live. (A process id can come back after a restart; then the folder is
        // left, which is the safe way to be wrong.)
        if pid == std::process::id() || is_running(pid) {
            continue;
        }
        stop_programs_using(&name);
        if std::fs::remove_dir_all(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// The process id in `.making-<pid>-<job>`.
fn owner_of(name: &str) -> Option<u32> {
    name.strip_prefix(".making-")?
        .split('-')
        .next()?
        .parse()
        .ok()
}

fn is_running(pid: u32) -> bool {
    #[cfg(windows)]
    {
        let mut command = quiet(&"tasklist".into());
        command.args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"]);
        // A missing tool means we cannot tell, so the folder is left.
        match command.stderr(Stdio::null()).output() {
            Ok(out) => String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\"")),
            Err(_) => true,
        }
    }
    #[cfg(not(windows))]
    Path::new(&format!("/proc/{pid}")).exists()
}

/// End the programs whose command line names this work folder: the ffmpeg of a dead run. Programs
/// that have nothing to do with it are never touched.
fn stop_programs_using(folder_name: &str) {
    #[cfg(windows)]
    {
        let script = format!(
            "Get-CimInstance Win32_Process | Where-Object {{ $_.CommandLine -like '*{folder_name}*' -and $_.ProcessId -ne $PID }} | ForEach-Object {{ $_.ProcessId }}"
        );
        let mut command = quiet(&"powershell".into());
        command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
        if let Ok(out) = command.stderr(Stdio::null()).output() {
            for id in String::from_utf8_lossy(&out.stdout).lines() {
                if let Ok(id) = id.trim().parse::<u32>() {
                    kill(id);
                }
            }
        }
    }
    #[cfg(not(windows))]
    if let Ok(out) = std::process::Command::new("pgrep")
        .args(["-f", folder_name])
        .stderr(Stdio::null())
        .output()
    {
        for id in String::from_utf8_lossy(&out.stdout).lines() {
            if let Ok(id) = id.trim().parse::<u32>() {
                kill(id);
            }
        }
    }
    // Windows keeps a file open while a program writes it, so the folder can only go after.
    std::thread::sleep(std::time::Duration::from_millis(300));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_process_id_is_read_from_the_folder_name() {
        assert_eq!(owner_of(".making-15400-2"), Some(15400));
        assert_eq!(owner_of("Highlight.mp4"), None);
        assert_eq!(owner_of(".making-x-2"), None);
    }

    #[test]
    fn a_dead_runs_folder_goes_and_a_live_ones_stays() {
        let root = std::env::temp_dir().join(format!("editor-leftovers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // A program that has ended gives a process id that is surely dead.
        let mut gone = quiet(&std::env::current_exe().expect("exe"));
        gone.arg("--list").stdout(Stdio::null());
        let mut child = gone.spawn().expect("spawn");
        let dead = child.id();
        let _ = child.wait();
        let stale = root.join(format!(".making-{dead}-1"));
        let mine = root.join(format!(".making-{}-2", std::process::id()));
        let other = root.join("keep.mp4");
        std::fs::create_dir_all(&stale).expect("stale");
        std::fs::create_dir_all(&mine).expect("mine");
        std::fs::write(stale.join("sound.f32"), [0u8; 1000]).expect("file");
        std::fs::write(&other, b"x").expect("file");
        assert_eq!(sweep(&root), 1);
        assert!(!stale.exists());
        assert!(mine.exists() && other.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_ffmpeg_still_writing_into_a_dead_runs_folder_is_ended() {
        let root = std::env::temp_dir().join(format!("editor-orphan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut gone = quiet(&std::env::current_exe().expect("exe"));
        gone.arg("--list").stdout(Stdio::null());
        let mut child = gone.spawn().expect("spawn");
        let dead = child.id();
        let _ = child.wait();
        let stale = root.join(format!(".making-{dead}-3"));
        std::fs::create_dir_all(&stale).expect("stale");
        let tools = crate::tools::Tools::find();
        let mut orphan = tools.ffmpeg();
        orphan
            .args([
                "-re",
                "-f",
                "lavfi",
                "-i",
                "testsrc=s=64x64:r=10",
                "-t",
                "60",
            ])
            .arg(stale.join("video.mp4"));
        let mut orphan = orphan.spawn().expect("ffmpeg");
        std::thread::sleep(std::time::Duration::from_millis(1500));
        assert!(
            orphan.try_wait().expect("wait").is_none(),
            "ffmpeg ended early"
        );
        assert_eq!(sweep(&root), 1);
        assert!(!stale.exists(), "the folder is still there");
        assert!(
            orphan.try_wait().expect("wait").is_some(),
            "ffmpeg is still running"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
