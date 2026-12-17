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
