//! The sounds that come with the app, in `sounds/` with a `list.json`. Read at every start, so the list
//! holds each length and fingerprint: looking at the files again would take too long.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use editor_core::{LibrarySound, Media, MediaId, MediaKind, Ticks};
use serde::{Deserialize, Serialize};

use crate::tools::Tools;

/// One line of `list.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub file: String,
    pub name: String,
    pub good_for: String,
    pub credit: String,
    /// Seconds after the start where the hit comes.
    pub hit: f64,
    /// Seconds.
    pub length: f64,
    pub fingerprint: String,
}

/// Where the sounds are: EDITOR_SOUNDS, else beside the program, else where they were built from.
pub fn folder() -> PathBuf {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("sounds")))
        .filter(|p| p.join("list.json").exists());
    std::env::var_os("EDITOR_SOUNDS")
        .map(PathBuf::from)
        .or(beside)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sounds"))
}

pub fn library_sounds(_tools: &Tools) -> Arc<Vec<LibrarySound>> {
    Arc::new(read(&folder()))
}

pub fn read(folder: &Path) -> Vec<LibrarySound> {
    let Ok(text) = std::fs::read_to_string(folder.join("list.json")) else {
        return Vec::new();
    };
    let Ok(entries) = serde_json::from_str::<Vec<Entry>>(&text) else {
        return Vec::new();
    };
    entries
        .into_iter()
        .map(|e| LibrarySound {
            good_for: e.good_for,
            credit: e.credit,
            hit: Ticks::from_seconds(e.hit),
            media: Media {
                id: MediaId(0),
                name: e.name.clone(),
                path: folder.join(&e.file).to_string_lossy().to_string(),
                fingerprint: e.fingerprint,
                kind: MediaKind::Sound {
                    length: Ticks::from_seconds(e.length),
                },
                word_fixes: Vec::new(),
            },
            name: e.name,
        })
        .collect()
}

/// What each sound is good for, in the words someone would search with. Only used to write `list.json`:
/// `cargo test -p editor-media make_the_list -- --ignored`.
#[cfg(test)]
pub const ABOUT: &[(&str, &str, &str, bool)] = &[
    (
        "whoosh",
        "a fast move, a cut to something new, a push in, text flying in",
        "Made for this app",
        false,
    ),
    (
        "snap_zoom_hit",
        "a sudden snap zoom, a punch, a surprise",
        "Made for this app, with explosion2 by EZduzziteh (CC0)",
        false,
    ),
    (
        "deep_boom",
        "a big dramatic hit, a reveal, something huge landing",
        "Made for this app, with explosion1 by EZduzziteh and a sound by NenadSimic (CC0)",
        false,
    ),
    (
        "record_scratch",
        "a sudden stop, an awkward moment, wait what",
        "Scratched from James Scott, Ragtime Betty (1909), recording by Gnissah (public domain)",
        false,
    ),
    (
        "vinyl_stop",
        "everything winding down, a plan falling apart, a slow stop",
        "Slowed from James Scott, Ragtime Betty (1909) (public domain)",
        false,
    ),
    (
        "ding",
        "a point scored, a correct answer, a small good thing",
        "bell_ding4 by PWL (CC0), sped up",
        false,
    ),
    (
        "cash_register",
        "money, a deal, a donation, a sale",
        "Made for this app, with sounds by PWL and Spring Spring (CC0)",
        false,
    ),
    (
        "crickets",
        "nobody laughed, an awkward silence, a joke that did not land",
        "Wolfgang_ (CC0)",
        false,
    ),
    (
        "heartbeat",
        "tension, fear, waiting for something to happen",
        "heartbeat_slow by bart (CC0), processed",
        false,
    ),
    (
        "sting_organ",
        "a dramatic warning, doom, a villain, a very serious moment",
        "Bach, Toccata and Fugue BWV 565, played by Ashtar Moira (public domain)",
        false,
    ),
    (
        "sting_dun_dun_dun",
        "a shocking discovery, a bad turn, dramatic doom",
        "Made for this app",
        false,
    ),
    (
        "bed_light_ragtime",
        "light funny music under talking, a comic scene, a calm joke",
        "James Scott, Ragtime Betty (1909), recording by Gnissah (public domain)",
        true,
    ),
    (
        "bed_solemn_funeral",
        "solemn music, a sad or mock serious moment, a funeral",
        "Chopin, Funeral March, from Musopen (CC0)",
        true,
    ),
    (
        "scream_fall",
        "someone falling, a crash coming, a plane going down",
        "Wilhelm scream (1951), slowed (CC0)",
        false,
    ),
    (
        "sad_trombone",
        "failure, a letdown, a joke at the speaker's cost",
        "Made for this app",
        false,
    ),
    (
        "seatbelt_chime",
        "a plane or a flight, a notice, an announcement",
        "Made for this app",
        false,
    ),
    (
        "cockpit_alarm",
        "alarm, danger, something wrong, emergency",
        "Made for this app",
        false,
    ),
    (
        "drum_roll_hit",
        "building up to a punchline, a reveal, suspense and then a hit",
        "Made for this app",
        false,
    ),
    (
        "ba_dum_tss",
        "a joke just landed, a pun, a punchline",
        "Made for this app",
        false,
    ),
    (
        "riser",
        "rising tension before something happens, a build up",
        "Made for this app",
        false,
    ),
];

/// Writes `list.json` for the files in a folder: length, the moment of the hit, and the fingerprint.
#[cfg(test)]
pub fn build_list(folder: &Path, tools: &Tools) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    for (name, good_for, credit, is_bed) in ABOUT {
        let file = format!("{name}.wav");
        let path = folder.join(&file);
        let mut command = tools.ffmpeg();
        command
            .arg("-i")
            .arg(&path)
            .args(["-ac", "1", "-ar", "8000", "-f", "s16le", "-"]);
        let bytes = crate::tools::run(command).map_err(|e| format!("{file}: {e}"))?;
        let samples: Vec<i16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect();
        let length = samples.len() as f64 / 8000.0;
        // The hit is the loudest 20 ms. Music has none: it simply starts.
        let hit = if *is_bed {
            0.0
        } else {
            let energy: Vec<f64> = samples
                .chunks(160)
                .map(|c| c.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>())
                .collect();
            let loudest = energy
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map_or(0, |(i, _)| i);
            (loudest as f64 * 0.02 * 100.0).round() / 100.0
        };
        let fingerprint = crate::probe::fingerprint(&path).map_err(|e| format!("{file}: {e}"))?;
        entries.push(Entry {
            file,
            name: name.to_string(),
            good_for: good_for.to_string(),
            credit: credit.to_string(),
            hit,
            length: (length * 1000.0).round() / 1000.0,
            fingerprint,
        });
    }
    let text = serde_json::to_string_pretty(&entries).map_err(|e| e.to_string())?;
    std::fs::write(folder.join("list.json"), text).map_err(|e| e.to_string())?;
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run once when the sounds change: `cargo test -p editor-media make_the_list -- --ignored`.
    #[test]
    #[ignore]
    fn make_the_list() {
        let entries = build_list(&folder(), &Tools::find()).unwrap_or_default();
        assert_eq!(entries.len(), ABOUT.len());
    }

    #[test]
    fn every_sound_is_listed_and_exists() {
        let sounds = read(&folder());
        assert_eq!(
            sounds.len(),
            ABOUT.len(),
            "list.json is missing or out of date"
        );
        for s in &sounds {
            assert!(Path::new(&s.media.path).exists(), "{}", s.name);
            assert!(s.media.kind.length().is_some_and(|l| l.0 > 0));
            assert!(s.hit <= s.media.kind.length().unwrap_or_default());
        }
    }
}
