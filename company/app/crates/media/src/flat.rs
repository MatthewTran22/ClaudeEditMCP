//! The play copy: a copy of a long recording that the browser opens for a few megabytes, not 190.
//!
//! A video element that opens an 8 h 35 min mp4 makes the browser read the index of every frame and every
//! sound packet: about 190 MB for ONE element, however short the piece it shows. The same file as a
//! fragmented mp4 with one index at the front (`frag_keyframe`, `global_sidx`) costs the browser 26 MB
//! (measured), the pictures are the same ones (a frame at any second is identical, difference 0), a jump
//! takes about 110 ms instead of 60, and playing it is as smooth as the original (0 dropped frames in 30
//! s). It is made without decoding (`-c copy`) in the background, once, next to the other cached files:
//! `cache/<file>/play.mp4`, about as big as the recording. Until it is there the page is sent to the
//! original, which plays exactly as before. (Windows of 2 minutes were tried first: they stopped picture
//! and sound for half a second at each edge, and a jump to a new place waited for its window.)

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use editor_core::MediaId;
use editor_messages::address::LONG_FILE_SECONDS;

use crate::MediaRoom;
use crate::cache::temp_name;

/// Copies being made right now, and those that failed (tried again after a while).
static MAKING: Mutex<Option<HashSet<MediaId>>> = Mutex::new(None);
static FAILED: Mutex<Option<HashMap<MediaId, Instant>>> = Mutex::new(None);
/// The whole sound of a long file, 48 kHz stereo 16 bit: 5.9 GB for 8 h 35 min, made without waiting for anyone.
pub(crate) const FULL_SOUND: &str = "audio48k.s16";
/// Sound is cut into 60 second parts on demand for files shorter than this; a jump into a part that is not cut
/// yet played silence for seconds (the part was made in the background and the answer was silence).
const FULL_SOUND_FROM_SECONDS: f64 = 20.0 * 60.0;
static SOUND_MAKING: Mutex<Option<HashSet<MediaId>>> = Mutex::new(None);
const RETRY_AFTER: Duration = Duration::from_secs(300);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl MediaRoom {
    /// The play copy of a long video, if it is made. Asking when it is not starts making it in the
    /// background (one at a time per file) and gives None: the caller plays the original meanwhile.
    pub fn play_copy(&self, media: MediaId) -> Option<PathBuf> {
        let file = self.shared.media_of(media)?;
        let long = file
            .kind
            .length()
            .is_some_and(|l| l.seconds() >= LONG_FILE_SECONDS)
            && file.kind.size().is_some();
        if !long {
            return None;
        }
        self.warm_full_sound(media);
        let folder = self.shared.dir_of(&file);
        let path = folder.join("play.mp4");
        if path.exists() {
            return Some(path);
        }
        if lock(&FAILED)
            .get_or_insert_with(HashMap::new)
            .get(&media)
            .is_some_and(|at| at.elapsed() < RETRY_AFTER)
        {
            return None;
        }
        if !lock(&MAKING).get_or_insert_with(HashSet::new).insert(media) {
            return None;
        }
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let part = temp_name(&path);
            // A copy that a closed program left half made is not worth finishing: start again.
            if let Ok(old) = std::fs::read_dir(&folder) {
                for entry in old.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with("play.mp4.") && name.ends_with(".part") {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            }
            let mut command = shared.tools.ffmpeg();
            command
                .arg("-i")
                .arg(&file.path)
                // The picture and the first sound only, copied as they are.
                .args(["-map", "0:v:0", "-map", "0:a:0?", "-c", "copy"])
                .args(["-movflags", "frag_keyframe+empty_moov+default_base_moof+global_sidx"])
                .args(["-f", "mp4"])
                .arg(&part);
            let made = shared.procs.run_ok(command);
            let done = made.is_ok() && std::fs::rename(&part, &path).is_ok();
            if !done {
                let _ = std::fs::remove_file(&part);
                lock(&FAILED)
                    .get_or_insert_with(HashMap::new)
                    .insert(media, Instant::now());
            }
            lock(&MAKING).get_or_insert_with(HashSet::new).remove(&media);
        });
        None
    }

    /// Starts making the whole sound of a long file, once, in the background. Cheap to call again.
    pub fn warm_full_sound(&self, media: MediaId) {
        let Some(file) = self.shared.media_of(media) else { return };
        let long = file.kind.has_sound()
            && file.kind.length().is_some_and(|l| l.seconds() >= FULL_SOUND_FROM_SECONDS);
        let path = self.shared.dir_of(&file).join(FULL_SOUND);
        if !long || path.exists() {
            return;
        }
        if lock(&FAILED).get_or_insert_with(HashMap::new).get(&media).is_some_and(|at| at.elapsed() < RETRY_AFTER) {
            return;
        }
        if !lock(&SOUND_MAKING).get_or_insert_with(HashSet::new).insert(media) {
            return;
        }
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let part = temp_name(&path);
            if let Ok(old) = std::fs::read_dir(path.parent().unwrap_or(&path)) {
                for entry in old.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with("audio48k.s16.") && name.ends_with(".part") {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            }
            let mut command = shared.tools.ffmpeg();
            command
                .arg("-i")
                .arg(&file.path)
                .args(["-vn", "-map", "0:a:0", "-ac", "2", "-ar", "48000", "-f", "s16le"])
                .arg(&part);
            let done = shared.procs.run_ok(command).is_ok() && std::fs::rename(&part, &path).is_ok();
            if !done {
                let _ = std::fs::remove_file(&part);
                lock(&FAILED).get_or_insert_with(HashMap::new).insert(media, Instant::now());
            }
            lock(&SOUND_MAKING).get_or_insert_with(HashSet::new).remove(&media);
        });
    }
}
