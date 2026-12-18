//! An export refuses to start, and stops, when the disk is nearly full. In its own file because the
//! limit is a setting of the whole program.

use std::sync::Arc;
use std::time::Duration;

use editor_core::*;
use editor_desk::Desk;
use editor_media::{MediaRoom, Tools};
use editor_messages::{ExportOrder, ExportSize, JobState};

/// The limit is read from the environment, which a test cannot set safely for itself, so this runs
/// the real test again as a program of its own with the setting in place.
#[test]
fn a_nearly_full_disk_stops_the_export_and_leaves_nothing() {
    let me = std::env::current_exe().expect("exe");
    // No disk has this much free, so every export is refused.
    let out = std::process::Command::new(me)
        .args(["--ignored", "--exact", "inner", "--nocapture"])
        .env("EDITOR_LOWEST_FREE_MB", "999999999")
        .output()
        .expect("run");
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
#[ignore]
fn inner() {
    let folder = std::env::temp_dir().join(format!("editor-media-disk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let (events, _keep) = tokio::sync::broadcast::channel(16);
    let desk = Arc::new(Desk::open(&folder.join("project"), "Test", events).expect("open"));
    let tools = Tools::find();
    let media = MediaRoom::start(desk.clone(), tools.clone());
    let video = folder.join("v.mp4");
    let status = std::process::Command::new(&tools.ffmpeg)
        .args([
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=320x180:r=30:d=3",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&video)
        .status()
        .expect("ffmpeg");
    assert!(status.success());
    let found = media.probe(&video).expect("probe");
    let id = desk
        .edit("Add", &[Command::AddMedia { media: found }])
        .expect("add")
        .made
        .media[0];
    let span = Span {
        from: Ticks::ZERO,
        to: Ticks::from_seconds(2.0),
    };
    desk.edit(
        "Cut",
        &[Command::Insert {
            timeline: TimelineId(1),
            pieces: vec![NewPiece {
                source: Source::Media(id),
                span,
            }],
            at: InsertAt::End,
            slice: None,
        }],
    )
    .expect("insert");
    let out = folder.join("out");
    let order = ExportOrder {
        timelines: vec![TimelineId(1)],
        name: "Full".into(),
        folder: out.to_string_lossy().to_string(),
        size: ExportSize::Preview,
        without_missing: false,
        stretch: None,
        upscale: false,
    };
    let job = media.export(&order).expect("starts");
    let done = media
        .wait_for_job(job, Duration::from_secs(60))
        .expect("ends");
    let JobState::Failed { message } = done.state else {
        panic!("{:?}", done.state)
    };
    assert!(
        message.contains("room on the disk") || message.contains("disk"),
        "{message}"
    );
    let left: Vec<_> = std::fs::read_dir(&out).expect("out").flatten().collect();
    assert!(left.is_empty());
    media.stop();
    let _ = std::fs::remove_dir_all(&folder);
}
