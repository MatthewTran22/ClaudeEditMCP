//! Hard limits that the app puts on itself, so that it never takes the computer from the person.
//!
//! - One Whisper at a time on the whole computer: inside this program, across projects, and across a
//!   second copy of the app. Each one takes about 0.8 GB of memory and 5 GB of the graphics card.
//! - The number of ffmpeg programs that make the picture sheets side by side follows the free memory
//!   and the cores, not a fixed number.

use std::sync::atomic::{AtomicBool, Ordering};

/// Held while a Whisper runs. Dropping it lets the next one start.
pub struct WhisperSlot {
    #[allow(dead_code)]
    file: Option<std::fs::File>,
}

static HELD_HERE: AtomicBool = AtomicBool::new(false);

/// The Whisper slot, or None when another Whisper is running, here or in another copy of the app.
pub fn try_whisper_slot() -> Option<WhisperSlot> {
    try_slot_at(&std::env::temp_dir().join("editor-whisper.lock"))
}

/// The same, with the lock file somewhere else (tests).
pub fn try_slot_at(lock: &std::path::Path) -> Option<WhisperSlot> {
    if HELD_HERE
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return None;
    }
    match open_exclusive(lock) {
        Ok(file) => Some(WhisperSlot { file }),
        Err(_) => {
            HELD_HERE.store(false, Ordering::SeqCst);
            None
        }
    }
}

impl Drop for WhisperSlot {
    fn drop(&mut self) {
        // The file closes with it, which frees the lock for other programs.
        self.file = None;
        HELD_HERE.store(false, Ordering::SeqCst);
    }
}

/// Opens a file that nobody else can open while this handle lives: the lock goes away by itself if the
/// program dies. Without Windows only this program is counted.
#[cfg(windows)]
fn open_exclusive(path: &std::path::Path) -> std::io::Result<Option<std::fs::File>> {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(path)
        .map(Some)
}

#[cfg(not(windows))]
fn open_exclusive(_path: &std::path::Path) -> std::io::Result<Option<std::fs::File>> {
    Ok(None)
}

/// Memory the computer has free right now, in MB. `EDITOR_MEMORY_MB` says it by hand: a person with a
/// small computer, or a test. None when it cannot be told.
pub fn free_memory_mb() -> Option<u64> {
    if let Some(told) = std::env::var("EDITOR_MEMORY_MB")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        return Some(told);
    }
    free_memory_from_system()
}

#[cfg(windows)]
fn free_memory_from_system() -> Option<u64> {
    #[repr(C)]
    struct MemoryStatus {
        length: u32,
        load: u32,
        total_physical: u64,
        free_physical: u64,
        total_page: u64,
        free_page: u64,
        total_virtual: u64,
        free_virtual: u64,
        free_extended: u64,
    }
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatus) -> i32;
    }
    let mut status = MemoryStatus {
        length: std::mem::size_of::<MemoryStatus>() as u32,
        load: 0,
        total_physical: 0,
        free_physical: 0,
        total_page: 0,
        free_page: 0,
        total_virtual: 0,
        free_virtual: 0,
        free_extended: 0,
    };
    // SAFETY: the buffer is the right size, `length` says so, and Windows only writes inside it.
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    (ok != 0).then_some(status.free_physical / (1024 * 1024))
}

#[cfg(not(windows))]
fn free_memory_from_system() -> Option<u64> {
    None
}

/// What one ffmpeg that decodes key frames of a video takes, in MB: about 60 plus 106 for every
/// megapixel (measured 158 MB at 1280x720; the rest follows the size of a frame, estimated).
pub fn sheet_program_mb(width: u32, height: u32) -> u64 {
    let megapixels = f64::from(width) * f64::from(height) / 1_000_000.0;
    60 + (106.0 * megapixels).ceil() as u64
}

/// How many ffmpegs may make picture sheets side by side: at most `most`, at most half the cores,
/// and together at most a quarter of the free memory. Never fewer than one.
pub fn sheet_programs(most: u32, cores: usize, free_mb: Option<u64>, width: u32, height: u32) -> u32 {
    let by_cores = (cores / 2).max(1) as u64;
    let by_memory = free_mb.map_or(u64::from(most), |free| {
        (free / 4 / sheet_program_mb(width, height)).max(1)
    });
    u64::from(most).min(by_cores).min(by_memory).max(1) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_whisper_at_a_time_here_and_in_another_copy() {
        let lock = std::env::temp_dir().join(format!("editor-whisper-test-{}.lock", std::process::id()));
        let first = try_slot_at(&lock).expect("the first gets it");
        // Two asks at once: the second Whisper has to wait.
        assert!(try_slot_at(&lock).is_none());
        let other = std::env::temp_dir().join(format!("editor-whisper-test2-{}.lock", std::process::id()));
        assert!(try_slot_at(&other).is_none(), "one for the whole program, whatever the file");
        drop(first);
        let again = try_slot_at(&lock).expect("free again");
        drop(again);
        let _ = std::fs::remove_file(lock);
        let _ = std::fs::remove_file(other);
    }

    #[cfg(windows)]
    #[test]
    fn a_second_copy_of_the_app_is_kept_out_by_the_lock_file() {
        let lock = std::env::temp_dir().join(format!("editor-whisper-test3-{}.lock", std::process::id()));
        let held = open_exclusive(&lock).expect("first");
        assert!(open_exclusive(&lock).is_err(), "a second program opening the same file is refused");
        drop(held);
        assert!(open_exclusive(&lock).is_ok());
        let _ = std::fs::remove_file(lock);
    }

    #[test]
    fn sheet_programs_follow_free_memory_and_cores() {
        // 720p, plenty of memory and cores: all six.
        assert_eq!(sheet_programs(6, 20, Some(16_000), 1280, 720), 6);
        // Low memory: one.
        assert_eq!(sheet_programs(6, 20, Some(400), 1280, 720), 1);
        // 4K needs about five times the memory of 720p: a computer with 4 GB free gets fewer.
        let hd = sheet_programs(6, 20, Some(3_000), 1280, 720);
        let uhd = sheet_programs(6, 20, Some(3_000), 3840, 2160);
        assert!(uhd < hd, "{uhd} {hd}");
        // Few cores: half of them.
        assert_eq!(sheet_programs(6, 4, Some(16_000), 1280, 720), 2);
        assert_eq!(sheet_programs(6, 1, Some(16_000), 1280, 720), 1);
        // Memory not known: the cores decide.
        assert_eq!(sheet_programs(6, 8, None, 1280, 720), 4);
        assert!(sheet_program_mb(1280, 720) >= 150 && sheet_program_mb(1920, 1080) > 250);
    }
}
