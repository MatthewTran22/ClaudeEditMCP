//! The cache, beside the project in `cache/<media id>-<key>/`. Safe to delete at any time.
//!
//! The key comes from the file's size, changed time and our settings, so a changed file never shows
//! old pictures. Everything is written under a temporary name and renamed, so whatever has its final
//! name is whole.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use editor_core::{Media, MediaId, Ticks};

/// Raised when the way we make things changes, so old files are left behind.
const SETTINGS: u32 = 1;
pub const GIGABYTE: u64 = 1024 * 1024 * 1024;
/// Sound for playing is made in parts of this length.
pub const SOUND_SECONDS: i64 = 60;
/// Sound parts kept for one file: the latest 60 minutes.
pub const SOUND_KEPT: usize = 60;

pub struct Cache {
    pub root: PathBuf,
    pub limit: u64,
}

impl Cache {
    pub fn new(project_folder: &Path) -> Cache {
        let limit = std::env::var("EDITOR_CACHE_GB")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(20);
        Cache {
            root: project_folder.join("cache"),
            limit: limit * GIGABYTE,
        }
    }

    /// The folder of one file. Made on the way. An older folder of the same file, from before it
    /// changed, is removed.
    pub fn folder(&self, media: &Media) -> PathBuf {
        let mut hasher = DefaultHasher::new();
        (&media.fingerprint, modified(&media.path), SETTINGS).hash(&mut hasher);
        let name = format!("{}-{:08x}", media.id.0, hasher.finish() as u32);
        let folder = self.root.join(&name);
        if !folder.exists() {
            self.forget(media.id);
            // A failure shows up as soon as something is written there.
            let _ = std::fs::create_dir_all(&folder);
        }
        folder
    }

    /// Remove every folder of this file.
    pub fn forget(&self, media: MediaId) {
        let prefix = format!("{}-", media.0);
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return;
        };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                // Half removed is fine: it is only a cache.
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    /// Remove the least recently used big files until the cache is under its limit. Never touches
    /// the folders in `keep`. Small things (waves, pictures, words) go last.
    pub fn trim(&self, keep: &[PathBuf]) {
        let mut files = Vec::new();
        walk(&self.root, &mut files);
        let total: u64 = files.iter().map(|f| f.size).sum();
        if total <= self.limit {
            return;
        }
        let rank = |f: &Entry| (f.size < 4 * 1024 * 1024, f.used);
        files.sort_by_key(rank);
        let mut left = total;
        for file in files {
            if left <= self.limit * 9 / 10 {
                break;
            }
            if keep.iter().any(|k| file.path.starts_with(k)) {
                continue;
            }
            if std::fs::remove_file(&file.path).is_ok() {
                left -= file.size;
            }
        }
    }
}

struct Entry {
    path: PathBuf,
    size: u64,
    used: SystemTime,
}

fn walk(folder: &Path, out: &mut Vec<Entry>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            walk(&path, out);
        } else {
            out.push(Entry {
                path,
                size: meta.len(),
                used: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            });
        }
    }
}

fn modified(path: &str) -> u64 {
    let time = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    time.duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Write to a temporary name, then rename.
pub fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temp = temp_name(path);
    std::fs::write(&temp, bytes)?;
    std::fs::rename(&temp, path)
}

pub fn temp_name(path: &Path) -> PathBuf {
    // Two threads may make the same file at once, so each gets a name of its own.
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(format!(".{}-{n}.part", std::process::id()));
    path.with_file_name(name)
}

/// Mark a file as just used, so that it is the last to go.
pub fn touch(path: &Path) {
    if let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

/// How many parts of `SOUND_SECONDS` a file of this length has.
pub fn sound_parts(length: Ticks) -> u32 {
    (length.seconds() / SOUND_SECONDS as f64).ceil().max(1.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_files_go_first_and_kept_folders_stay() {
        let root = std::env::temp_dir().join(format!("editor-cache-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let cache = Cache {
            root: root.clone(),
            limit: 1000,
        };
        let mut files = Vec::new();
        for (i, name) in ["old", "middle", "new"].iter().enumerate() {
            let folder = root.join(format!("{}-aa", i + 1));
            std::fs::create_dir_all(&folder).unwrap();
            let file = folder.join(name);
            std::fs::write(&file, vec![0u8; 600]).unwrap();
            let when = SystemTime::now() - std::time::Duration::from_secs(1000 - i as u64 * 100);
            std::fs::File::options()
                .write(true)
                .open(&file)
                .unwrap()
                .set_modified(when)
                .unwrap();
            files.push(file);
        }
        // 1800 bytes with a limit of 1000: down to 900 means two must go. The kept folder is not touched.
        cache.trim(&[root.join("1-aa")]);
        assert!(files[0].exists(), "kept");
        assert!(!files[1].exists(), "the older of the others goes");
        assert!(!files[2].exists() || cache_total(&root) <= 1000);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn cache_total(root: &Path) -> u64 {
        let mut all = Vec::new();
        walk(root, &mut all);
        all.iter().map(|f| f.size).sum()
    }
}
