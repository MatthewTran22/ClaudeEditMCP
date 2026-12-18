//! Windows of a long recording (crates/media/src/windows.rs), with real ffmpeg: a window starts at the
//! second the page expects, holds what it should, and a short file has none.

use std::path::{Path, PathBuf};
use std::process::Command as Process;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use editor_core::*;
use editor_desk::Desk;
use editor_media::{MediaRoom, Tools};

struct Room {
    media: Arc<MediaRoom>,
    desk: Arc<Desk>,
    folder: PathBuf,
    tools: Tools,
}

fn room(name: &str) -> Room {
    let folder = std::env::temp_dir().join(format!("editor-windows-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let (events, _) = tokio::sync::broadcast::channel(256);
    let desk = Arc::new(Desk::open(&folder.join("project"), "Test", events).expect("open"));
    let tools = Tools::find();
    let media = MediaRoom::start(desk.clone(), tools.clone());
    Room { media, desk, folder, tools }
}

impl Drop for Room {
    fn drop(&mut self) {
        self.media.stop();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Room {
    fn ffmpeg(&self, args: &[&str]) -> Vec<u8> {
        let out = Process::new(&self.tools.ffmpeg)
            .args(["-y", "-v", "error", "-nostdin"])
            .args(args)
            .output()
            .expect("ffmpeg");
        assert!(out.status.success(), "ffmpeg {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        out.stdout
    }

    /// Black, with a white flash from `flash` for 0.2 s. Small and quick to make. Key frames every 2 s.
    fn video(&self, name: &str, seconds: u32, flash: u32) -> PathBuf {
        let path = self.folder.join(name);
        let on = format!("between(t,{flash},{}.2)", flash);
        self.ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            &format!("color=c=black:s=160x90:r=10:d={seconds},drawbox=x=0:y=0:w=160:h=90:color=white:t=fill:enable='{on}'"),
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-g",
            "20",
            "-pix_fmt",
            "yuv420p",
            path.to_str().unwrap(),
        ]);
        path
    }

    fn add(&self, path: &Path) -> MediaId {
        let found = self.media.probe(path).expect("probe");
        let done = self
            .desk
            .edit("Add", &[Command::AddMedia { media: found }])
            .expect("add");
        done.made.media[0]
    }

    /// How bright the picture is at `at` seconds of a file (0 to 255).
    fn brightness(&self, file: &Path, at: f64) -> u8 {
        let bytes = self.ffmpeg(&[
            "-ss",
            &at.to_string(),
            "-i",
            file.to_str().unwrap(),
            "-frames:v",
            "1",
            "-vf",
            "scale=1:1",
            "-pix_fmt",
            "gray",
            "-f",
            "rawvideo",
            "-",
        ]);
        bytes[0]
    }
}

#[test]
fn a_window_of_a_long_file_starts_at_the_second_it_is_named_for() {
    let room = room("long");
    // 1 hour 1 minute 40 seconds, the flash at 700.0 s: inside window 5 (600 s to 750 s), 100 s into it.
    let long = room.video("long.mp4", 3700, 700);
    let media = room.add(&long);
    let wanted = AtomicBool::new(true);
    let path = room.media.window(media, 5, &wanted).expect("window 5");
    assert!(path.exists());
    assert_eq!(room.brightness(&path, 99.5) < 30, true, "black before the flash");
    assert!(room.brightness(&path, 100.1) > 200, "the flash is 100 s into window 5");
    assert!(room.brightness(&path, 100.6) < 30, "black after it");
    // Window 5 runs 30 s past the start of window 6 (720 s) and is whole.
    let again = room.media.window(media, 5, &wanted).expect("found again");
    assert_eq!(again, path);
    // Another window, at the end of the file, is shorter.
    assert!(room.media.window(media, 30, &wanted).is_ok());
    // None beyond the end of the file.
    assert!(room.media.window(media, 31, &wanted).is_err());
    // A window nobody asks for any more is not made.
    let nobody = AtomicBool::new(false);
    assert!(room.media.window(media, 20, &nobody).is_err());
}

#[test]
fn a_short_file_has_no_windows() {
    let room = room("short");
    let short = room.video("short.mp4", 120, 10);
    let media = room.add(&short);
    assert!(room.media.window(media, 0, &AtomicBool::new(true)).is_err());
}
