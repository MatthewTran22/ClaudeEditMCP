//! Exporting a stretch, 1080p, and previews, with real ffmpeg. The test marked `ignore` uses the 2 h 31 min
//! stream: `cargo test -p editor-media --test watching -- --ignored --nocapture`.

use std::path::{Path, PathBuf};
use std::process::Command as Process;
use std::sync::Arc;
use std::time::{Duration, Instant};

use editor_core::*;
use editor_desk::Desk;
use editor_media::{MediaRoom, Tools};
use editor_messages::{ExportOrder, ExportSize, JobState, PreviewState, Stretch};

/// The long test video: the file named by EDITOR_TEST_VIDEO, else Downloads/videoplayback.mp4 in the home folder.
fn stream() -> std::path::PathBuf {
    if let Some(video) = std::env::var_os("EDITOR_TEST_VIDEO") {
        return video.into();
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
    std::path::PathBuf::from(home).join("Downloads").join("videoplayback.mp4")
}

struct Room {
    desk: Arc<Desk>,
    media: Arc<MediaRoom>,
    folder: PathBuf,
    tools: Tools,
}

fn room(name: &str) -> Room {
    let folder =
        std::env::temp_dir().join(format!("editor-watching-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let (events, _) = tokio::sync::broadcast::channel(256);
    let desk = Arc::new(Desk::open(&folder.join("project"), "Test", events).expect("open"));
    let tools = Tools::find();
    let media = MediaRoom::start(desk.clone(), tools.clone());
    Room {
        desk,
        media,
        folder,
        tools,
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        self.media.stop();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Room {
    fn ffmpeg(&self, args: &[&str]) {
        let status = Process::new(&self.tools.ffmpeg)
            .args(["-y", "-v", "error", "-nostdin"])
            .args(args)
            .status()
            .expect("ffmpeg");
        assert!(status.success(), "ffmpeg {args:?}");
    }

    /// 10 seconds, 640x360 at 30 frames: black, white for 0.2 s from the third second, and a 1 kHz tone
    /// for the same 0.2 s. Picture and sound are in step if they are found at the same moment.
    fn flash_and_beep(&self) -> PathBuf {
        let path = self.folder.join("flash.mp4");
        let on = "between(t,3,3.2)";
        self.ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            &format!("color=c=black:s=640x360:r=30:d=10,drawbox=x=0:y=0:w=640:h=360:color=white:t=fill:enable='{on}'"),
            "-f",
            "lavfi",
            "-i",
            &format!("sine=f=1000:r=48000:d=10,volume=0:enable='not({on})'"),
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            path.to_str().unwrap(),
        ]);
        path
    }

    /// A moving picture and a tone, `seconds` long.
    fn long_fixture(&self, seconds: u32) -> PathBuf {
        let path = self.folder.join("long.mp4");
        self.ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            &format!("testsrc2=s=640x360:r=30:d={seconds}"),
            "-f",
            "lavfi",
            "-i",
            &format!("sine=f=330:r=48000:d={seconds}"),
            "-c:v",
            "libx264",
            "-g",
            "30",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
            path.to_str().unwrap(),
        ]);
        path
    }

    fn add(&self, path: &Path) -> MediaId {
        let found = self.media.probe(path).expect("probe");
        let done = self
            .desk
            .edit("Add", &[Command::AddMedia { media: found }])
            .expect("add");
        self.media.new_files(&done.made.media);
        done.made.media[0]
    }

    fn insert(&self, media: MediaId, spans: &[(f64, f64)]) -> TimelineId {
        let t = TimelineId(1);
        let pieces = spans
            .iter()
            .map(|(a, b)| NewPiece {
                source: Source::Media(media),
                span: Span {
                    from: Ticks::from_seconds(*a),
                    to: Ticks::from_seconds(*b),
                },
            })
            .collect();
        self.desk
            .edit(
                "Cuts",
                &[Command::Insert {
                    timeline: t,
                    pieces,
                    at: InsertAt::End,
                    slice: None,
                }],
            )
            .expect("insert");
        t
    }

    fn order(&self, t: TimelineId, size: ExportSize, stretch: Option<Stretch>) -> ExportOrder {
        ExportOrder {
            timelines: vec![t],
            name: "out".into(),
            folder: self.folder.join("out").to_string_lossy().to_string(),
            size,
            without_missing: false,
            stretch,
            upscale: false,
        }
    }

    fn export(&self, order: &ExportOrder) -> PathBuf {
        let job = self.media.export(order).expect("export starts");
        let done = self
            .media
            .wait_for_job(job, Duration::from_secs(900))
            .expect("export ends");
        let JobState::Done {
            file: Some(file), ..
        } = done.state
        else {
            panic!("{:?}", done.state)
        };
        PathBuf::from(file)
    }

    fn probe(&self, file: &Path, entries: &str) -> String {
        let out = Process::new(&self.tools.ffprobe)
            .args([
                "-v",
                "error",
                "-count_packets",
                "-show_entries",
                entries,
                "-of",
                "default=nw=1",
            ])
            .arg(file)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).to_string()
    }

    fn number(&self, file: &Path, stream: &str, key: &str) -> f64 {
        let out = Process::new(&self.tools.ffprobe)
            .args(["-v", "error", "-select_streams", stream])
            .args(["-show_entries", &format!("stream={key}"), "-of", "csv=p=0"])
            .arg(file)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("no {key} on {stream}"))
    }

    /// Integrated loudness in LUFS.
    fn loudness(&self, file: &Path) -> f64 {
        let out = Process::new(&self.tools.ffmpeg)
            .args(["-nostdin", "-i"])
            .arg(file)
            .args(["-af", "ebur128", "-f", "null", "-"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stderr).to_string();
        let summary = text.rsplit("Summary:").next().unwrap();
        summary
            .lines()
            .find_map(|l| l.trim().strip_prefix("I:"))
            .and_then(|l| l.split_whitespace().next()?.parse().ok())
            .unwrap_or_else(|| panic!("no loudness in {summary}"))
    }

    /// When the picture is first bright, and when the sound is first loud, in seconds.
    fn flash_and_beep_times(&self, file: &Path) -> (f64, f64) {
        let picture = Process::new(&self.tools.ffmpeg)
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(file)
            .args(["-vf", "scale=1:1,format=gray", "-f", "rawvideo", "-"])
            .output()
            .unwrap()
            .stdout;
        let frame = picture.iter().position(|v| *v > 128).expect("a flash");
        let sound = Process::new(&self.tools.ffmpeg)
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(file)
            .args(["-vn", "-f", "f32le", "-ar", "48000", "-ac", "1", "-"])
            .output()
            .unwrap()
            .stdout;
        let sample = sound
            .as_chunks::<4>()
            .0
            .iter()
            .position(|b| f32::from_le_bytes(*b).abs() > 0.05)
            .expect("a beep");
        (frame as f64 / 30.0, sample as f64 / 48_000.0)
    }
}

fn frames(a: i64, b: i64) -> Stretch {
    Stretch {
        from: Frames(a),
        to: Frames(b),
    }
}

#[test]
fn an_export_of_a_stretch_has_only_that_stretch_with_picture_and_sound_in_step() {
    let r = room("stretch");
    let video = r.add(&r.flash_and_beep());
    // Two pieces, so that the stretch also crosses a join: 0 to 3.5 s, then 3.5 to 10 s.
    let t = r.insert(video, &[(0.0, 3.5), (3.5, 10.0)]);
    // From 2 s to 5 s of the edit: the flash and beep are at 1 s of the result.
    let file = r.export(&r.order(t, ExportSize::Preview, Some(frames(60, 150))));
    let seen = r.probe(&file, "stream=nb_read_packets,codec_type");
    assert!(seen.contains("nb_read_packets=90"), "{seen}");
    assert!(seen.contains("codec_type=audio"), "{seen}");
    let length = r.number(&file, "v:0", "duration");
    assert!((length - 3.0).abs() < 0.1, "{length}");
    let (picture, sound) = r.flash_and_beep_times(&file);
    assert!((picture - 1.0).abs() < 0.05, "flash at {picture}");
    assert!(
        (picture - sound).abs() < 0.03,
        "flash at {picture}, beep at {sound}"
    );
}

#[test]
fn a_stretch_that_is_not_in_the_edit_is_refused_and_nothing_starts() {
    let r = room("badstretch");
    let video = r.add(&r.long_fixture(10));
    let t = r.insert(video, &[(0.0, 4.0)]);
    for wrong in [
        frames(0, 121),
        frames(-1, 10),
        frames(30, 30),
        frames(60, 30),
    ] {
        let refused = r
            .media
            .export(&r.order(t, ExportSize::Preview, Some(wrong)))
            .expect_err("refused");
        assert_eq!(refused.code, "bad_stretch", "{wrong:?}");
    }
    assert!(
        r.media
            .jobs()
            .iter()
            .all(|j| !matches!(j.kind, editor_messages::JobKind::Export { .. }))
    );
}

#[test]
fn a_1080p_export_has_the_size_length_loudness_and_sound_in_step() {
    let r = room("p1080");
    let video = r.add(&r.flash_and_beep());
    let t = r.insert(video, &[(0.0, 10.0)]);
    // 1080p is a most: a 640x360 recording is not stretched unless the person asks for it.
    let smaller = r.export(&r.order(t, ExportSize::P1080, Some(frames(0, 30))));
    let small = r.probe(&smaller, "stream=width,height");
    assert!(small.contains("width=640") && small.contains("height=360"), "{small}");
    let mut asked = r.order(t, ExportSize::P1080, None);
    asked.upscale = true;
    let file = r.export(&asked);
    // Asked for, a 640x360 recording comes out as 1080p.
    let seen = r.probe(&file, "stream=width,height,nb_read_packets");
    assert!(
        seen.contains("width=1920") && seen.contains("height=1080"),
        "{seen}"
    );
    assert!(seen.contains("nb_read_packets=300"), "{seen}");
    let (video_length, sound_length) = (
        r.number(&file, "v:0", "duration"),
        r.number(&file, "a:0", "duration"),
    );
    assert!((video_length - 10.0).abs() < 0.05, "{video_length}");
    assert!(
        (video_length - sound_length).abs() < 0.06,
        "{video_length} {sound_length}"
    );
    let loud = r.loudness(&file);
    assert!((loud + 14.0).abs() < 1.0, "{loud} LUFS");
    let (picture, sound) = r.flash_and_beep_times(&file);
    assert!(
        (picture - 3.0).abs() < 0.05 && (picture - sound).abs() < 0.03,
        "{picture} {sound}"
    );
}

#[test]
fn a_preview_is_made_once_and_a_changed_edit_gets_a_new_one() {
    let r = room("previews");
    let video = r.add(&r.long_fixture(20));
    let t = r.insert(video, &[(0.0, 4.0), (8.0, 12.0)]);

    let first = r.media.preview(t, None).expect("starts");
    assert!(
        matches!(first.state, PreviewState::Making { .. }),
        "{first:?}"
    );
    assert_eq!(first.stretch, frames(0, 240));
    let done = r
        .media
        .wait_for_preview(&first.key, Duration::from_secs(120))
        .expect("known");
    assert_eq!(done.state, PreviewState::Ready, "{done:?}");
    let file = r
        .media
        .preview_file(&first.key)
        .expect("the video is there");
    let seen = r.probe(&file, "stream=width,height,nb_read_packets");
    assert!(
        seen.contains("height=360") && seen.contains("nb_read_packets=240"),
        "{seen}"
    );
    // It is a cache file, not a finished video.
    assert!(file.starts_with(r.media.cache_folder(video).unwrap().parent().unwrap()));
    assert!(
        r.media
            .jobs()
            .iter()
            .all(|j| !matches!(j.kind, editor_messages::JobKind::Export { .. }))
    );

    // Asked again: the same one, ready at once, and the same file (not made again; using it only touches it).
    let made = std::fs::metadata(&file).unwrap().created().unwrap();
    let again = r.media.preview(t, None).expect("found");
    assert_eq!(
        (again.key.as_str(), &again.state),
        (first.key.as_str(), &PreviewState::Ready)
    );
    assert_eq!(std::fs::metadata(&file).unwrap().created().unwrap(), made);

    // Changed: a new key, and the old key does not turn into the new picture.
    let clips: Vec<ClipId> = r
        .desk
        .now()
        .project
        .timeline(t)
        .unwrap()
        .main
        .iter()
        .map(|c| c.id)
        .collect();
    r.desk
        .edit(
            "Quieter",
            &[Command::ChangeClips {
                clips: vec![clips[1]],
                to: ClipChange {
                    volume: Some(50),
                    ..Default::default()
                },
            }],
        )
        .unwrap();
    let changed = r.media.preview(t, None).expect("starts");
    assert_ne!(changed.key, first.key);
    assert!(
        matches!(changed.state, PreviewState::Making { .. }),
        "{changed:?}"
    );
    let done = r
        .media
        .wait_for_preview(&changed.key, Duration::from_secs(120))
        .unwrap();
    assert_eq!(done.state, PreviewState::Ready, "{done:?}");
}

#[test]
fn only_a_preview_that_exists_is_given_out() {
    let r = room("keys");
    for key in ["", "../x", "..%2Fx", "zz", "0123456789abcdef"] {
        assert!(r.media.preview_file(key).is_none(), "{key}");
    }
    let unknown = r
        .media
        .wait_for_preview("0123456789abcdef", Duration::from_millis(10));
    assert_eq!(unknown.expect_err("unknown").code, "no_such_preview");
}

/// Slow, and it reads the 2 h 31 min stream: how long a 30 second slice takes, and what a 1080p export
/// of the same 30 seconds comes out as.
#[test]
#[ignore]
fn on_the_real_stream_a_30_second_preview_and_a_1080p_export_are_right() {
    let r = room("stream");
    let video = r.add(stream().as_path());
    let t = r.insert(video, &[(600.0, 615.0), (1200.0, 1215.0)]);
    let began = Instant::now();
    let preview = r.media.preview(t, None).expect("starts");
    let done = r
        .media
        .wait_for_preview(&preview.key, Duration::from_secs(300))
        .unwrap();
    eprintln!(
        "30 s preview took {:.1} s: {:?}",
        began.elapsed().as_secs_f64(),
        done.state
    );
    assert_eq!(done.state, PreviewState::Ready);
    let again = Instant::now();
    r.media.preview(t, None).unwrap();
    eprintln!("asked again: {:.3} s", again.elapsed().as_secs_f64());

    let began = Instant::now();
    let file = r.export(&r.order(t, ExportSize::P1080, None));
    eprintln!(
        "1080p export of 30 s took {:.1} s",
        began.elapsed().as_secs_f64()
    );
    eprintln!(
        "{}",
        r.probe(&file, "stream=width,height,nb_read_packets,duration")
    );
    eprintln!("{:.1} LUFS", r.loudness(&file));
}
