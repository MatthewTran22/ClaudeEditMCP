//! What a file is, before it joins the project.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use editor_core::{Media, MediaId, MediaKind, Rate, Refused, Ticks, refused};
use serde_json::Value;

use crate::tools::{Tools, run};

pub fn probe(tools: &Tools, path: &Path) -> Result<Media, Refused> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let unreadable = || {
        refused(
            "cannot_read",
            format!("Can't read {name}. Use video, images or sound."),
        )
    };
    // Windows device names such as CON or COM1 are not files: opening one waits for input forever.
    // Anything that is not a plain file is refused before a program is started on it.
    if is_device_name(path) || !std::fs::metadata(path).is_ok_and(|m| m.is_file()) {
        return Err(unreadable());
    }
    let mut command = tools.ffprobe();
    command
        .args([
            "-v",
            "error",
            "-show_streams",
            "-show_format",
            "-of",
            "json",
        ])
        .arg(path);
    let seen: Value = serde_json::from_slice(&run(command).map_err(|_| unreadable())?)
        .map_err(|_| unreadable())?;
    let kind = kind_of(&seen).ok_or_else(unreadable)?;
    let fingerprint = fingerprint(path).map_err(|_| unreadable())?;
    Ok(Media {
        id: MediaId(0),
        name,
        path: path.to_string_lossy().to_string(),
        fingerprint,
        kind,
        word_fixes: Vec::new(),
    })
}

fn kind_of(seen: &Value) -> Option<MediaKind> {
    let streams = seen["streams"].as_array()?;
    let of_type = |kind: &str| {
        streams
            .iter()
            .find(|s| s["codec_type"] == kind && s["disposition"]["attached_pic"] != 1)
    };
    let length = seen["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse().ok())
        .map(Ticks::from_seconds)
        .filter(|l| l.0 > 0);
    let has_sound = of_type("audio").is_some();
    let Some(video) = of_type("video") else {
        return has_sound.then_some(MediaKind::Sound { length: length? });
    };
    let (mut width, mut height) = (
        video["width"].as_u64()? as u32,
        video["height"].as_u64()? as u32,
    );
    let turned = video["side_data_list"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| d["rotation"].as_f64())
        .any(|r| (r.abs() - 90.0).abs() < 1.0);
    if turned {
        (width, height) = (height, width);
    }
    let format = seen["format"]["format_name"].as_str().unwrap_or("");
    let still = format.ends_with("_pipe")
        || format == "image2"
        || (format.starts_with("webp") && length.is_none());
    Some(match length {
        Some(length) if format == "gif" => MediaKind::Loop {
            length,
            width,
            height,
        },
        Some(length) if !still => MediaKind::Video {
            length,
            rate: rate_of(video),
            width,
            height,
            has_sound,
        },
        _ => MediaKind::Image { width, height },
    })
}

/// The average frame rate, moved to the nearest common one: phones write rates such as 29.83.
fn rate_of(video: &Value) -> Rate {
    let read = |name: &str| {
        let (top, bottom) = video[name].as_str()?.split_once('/')?;
        let (top, bottom): (f64, f64) = (top.parse().ok()?, bottom.parse().ok()?);
        (top > 0.0 && bottom > 0.0).then_some(top / bottom)
    };
    let seen = read("avg_frame_rate")
        .or_else(|| read("r_frame_rate"))
        .unwrap_or(30.0);
    let common = [
        (24000, 1001),
        (24, 1),
        (25, 1),
        (30000, 1001),
        (30, 1),
        (48, 1),
        (50, 1),
        (60000, 1001),
        (60, 1),
        (120, 1),
    ];
    let rates = common.map(|(frames, seconds)| Rate { frames, seconds });
    let far = |r: &Rate| (r.frames as f64 / r.seconds as f64 - seen).abs();
    rates
        .into_iter()
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .unwrap_or(Rate::THIRTY)
}

/// Size and a hash of the first and last megabyte. Reading all of a 2.5 hour file would take too long.
pub fn fingerprint(path: &Path) -> std::io::Result<String> {
    const PART: u64 = 1024 * 1024;
    let mut file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    let mut hasher = DefaultHasher::new();
    let mut bytes = Vec::new();
    Read::by_ref(&mut file).take(PART).read_to_end(&mut bytes)?;
    file.seek(SeekFrom::Start(size.saturating_sub(PART)))?;
    file.take(PART).read_to_end(&mut bytes)?;
    bytes.hash(&mut hasher);
    Ok(format!("{size}-{:016x}", hasher.finish()))
}

/// True if the file on disk is not the one that was imported. Only the size is looked at, which costs
/// nothing, so it is fine to ask often. A file that is not there is "missing", not "changed".
pub fn size_changed(media: &Media) -> bool {
    let Ok(now) = std::fs::metadata(&media.path) else {
        return false;
    };
    let was = media
        .fingerprint
        .split('-')
        .next()
        .and_then(|s| s.parse::<u64>().ok());
    was.is_some_and(|was| was != now.len())
}

/// The careful check, for export: size and the first and last megabyte. Reads 2 MB, so not for polling.
pub fn content_changed(media: &Media) -> bool {
    match fingerprint(Path::new(&media.path)) {
        Ok(now) => now != media.fingerprint,
        Err(_) => false,
    }
}

/// CON, PRN, AUX, NUL, COM1 to COM9, LPT1 to LPT9 (with any extension, in any case) mean a device on Windows.
fn is_device_name(path: &Path) -> bool {
    let Some(last) = path.file_name().map(|n| n.to_string_lossy().to_uppercase()) else {
        return false;
    };
    let stem = last.split('.').next().unwrap_or("").trim_end();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|n| n.len() == 1 && n != "0" && n.chars().all(|c| c.is_ascii_digit()))
    };
    matches!(stem, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || numbered("COM")
        || numbered("LPT")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_names_are_not_files() {
        for name in [
            "CON",
            "con",
            "NUL.mp4",
            "COM1",
            "lpt9.wav",
            "C:\\x\\AUX.txt",
            "PRN ",
        ] {
            assert!(is_device_name(Path::new(name)), "{name}");
        }
        for name in ["console.mp4", "COM0", "COM10", "video.mp4", "a.con"] {
            assert!(!is_device_name(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn probing_a_device_name_answers_at_once() {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let answer = probe(&Tools::find(), Path::new("CON"));
            let _ = sender.send(answer.err().map(|e| e.code));
        });
        let answer = receiver.recv_timeout(std::time::Duration::from_secs(10));
        assert_eq!(answer, Ok(Some("cannot_read".to_string())));
    }
}
