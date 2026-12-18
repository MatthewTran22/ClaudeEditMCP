//! Windows of a long recording, so that the page can show it without a big index.
//!
//! A video element that opens a whole 8 h 35 min file makes the browser read the index of every frame
//! and every sound packet in it: about 190 MB for ONE element, however short the piece it shows (measured
//! in a page: 190 MB for the file, 12 to 24 MB for a copy of 2 to 10 minutes). The page keeps two or
//! three elements while it plays. So for long files it opens a window instead: a copy of 2 minutes of the
//! file made without any decoding (`-c copy`, about half a second), which starts at second `number * 120`
//! exactly (the part before it, back to the key frame, is hidden by an edit list) and runs 30 seconds
//! past the next one. Seconds in a window are seconds of the file minus its start.
//!
//! Windows are a cache: a few are kept for each file, the least recently used go, and a failure only
//! means that the page plays the original, as it did before.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use editor_core::{MediaId, Refused, refused};
use editor_messages::address::{LONG_FILE_SECONDS, WINDOW_OVERLAP, WINDOW_SECONDS};

use crate::MediaRoom;
use crate::cache::{temp_name, touch};
use crate::work::make_dir;

/// Windows kept for one file.
pub const KEPT: usize = 48;

/// One window is made at a time: each reads and writes a few hundred megabytes.
static MAKING: Mutex<()> = Mutex::new(());

impl MediaRoom {
    /// The file of window `number` of a long video, made now if it is not there. Takes about half a second.
    pub fn window(
        &self,
        media: MediaId,
        number: u32,
        wanted: &AtomicBool,
    ) -> Result<PathBuf, Refused> {
        let file = self
            .shared
            .media_of(media)
            .ok_or_else(|| refused("no_such_file", "That file is not in the project."))?;
        let length = file
            .kind
            .length()
            .filter(|_| file.kind.size().is_some())
            .ok_or_else(|| refused("not_a_video", "Only a video has windows."))?
            .seconds();
        let start = i64::from(number) * WINDOW_SECONDS;
        if length < LONG_FILE_SECONDS || start as f64 >= length {
            return Err(refused("no_such_window", "There is no such window."));
        }
        // The size is in the name: windows made for another size must never be taken for these.
        let folder = self.shared.dir_of(&file).join(format!("windows-{WINDOW_SECONDS}"));
        let path = folder.join(format!("{number}.mp4"));
        if path.exists() {
            touch(&path);
            return Ok(path);
        }
        let _one_at_a_time = MAKING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if path.exists() {
            return Ok(path);
        }
        // The page went on to another place while this waited its turn: nobody wants this window.
        if !wanted.load(Ordering::SeqCst) {
            return Err(refused("not_wanted", "The page no longer asks for this window."));
        }
        make_dir(Some(&folder))?;
        let part = temp_name(&path);
        let mut command = self.shared.tools.ffmpeg();
        command
            .args(["-ss", &start.to_string(), "-t"])
            .arg((WINDOW_SECONDS + WINDOW_OVERLAP).to_string())
            .arg("-i")
            .arg(&file.path)
            // The picture and the first sound only: no data tracks, and nothing is decoded.
            .args(["-map", "0:v:0", "-map", "0:a:0?", "-c", "copy"])
            .args(["-movflags", "+faststart", "-f", "mp4"])
            .arg(&part);
        let made = self.shared.procs.run_ok(command);
        if let Err(problem) = made {
            let _ = std::fs::remove_file(&part);
            return Err(problem);
        }
        std::fs::rename(&part, &path)
            .map_err(|e| refused("cannot_write", format!("Can't save a window: {e}")))?;
        forget_old(&folder, &path);
        Ok(path)
    }
}

/// Removes the windows that were used longest ago, leaving `KEPT` and never `keep`.
fn forget_old(folder: &std::path::Path, keep: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut all: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "mp4"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    all.sort();
    let extra = all.len().saturating_sub(KEPT);
    for (_, path) in all.into_iter().take(extra) {
        if path != keep {
            let _ = std::fs::remove_file(path);
        }
    }
}
