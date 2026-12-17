//! The log file in the home folder, for the engine and the page. Small, and it never holds what people
//! say: only what happened, how long it took and why something was refused.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// When the file reaches this size it becomes `editor.old.log` and a new one starts. So the two
/// together never take more than twice this much.
const MOST_BYTES: u64 = 512 * 1024;
/// A line from the page is cut here, so that a page can not fill the disk in one go.
const LONGEST_LINE: usize = 300;

pub struct Log {
    path: PathBuf,
    file: Mutex<Option<(File, u64)>>,
}

impl Log {
    /// `home/log/editor.log`. If it can not be opened nothing is logged, and nothing else suffers.
    pub fn open(home: &Path) -> Log {
        let path = home.join("log").join("editor.log");
        let file = Log::start_file(&path);
        Log {
            path,
            file: Mutex::new(file),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn start_file(path: &Path) -> Option<(File, u64)> {
        std::fs::create_dir_all(path.parent()?).ok()?;
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()?;
        let size = file.metadata().map_or(0, |m| m.len());
        Some((file, size))
    }

    /// One line. `who` is "engine", "page", "window".
    pub fn write(&self, who: &str, level: &str, text: &str) {
        let text: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take(LONGEST_LINE)
            .collect();
        let line = format!(
            "{} {:<5} {who}: {text}\n",
            now_as_text(),
            level.to_uppercase().chars().take(5).collect::<String>()
        );
        let mut inside = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        if inside.as_ref().is_some_and(|(_, size)| *size >= MOST_BYTES) {
            // Close first: Windows will not rename an open file.
            *inside = None;
            let _ = std::fs::rename(&self.path, self.path.with_file_name("editor.old.log"));
            *inside = Log::start_file(&self.path);
        }
        if let Some((file, size)) = inside.as_mut()
            && file.write_all(line.as_bytes()).is_ok()
        {
            *size += line.len() as u64;
        }
    }
}

/// "2026-12-16 14:03:09.512" in UTC, without a library for dates.
fn now_as_text() -> String {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let (days, rest) = (since.as_secs() / 86_400, since.as_secs() % 86_400);
    let (year, month, day) = civil_from_days(days as i64);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}.{:03}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60,
        since.subsec_millis()
    )
}

/// Days since 1970-01-01 to a date (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_right() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_438), (2025, 12, 16));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }

    #[test]
    fn stays_small_and_cuts_long_lines() {
        let home = std::env::temp_dir().join(format!("editor-log-test-{}", std::process::id()));
        let log = Log::open(&home);
        let long = "x".repeat(10_000);
        for _ in 0..4000 {
            log.write("page", "info", &long);
        }
        let size =
            |name: &str| std::fs::metadata(home.join("log").join(name)).map_or(0, |m| m.len());
        assert!(size("editor.log") <= MOST_BYTES + 400);
        assert!(size("editor.old.log") > 0, "the full file was set aside");
        assert!(size("editor.old.log") <= MOST_BYTES + 400);
        let _ = std::fs::remove_dir_all(&home);
    }
}
