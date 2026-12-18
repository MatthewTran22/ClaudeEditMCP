//! Addresses of pictures, sound and video. Media is asked for by id, never by path.

use editor_core::{Frames, MediaId, Ticks, TimelineId};

pub const API: &str = "/api";
pub const EVENTS: &str = "/events";
/// `POST /upload?name=cat.png` with the bytes. Only for pasted pictures and for a normal browser, where
/// the page never learns the path of a file. Answers with the path of the copy, as JSON.
pub const UPLOAD: &str = "/upload";
/// `POST /text` with a `TextPicture` as JSON. Answers with a PNG.
pub const TEXT: &str = "/text";

/// The file itself, in parts.
pub fn original(media: MediaId) -> String {
    format!("/media/{}/original", media.0)
}

/// Window `number` of a long video: a copy of `WINDOW_SECONDS` plus `WINDOW_OVERLAP` of it that starts at
/// second `number * WINDOW_SECONDS` of the file, made on the first ask (about half a second). 404 if it cannot
/// be made: then play the original. A video element that opens the whole of a long file holds about
/// 190 MB for the browser's index of it; a window holds a few.
pub fn window(media: MediaId, number: u32) -> String {
    format!("/media/{}/window/{number}", media.0)
}

/// A window starts every this many seconds of the file, and runs `WINDOW_OVERLAP` past the next start.
pub const WINDOW_SECONDS: i64 = 120;
pub const WINDOW_OVERLAP: i64 = 30;
/// Files shorter than this many seconds are played as they are.
pub const LONG_FILE_SECONDS: f64 = 3600.0;

/// One piece of the preview copy, `PIECE_SECONDS` long. 404 until it is made.
pub fn piece(media: MediaId, number: u32) -> String {
    format!("/media/{}/piece/{number}", media.0)
}

/// One exact picture as JPEG, this many pixels wide.
pub fn still(media: MediaId, at: Ticks, width: u32) -> String {
    format!("/media/{}/still?at={}&width={width}", media.0, at.0)
}

/// A sheet of `SHEET` small pictures as JPEG, side by side, one every `THUMB_SECONDS`. 404 until made.
pub fn thumbs(media: MediaId, sheet: u32) -> String {
    format!("/media/{}/thumbs/{sheet}", media.0)
}

pub const THUMB_SECONDS: u32 = 5;
/// Pictures on one sheet. Each is `THUMB_WIDTH` x `THUMB_HEIGHT`, with black bars if it has another shape.
pub const SHEET: u32 = 20;
pub const THUMB_WIDTH: u32 = 96;
pub const THUMB_HEIGHT: u32 = 54;

/// Sound wave as bytes 0 to 255, one for each stretch of `10 ms x 4^level`: the loudest point in it.
/// Shorter than the file while it is still being made.
pub fn wave(media: MediaId, level: u32) -> String {
    format!("/media/{}/wave/{level}", media.0)
}

pub const WAVE_LEVELS: u32 = 7;

/// The finished sound of a timeline: 48 kHz stereo, 32 bit floats, little endian. `version` is the
/// version of the project, so that the page never plays sound from before an edit.
pub fn sound(timeline: TimelineId, version: u64, from: Frames, samples: u32) -> String {
    format!(
        "/sound/{}?version={version}&from={}&samples={samples}",
        timeline.0, from.0
    )
}

pub const SAMPLE_RATE: u32 = 48_000;

/// A finished video, in parts like `original`. Only files that an export of this project made are served.
pub fn finished(id: u32) -> String {
    format!("/finished/{id}")
}

/// A preview from `Request::Preview`, in parts like `original`. 404 until it is ready.
pub fn preview(key: &str) -> String {
    format!("/preview/{key}")
}
