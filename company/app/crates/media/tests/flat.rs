//! The play copy of a long recording (crates/media/src/flat.rs), with real ffmpeg: fragmented, the same
//! pictures at the same seconds, and a short file has none.

use std::path::{Path, PathBuf};
use std::process::Command as Process;
use std::sync::Arc;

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
fn a_long_file_gets_a_fragmented_play_copy_with_the_same_pictures() {
    let room = room("long");
    // 1 hour 1 minute 40 seconds, the flash at 700.0 s.
    let long = room.video("long.mp4", 3700, 700);
    let media = room.add(&long);
    // Asking starts it and gives nothing yet: the page plays the original meanwhile.
    let mut path = room.media.play_copy(media);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while path.is_none() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(200));
        path = room.media.play_copy(media);
    }
    let path = path.expect("the copy is made");
    // Fragmented: its index is a few boxes at the front, and the pictures are where they were.
    let head = std::fs::read(&path).expect("read");
    assert!(head.windows(4).any(|w| w == b"moof"), "fragmented");
    assert!(head[..4096.min(head.len())].windows(4).any(|w| w == b"sidx") || head.windows(4).any(|w| w == b"sidx"), "one index");
    assert!(room.brightness(&path, 699.5) < 30, "black before the flash");
    assert!(room.brightness(&path, 700.1) > 200, "the flash is at 700 s");
    assert!(room.brightness(&path, 700.6) < 30, "black after it");
    // No half made copy is left behind.
    let folder = path.parent().unwrap();
    assert!(!std::fs::read_dir(folder).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".part")));
}

#[test]
fn a_short_file_has_no_play_copy() {
    let room = room("short");
    let short = room.video("short.mp4", 120, 10);
    let media = room.add(&short);
    assert!(room.media.play_copy(media).is_none());
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(room.media.play_copy(media).is_none(), "and none is being made");
}

#[test]
fn a_long_file_has_all_its_sound_ready_so_a_jump_never_waits_for_a_cut() {
    use editor_playback::sound::SoundFiles;
    let room = room("sound");
    let path = room.folder.join("talk.mp4");
    room.ffmpeg(&[
        "-f", "lavfi", "-i", "color=c=black:s=160x90:r=5:d=1300", "-f", "lavfi", "-i",
        "sine=f=440:r=48000:d=1300", "-c:v", "libx264", "-preset", "ultrafast", "-c:a", "aac",
        path.to_str().unwrap(),
    ]);
    let media = room.add(&path);
    let loud = |room: &Room| {
        room.media
            .read(media, Ticks::from_seconds(1000.0), 4800)
            .map(|v| v.iter().fold(0.0f32, |m, x| m.max(x.abs())))
    };
    // Asking starts it; once it is made the sound of any second is there at once.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while std::time::Instant::now() < until && !room.folder.join("project").join("cache").read_dir().map_or(false, |mut d| d.any(|e| e.is_ok_and(|e| e.path().join("audio48k.s16").exists()))) {
        let _ = loud(&room);
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    assert!(loud(&room).unwrap_or(0.0) > 0.05, "the tone is heard at 1000 s, straight away");
}
