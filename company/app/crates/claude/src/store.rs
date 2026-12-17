//! The small files Claude's side keeps in `<home>/claude`: who may connect, limits, and the receipts.

use std::io::Write;
use std::path::Path;

use editor_messages::Connection;
use serde::{Deserialize, Serialize};

use crate::Receipt;

const CONNECTIONS: &str = "connections.json";
const SETTINGS: &str = "settings.json";
const RECEIPTS: &str = "receipts.jsonl";
/// The program `editor-do` reads this to find the running app.
pub const ENDPOINT: &str = "endpoint.json";

/// What the person can change, in `settings.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Most finished videos Claude may start in one hour.
    pub videos_per_hour: u32,
    /// Claude stops making videos when the disk has less than this free.
    pub min_free_gb: u64,
    /// The bridge to connect to. Nothing is connected while this is empty.
    pub bridge: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            videos_per_hour: 10,
            min_free_gb: 2,
            bridge: None,
        }
    }
}

impl Settings {
    pub fn load(folder: &Path) -> Settings {
        read(&folder.join(SETTINGS)).unwrap_or_default()
    }

    pub fn save(&self, folder: &Path) {
        write(&folder.join(SETTINGS), self);
    }
}

#[derive(Serialize, Deserialize)]
pub struct Endpoint {
    pub port: u16,
    pub secret: String,
    pub pid: u32,
}

pub fn write_endpoint(folder: &Path, endpoint: &Endpoint) {
    write(&folder.join(ENDPOINT), endpoint);
}

pub fn read_connections(folder: &Path) -> Vec<Connection> {
    read(&folder.join(CONNECTIONS)).unwrap_or_default()
}

pub fn write_connections(folder: &Path, all: &[Connection]) {
    write(&folder.join(CONNECTIONS), &all);
}

/// Receipts are only ever added to.
pub fn write_receipt(folder: &Path, receipt: &Receipt) {
    let Ok(line) = serde_json::to_string(receipt) else {
        return;
    };
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join(RECEIPTS));
    // A receipt that cannot be written must not undo the work, but it is not silent: it goes to stderr.
    if let Err(e) = file.and_then(|mut f| writeln!(f, "{line}")) {
        eprintln!("Could not write a receipt: {e}");
    }
}

/// When the videos of the last hour were started, from the receipts, so that restarting the app does
/// not reset the limit.
pub fn recent_exports(folder: &Path) -> Vec<u64> {
    let text = std::fs::read_to_string(folder.join(RECEIPTS)).unwrap_or_default();
    let hour_ago = editor_desk::seconds_now().saturating_sub(3600);
    let receipts = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Receipt>(l).ok());
    receipts
        .filter(|r| r.time >= hour_ago)
        .flat_map(|r| std::iter::repeat_n(r.time, r.videos as usize))
        .collect()
}

/// The changes Claude saved in the last hour, from the receipts, so that restarting does not reset the limit.
pub fn recent_changes(folder: &Path) -> Vec<(u64, usize)> {
    let text = std::fs::read_to_string(folder.join(RECEIPTS)).unwrap_or_default();
    let hour_ago = editor_desk::seconds_now().saturating_sub(3600);
    text.lines()
        .filter_map(|l| serde_json::from_str::<Receipt>(l).ok())
        .filter(|r| r.time >= hour_ago && r.outcome == crate::receipt::Outcome::Changed)
        .map(|r| (r.time, r.commands.len()))
        .collect()
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Written to a second file first, so that a crash never leaves half a file.
fn write<T: Serialize>(path: &Path, value: &T) {
    let draft = path.with_extension("new");
    let done = serde_json::to_vec_pretty(value)
        .map_err(std::io::Error::other)
        .and_then(|bytes| std::fs::write(&draft, bytes))
        .and_then(|()| std::fs::rename(&draft, path));
    if let Err(e) = done {
        eprintln!("Could not write {}: {e}", path.display());
    }
}
