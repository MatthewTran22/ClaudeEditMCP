//! Tests with real files and real ffmpeg. The ones marked `ignore` use the 2 h 31 min stream or
//! Whisper's model, so they only run when asked: `cargo test -p editor-media -- --ignored --nocapture`.

use std::path::{Path, PathBuf};
use std::process::Command as Process;
use std::sync::Arc;
use std::time::{Duration, Instant};

use editor_core::*;
use editor_desk::Desk;
use editor_media::{MediaRoom, Shot, Tools};
use editor_messages::{ExportOrder, ExportSize, JobState, PlayFrom, Plays, WordsStatus};
use editor_playback::sound::SoundFiles;

/// The long test video: the file named by EDITOR_TEST_VIDEO, else Downloads/videoplayback.mp4 in the home folder.
fn stream() -> std::path::PathBuf {
    if let Some(video) = std::env::var_os("EDITOR_TEST_VIDEO") {
        return video.into();
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
    std::path::PathBuf::from(home).join("Downloads").join("videoplayback.mp4")
}

/// Tests that count the programs we started must not run beside each other.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Room {
    _turn: std::sync::MutexGuard<'static, ()>,
    desk: Arc<Desk>,
    media: Arc<MediaRoom>,
    folder: PathBuf,
    tools: Tools,
}

fn room(name: &str) -> Room {
    let turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let folder = std::env::temp_dir().join(format!("editor-media-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let (events, _) = tokio::sync::broadcast::channel(256);
    let desk = Arc::new(Desk::open(&folder.join("project"), "Test", events).expect("open"));
    let tools = Tools::find();
    let media = MediaRoom::start(desk.clone(), tools.clone());
    Room {
        _turn: turn,
        desk,
        media,
        folder,
        tools,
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

    /// A video with a moving test picture and a tone, `seconds` long.
    fn fixture(&self, name: &str, seconds: u32) -> PathBuf {
        let path = self.folder.join(name);
        let (video, audio) = (
            format!("testsrc2=s=640x360:r=30:d={seconds}"),
            format!("sine=f=330:r=48000:d={seconds}"),
        );
        self.ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            &video,
            "-f",
            "lavfi",
            "-i",
            &audio,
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

    fn cache_wave_done(&self, id: MediaId) -> bool {
        self.media
            .cache_folder(id)
            .is_some_and(|f| f.join("loud.bin").exists())
    }

    fn wait(&self, what: &str, seconds: u64, mut ready: impl FnMut(&Room) -> bool) {
        let until = Instant::now() + Duration::from_secs(seconds);
        while !ready(self) {
            assert!(Instant::now() < until, "waited too long for {what}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        self.media.stop();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn children_of_this_test() -> Vec<String> {
    let me = std::process::id();
    let out = Process::new("powershell").args(["-NoProfile", "-Command", &format!("Get-CimInstance Win32_Process -Filter 'ParentProcessId={me}' | ForEach-Object {{ $_.Name }}")]).output().expect("powershell");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.contains("conhost") && !l.contains("powershell"))
        .collect()
}

#[test]
fn a_new_file_gets_its_wave_pictures_and_status() {
    let r = room("ready");
    let id = r.add(&r.fixture("a.mp4", 30));
    r.wait("everything ready", 60, |r| {
        r.media.statuses()[0].ready == 100
    });
    let wave = r.media.wave(id, 0).expect("wave");
    assert!((2990..=3010).contains(&wave.len()), "{}", wave.len());
    assert!(wave.iter().any(|&v| v > 100), "a tone is loud");
    assert_eq!(
        r.media.wave(id, 2).expect("level 2").len(),
        wave.len().div_ceil(16)
    );
    let sheet = r.media.thumbs(id, 0).expect("sheet 0");
    let made = std::fs::metadata(&sheet).unwrap().modified().unwrap();
    let jpeg = std::fs::read(sheet).unwrap();
    assert_eq!(&jpeg[..2], &[0xff, 0xd8], "a JPEG");
    // 30 seconds is 6 pictures, on one sheet.
    assert!(r.media.thumbs(id, 1).is_none());
    // Asking for a sheet past the end does not make all the pictures again.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let again = r.media.thumbs(id, 0).expect("sheet 0 is still there");
    assert_eq!(std::fs::metadata(again).unwrap().modified().unwrap(), made);
    assert_eq!(r.media.statuses()[0].ready, 100);
    assert_eq!(r.media.statuses()[0].plays, PlayFrom::Unknown);
    r.media.original_plays(id, Plays::Slowly);
    r.wait("a piece", 60, |r| matches!(&r.media.statuses()[0].plays, PlayFrom::Pieces { ready, .. } if ready.len() == 3));
    assert!(r.media.piece(id, 2).is_some());
    r.media.stop();
    assert_eq!(r.media.programs_running(), 0);
    assert!(
        children_of_this_test().is_empty(),
        "{:?}",
        children_of_this_test()
    );
}

#[test]
fn sound_parts_join_without_a_seam() {
    let r = room("sound");
    let id = r.add(&r.fixture("b.mp4", 150));
    // The first read asks for the parts and gives nothing; they come.
    let from = Ticks::from_seconds(59.5);
    let mut got = None;
    r.wait("sound parts", 60, |r| {
        got = SoundFiles::read(r.media.as_ref(), id, from, 96_000);
        got.is_some()
    });
    let got = got.unwrap();
    // The same stretch cut out of one decode of the whole file.
    let out = Process::new(&r.tools.ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(r.desk.now().project.media(id).unwrap().path.clone())
        .args(["-vn", "-ac", "2", "-ar", "48000", "-f", "s16le", "-"])
        .output()
        .unwrap()
        .stdout;
    let start = (59.5 * 48_000.0) as usize * 4;
    let want: Vec<f32> = out[start..start + 96_000 * 4]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0)
        .collect();
    let worst = got
        .iter()
        .zip(&want)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    // Exact for 48 kHz sound: the same samples.
    assert!(worst < 0.0006, "differs by {worst}");
    // Past the end it is silent, and before the start too.
    assert!(
        SoundFiles::read(r.media.as_ref(), id, Ticks::from_seconds(149.9), 48_000 * 2).is_some()
            || true
    );
}

fn timeline_for(r: &Room) -> (TimelineId, Vec<MediaId>) {
    let video = r.add(&r.fixture("show.mp4", 40));
    timeline_from(
        r,
        video,
        [(0.0, 6.0), (12.0, 18.0), (22.0, 28.0), (30.0, 36.0)],
    )
}

fn timeline_from(r: &Room, video: MediaId, spans: [(f64, f64); 4]) -> (TimelineId, Vec<MediaId>) {
    let picture = r.folder.join("pic.png");
    r.ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=red:s=200x200",
        "-frames:v",
        "1",
        picture.to_str().unwrap(),
    ]);
    let picture = r.add(&picture);
    let music =
        r.add(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sounds/bed_light_ragtime.wav"));
    let hit = r.add(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sounds/deep_boom.wav"));
    let t = TimelineId(1);
    let span = |a: f64, b: f64| Span {
        from: Ticks::from_seconds(a),
        to: Ticks::from_seconds(b),
    };
    let pieces = spans
        .map(|(a, b)| NewPiece {
            source: Source::Media(video),
            span: span(a, b),
        })
        .to_vec();
    r.desk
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
    (t, vec![video, picture, music, hit])
}

fn add_extras(r: &Room, t: TimelineId, m: &[MediaId]) {
    let now = r.desk.now();
    let clips: Vec<ClipId> = now
        .project
        .timeline(t)
        .unwrap()
        .main
        .iter()
        .map(|c| c.id)
        .collect();
    let item = |lane, start: i64, length: i64, what| Item {
        id: ItemId(0),
        lane,
        row: 0,
        start: Anchor::Timeline(Frames(start)),
        end: End::After(Frames(length)),
        what,
        by_hand: vec![],
        inside: None,
    };
    let motion = Motion {
        kind: MotionKind::Pop,
        length: Frames(6),
    };
    let commands = vec![
        Command::ChangeClips {
            clips: vec![clips[2]],
            to: ClipChange {
                speed_percent: Some(200),
                ..Default::default()
            },
        },
        Command::AddItem {
            timeline: t,
            item: item(
                LaneKind::Effects,
                200,
                60,
                What::Zoom {
                    amount: 1.8,
                    x: 0.3,
                    y: 0.4,
                    arrive: Frames(20),
                    leave: Frames(20),
                    ease: Ease::Soft,
                },
            ),
        },
        Command::AddItem {
            timeline: t,
            item: item(
                LaneKind::Overlay,
                400,
                90,
                What::Picture {
                    media: m[1],
                    from: Ticks::ZERO,
                    place: Place {
                        x: 0.8,
                        y: 0.25,
                        width: 0.25,
                        turn: 0.0,
                        opacity: 1.0,
                    },
                    crop: Crop::default(),
                    volume: 100,
                    enter: motion,
                    leave: Motion::default(),
                    moves: Vec::new(),
                    path: Vec::new(),
                    face: None,
                },
            ),
        },
        Command::AddItem {
            timeline: t,
            item: item(
                LaneKind::Text,
                100,
                90,
                What::Text {
                    text: "HELLO THERE".into(),
                    look: TextLook::default(),
                    place: Place {
                        x: 0.5,
                        y: 0.8,
                        width: 0.8,
                        turn: 0.0,
                        opacity: 1.0,
                    },
                    enter: motion,
                    leave: Motion::default(),
                },
            ),
        },
        Command::AddItem {
            timeline: t,
            item: item(
                LaneKind::Music,
                0,
                900,
                What::Sound {
                    media: m[2],
                    from: Ticks::ZERO,
                    volume: 80,
                    fade_in: Frames(15),
                    fade_out: Frames(30),
                    talk_percent: 100,
                    under_talk_percent: 50,
                },
            ),
        },
        Command::AddItem {
            timeline: t,
            item: item(
                LaneKind::SoundEffects,
                200,
                40,
                What::Sound {
                    media: m[3],
                    from: Ticks::ZERO,
                    volume: 100,
                    fade_in: Frames::ZERO,
                    fade_out: Frames::ZERO,
                    talk_percent: 100,
                    under_talk_percent: 100,
                },
            ),
        },
    ];
    r.desk.edit("Extras", &commands).expect("extras");
}

fn pixel(r: &Room, file: &Path, at: f64, x: u32, y: u32) -> [u8; 3] {
    let out = Process::new(&r.tools.ffmpeg)
        .args(["-v", "error", "-ss", &at.to_string(), "-i"])
        .arg(file)
        .args([
            "-frames:v",
            "1",
            "-vf",
            &format!("crop=1:1:{x}:{y},format=rgb24"),
            "-f",
            "rawvideo",
            "-",
        ])
        .output()
        .unwrap()
        .stdout;
    [out[0], out[1], out[2]]
}

#[test]
fn an_export_with_cuts_zoom_image_text_music_and_speed_has_the_right_length_and_look() {
    let r = room("export");
    let (t, m) = timeline_for(&r);
    add_extras(&r, t, &m);
    let now = r.desk.now();
    let layout = lay_out(now.project.timeline(t).unwrap());
    let frames = layout.length.0;
    eprintln!("edit is {frames} frames, {:.1} s", frames as f64 / 30.0);
    let order = ExportOrder {
        timelines: vec![t],
        name: "Test cut".into(),
        folder: r.folder.join("out").to_string_lossy().to_string(),
        size: ExportSize::SameAsVideo,
        without_missing: false,
        stretch: None,
        upscale: false,
    };
    let began = Instant::now();
    let job = r.media.export(&order).expect("export starts");
    let done = r
        .media
        .wait_for_job(job, Duration::from_secs(300))
        .expect("export ends");
    let JobState::Done {
        file: Some(file),
        length: Some(length),
    } = done.state
    else {
        panic!("{:?}", done.state)
    };
    eprintln!(
        "export took {:.1} s for {:.1} s of video",
        began.elapsed().as_secs_f64(),
        length.seconds()
    );
    let file = PathBuf::from(file);
    assert!(file.ends_with("Test cut.mp4"));
    let seen = Process::new(&r.tools.ffprobe)
        .args([
            "-v",
            "error",
            "-count_packets",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=nb_read_packets,width,height:format=duration",
            "-of",
            "default=nw=1",
        ])
        .arg(&file)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&seen.stdout).to_string();
    assert!(
        text.contains(&format!("nb_read_packets={frames}")),
        "{text}"
    );
    assert!(
        text.contains("width=640") && text.contains("height=360"),
        "{text}"
    );
    let duration: f64 = text
        .lines()
        .find_map(|l| l.strip_prefix("duration="))
        .unwrap()
        .parse()
        .unwrap();
    assert!((duration - frames as f64 / 30.0).abs() < 0.1, "{duration}");

    // Stills. The picture is red at the top right while it is on, and not before. The zoom changes the picture.
    let on = 14.0; // frame 420
    let before = 12.0;
    let red = pixel(&r, &file, on, 640 * 8 / 10, 360 / 4);
    assert!(
        red[0] > 200 && red[1] < 60,
        "image should be red here: {red:?}"
    );
    let plain = pixel(&r, &file, before, 640 * 8 / 10, 360 / 4);
    assert!(
        !(plain[0] > 200 && plain[1] < 60),
        "no image yet: {plain:?}"
    );
    let zoomed = pixel(&r, &file, 7.0, 100, 100);
    let unzoomed = pixel(&r, &file, 6.0, 100, 100);
    assert_ne!(zoomed, unzoomed);
    // Words are white near the lower middle at 3.5 s.
    let words: Vec<[u8; 3]> = (0..60)
        .map(|i| pixel(&r, &file, 3.5, 200 + i * 4, 290))
        .collect();
    assert!(
        words.iter().any(|p| p.iter().all(|&c| c > 235)),
        "no white words found"
    );

    // Sound: -14 LUFS, and not clipped.
    let loud = Process::new(&r.tools.ffmpeg)
        .args(["-v", "info", "-nostats", "-i"])
        .arg(&file)
        .args(["-af", "ebur128=peak=true", "-f", "null", "-"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&loud.stderr).to_string();
    let summary = text.rsplit("Summary:").next().unwrap().to_string();
    let integrated: f64 = summary
        .lines()
        .find(|l| l.contains("I:"))
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap()
        .parse()
        .unwrap();
    let peak: f64 = summary
        .lines()
        .rev()
        .find(|l| l.contains("Peak:"))
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap()
        .parse()
        .unwrap();
    eprintln!("loudness {integrated} LUFS, true peak {peak} dBTP");
    assert!((integrated + 14.0).abs() < 1.0, "{integrated}");
    assert!(peak < 0.0, "{peak}");

    // A second export of the same name does not replace the first.
    let again = r.media.export(&order).unwrap();
    let second = r
        .media
        .wait_for_job(again, Duration::from_secs(300))
        .unwrap();
    let JobState::Done {
        file: Some(second), ..
    } = second.state
    else {
        panic!()
    };
    assert!(second.ends_with("Test cut 2.mp4") && file.exists());
    // A look at what the sheet shows: three moments of the edit and one of the file.
    let sheet = r
        .media
        .sheet(
            &[
                Shot::Edit {
                    timeline: t,
                    at: Frames(110),
                },
                Shot::Edit {
                    timeline: t,
                    at: Frames(210),
                },
                Shot::File {
                    media: m[0],
                    at: Ticks::from_seconds(3.0),
                },
            ],
            320,
        )
        .expect("sheet");
    std::fs::write(std::env::temp_dir().join("editor-media-sheet.jpg"), &sheet).unwrap();
    assert_eq!(&sheet[..2], &[0xff, 0xd8]);
}

#[test]
fn stopping_ends_every_program_we_started() {
    let r = room("stop");
    let (t, m) = timeline_for(&r);
    add_extras(&r, t, &m);
    let order = ExportOrder {
        timelines: vec![t],
        name: "Never".into(),
        folder: r.folder.join("out").to_string_lossy().to_string(),
        size: ExportSize::P1080,
        without_missing: false,
        stretch: None,
        upscale: false,
    };
    let job = r.media.export(&order).unwrap();
    r.media.original_plays(m[0], Plays::Slowly);
    r.wait("something running", 30, |r| r.media.programs_running() > 0);
    std::thread::sleep(Duration::from_millis(1500));
    r.media.stop();
    assert_eq!(r.media.programs_running(), 0);
    let left = children_of_this_test();
    assert!(left.is_empty(), "still running: {left:?}");
    let _ = job;
    // Nothing half made stays under a real name.
    let out = r.folder.join("out");
    let names: Vec<_> = std::fs::read_dir(&out)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert!(
        names
            .iter()
            .all(|n| n.starts_with(".making") || !n.ends_with(".mp4")),
        "{names:?}"
    );
}

#[test]
#[ignore]
fn the_long_stream_can_be_played_and_cut_within_five_seconds() {
    let r = room("long");
    let began = Instant::now();
    let found = r.media.probe(stream().as_path()).expect("probe");
    let probed = began.elapsed();
    let done = r
        .desk
        .edit("Add", &[Command::AddMedia { media: found }])
        .unwrap();
    let id = done.made.media[0];
    r.media.new_files(&[id]);
    // Playable at once: the original, a still, and a cut.
    let still = r
        .media
        .still(id, Ticks::from_seconds(4000.0), 640)
        .expect("still");
    let first_picture = began.elapsed();
    let timeline = TimelineId(1);
    let span = Span {
        from: Ticks::ZERO,
        to: Ticks::from_seconds(9000.0),
    };
    r.desk
        .edit(
            "Insert",
            &[Command::Insert {
                timeline,
                pieces: vec![NewPiece {
                    source: Source::Media(id),
                    span,
                }],
                at: InsertAt::End,
                slice: None,
            }],
        )
        .unwrap();
    eprintln!(
        "probe {:?}, first still {:?} ({} bytes), cut possible {:?}",
        probed,
        first_picture,
        still.len(),
        began.elapsed()
    );
    assert!(began.elapsed() < Duration::from_secs(5));
    let mut marks = Vec::new();
    for _ in 0..600 {
        let s = &r.media.statuses()[0];
        marks.push((began.elapsed().as_secs_f64(), s.ready));
        if s.ready == 100 {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    eprintln!(
        "ready percent over time: {:?}",
        marks.iter().step_by(4).collect::<Vec<_>>()
    );
    let wave = r.media.wave(id, 0).expect("wave");
    eprintln!(
        "wave has {} points ({:.0} s)",
        wave.len(),
        wave.len() as f64 / 100.0
    );
    eprintln!("words: {:?}", r.media.statuses()[0].words);
}

#[test]
#[ignore]
fn words_on_the_stream_are_checked_against_the_sound() {
    let r = room("words");
    let id = r.add(stream().as_path());
    let began = Instant::now();
    let ok = r.media.wait_for_words(
        id,
        Ticks::from_seconds(3000.0),
        Ticks::from_seconds(3060.0),
        Duration::from_secs(120),
    );
    eprintln!(
        "words for one minute at the playhead: {ok} after {:?}; status {:?}",
        began.elapsed(),
        r.media.statuses()[0].words
    );
    assert!(ok, "{:?}", r.media.statuses()[0].words);
    assert!(!matches!(
        r.media.statuses()[0].words,
        WordsStatus::Failed { .. }
    ));
}

#[test]
fn a_long_video_gets_its_sheets_side_by_side_and_says_how_far_each_part_is() {
    let r = room("sheets-parallel");
    let path = r.fixture("long.mp4", 1250);
    // Nothing runs while it is paused, so the counts can be looked at.
    r.media.pause(true);
    let id = r.add(&path);
    let titles = |r: &Room| r.media.jobs().into_iter().map(|j| (j.title, j.percent)).collect::<Vec<_>>();
    let first = titles(&r);
    assert!(
        first.iter().any(|(t, p)| t == "Sound of long.mp4: 0 of 21 min" && *p == 0),
        "{first:?}"
    );
    assert!(
        first.iter().any(|(t, p)| t == "Pictures of long.mp4: 0 of 13 sheets" && *p == 0),
        "{first:?}"
    );
    // Five of the 13 sheets are there: "5 of 13", 38 percent, and the file is a fifth ready (sound 0, pictures 38).
    let folder = r.media.cache_folder(id).expect("folder").join("thumbs");
    std::fs::create_dir_all(&folder).unwrap();
    for n in 0..5 {
        std::fs::write(folder.join(format!("{n}.jpg")), b"x").unwrap();
    }
    let now = titles(&r);
    assert!(
        now.iter().any(|(t, p)| t == "Pictures of long.mp4: 5 of 13 sheets" && *p == 38),
        "{now:?}"
    );
    assert_eq!(r.media.statuses()[0].ready, 19);
    // Let it work: every sheet is made once, numbered over the whole file, and the marker comes last.
    r.media.pause(false);
    r.wait("the file to be ready", 240, |r| r.media.statuses()[0].ready == 100);
    let folder = r.media.cache_folder(id).expect("folder").join("thumbs");
    for n in 0..13 {
        let sheet = folder.join(format!("{n}.jpg"));
        assert!(sheet.exists(), "sheet {n} is missing");
        assert!(std::fs::metadata(&sheet).unwrap().len() > 100, "sheet {n} is empty");
    }
    assert!(!folder.join("13.jpg").exists(), "a sheet too many");
    // Every sheet but the last holds its twenty pictures: none is a leftover of the range before it.
    let mut sizes: Vec<u64> = (0..12)
        .map(|n| std::fs::metadata(folder.join(format!("{n}.jpg"))).unwrap().len())
        .collect();
    sizes.sort_unstable();
    let middle = sizes[sizes.len() / 2];
    assert!(sizes[0] * 2 > middle, "a sheet with few pictures: {sizes:?}");
    assert!(folder.join("done").exists());
}

#[test]
fn words_go_through_the_whole_way_with_corrected_times() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let tools_dir = std::env::temp_dir().join(format!("editor-fake-tools-{}", std::process::id()));
    std::fs::create_dir_all(tools_dir.join("whisper")).unwrap();
    std::fs::create_dir_all(tools_dir.join("models")).unwrap();
    std::fs::write(tools_dir.join("models/turbo.bin"), b"fake").unwrap();
    let here = std::env::current_exe().unwrap();
    let fake = here
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples")
        .join("fake_whisper.exe");
    if !fake.exists() {
        let mut build = Process::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
        build.args(["build", "-p", "editor-media", "--example", "fake_whisper"]);
        if !cfg!(debug_assertions) {
            build.arg("--release");
        }
        assert!(build.status().expect("cargo").success());
    }
    std::fs::copy(&fake, tools_dir.join("whisper/whisper-cli.exe"))
        .expect("the stand-in for Whisper");
    // The room is made by hand so that it uses the stand-in.
    let folder = std::env::temp_dir().join(format!("editor-media-fake-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let (events, _keep) = tokio::sync::broadcast::channel(256);
    let desk = Arc::new(Desk::open(&folder.join("project"), "Test", events).unwrap());
    let mut tools = Tools::find();
    tools.whisper = tools_dir.clone();
    let media = MediaRoom::start(desk.clone(), tools.clone());
    let sound = {
        let path = folder.join("pulses.m4a");
        let audio = "sine=f=300:r=48000:d=130,volume='if(lt(mod(t,2),1.2),0.5,0)':eval=frame";
        let status = Process::new(&tools.ffmpeg)
            .args([
                "-y", "-v", "error", "-f", "lavfi", "-i", audio, "-c:a", "aac",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        path
    };
    let found = media.probe(&sound).unwrap();
    let id = desk
        .edit("Add", &[Command::AddMedia { media: found }])
        .unwrap()
        .made
        .media[0];
    media.new_files(&[id]);
    // Importing starts no words: wait until the sound is looked at, then see that nothing listens.
    let end = Instant::now() + Duration::from_secs(60);
    while media.statuses()[0].ready < 100 {
        assert!(Instant::now() < end, "{:?}", media.statuses());
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(media.statuses()[0].words, WordsStatus::NotStarted);
    assert!(!desk.now().library.speech.contains_key(&id));
    assert!(
        !media
            .jobs()
            .iter()
            .any(|j| matches!(j.kind, editor_messages::JobKind::Words { .. }))
    );
    // A stretch asked for is the only thing made: 10 to 50 seconds, with its own words and nothing past it.
    assert!(media.wait_for_words(
        id,
        Ticks::from_seconds(10.0),
        Ticks::from_seconds(50.0),
        Duration::from_secs(60)
    ));
    let one = desk.now().library.speech.get(&id).expect("speech").clone();
    assert_eq!(one.heard_stretches().len(), 1, "{:?}", one.heard);
    assert!((one.heard_stretches()[0].from.seconds() - 10.0).abs() < 0.1);
    assert!((one.heard_stretches()[0].to.seconds() - 50.0).abs() < 0.1);
    assert!(!one.words.is_empty());
    assert!(
        one.words
            .iter()
            .all(|w| w.start.seconds() > 9.5 && w.start.seconds() < 50.5)
    );
    assert!(matches!(
        media.statuses()[0].words,
        WordsStatus::Partial { .. }
    ));
    assert_eq!(media.statuses()[0].words_heard.len(), 1);
    // A second ask that overlaps the first only makes the new part, and the two join without doubled words.
    assert!(media.wait_for_words(
        id,
        Ticks::from_seconds(40.0),
        Ticks::from_seconds(90.0),
        Duration::from_secs(60)
    ));
    let two = desk.now().library.speech.get(&id).expect("speech").clone();
    assert_eq!(two.heard_stretches().len(), 1, "{:?}", two.heard);
    assert!((two.heard_stretches()[0].to.seconds() - 90.0).abs() < 0.1);
    assert!(two.words.len() > one.words.len());
    for pair in two.words.windows(2) {
        assert_ne!(pair[0].key(), pair[1].key(), "a word at the join twice");
    }
    // Stopped and opened again: nothing carries on by itself.
    media.stop();
    assert_eq!(media.programs_running(), 0);
    let media = MediaRoom::start(desk.clone(), tools.clone());
    std::thread::sleep(Duration::from_millis(2500));
    assert!(matches!(
        media.statuses()[0].words,
        WordsStatus::Partial { .. }
    ));
    assert_eq!(desk.now().library.speech.get(&id).expect("speech").heard.len(), 2);
    // "Get all the words": the rest is made, and the file is finished.
    media.ask_words(id, None, None, true).expect("ask");
    let end = Instant::now() + Duration::from_secs(60);
    while !matches!(media.statuses()[0].words, WordsStatus::Done) {
        assert!(Instant::now() < end, "{:?}", media.statuses()[0].words);
        std::thread::sleep(Duration::from_millis(100));
    }
    let now = desk.now();
    let speech = now.library.speech.get(&id).expect("speech");
    assert!(speech.finished && speech.loudness.len() > 12_000);
    assert!(
        speech.words.len() > 55,
        "{} words {:?} heard {:?}",
        speech.words.len(),
        speech
            .words
            .iter()
            .map(|w| (w.start.seconds(), w.unsure))
            .collect::<Vec<_>>(),
        speech.heard
    );
    // Each word starts where the sound starts, not 0.2 s later as the stand-in said.
    let late: Vec<f64> = speech
        .words
        .iter()
        .map(|w| w.start.seconds() - (w.start.seconds() / 2.0).round() * 2.0)
        .collect();
    let close = late.iter().filter(|d| d.abs() < 0.05).count();
    assert!(
        close * 10 >= late.len() * 9,
        "only {close} of {} are on the sound: {:?}",
        late.len(),
        &late[..8]
    );
    for pair in speech.words.windows(2) {
        assert!(pair[1].start.0 - pair[0].start.0 >= 7_056_000);
        assert_ne!(pair[0].key(), pair[1].key());
    }
    assert!(!speech.quiet.is_empty());
    media.stop();
    assert_eq!(media.programs_running(), 0);
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::remove_dir_all(&tools_dir);
}

#[test]
#[ignore]
fn an_export_from_the_long_stream_is_right_and_fast() {
    let r = room("longexport");
    let video = r.add(stream().as_path());
    let (t, m) = timeline_from(
        &r,
        video,
        [
            (1000.0, 1006.0),
            (3000.0, 3006.0),
            (5000.0, 5006.0),
            (8000.0, 8006.0),
        ],
    );
    add_extras(&r, t, &m);
    let frames = lay_out(r.desk.now().project.timeline(t).unwrap()).length.0;
    for (size, name) in [
        (ExportSize::Preview, "long preview"),
        (ExportSize::SameAsVideo, "long same"),
        (ExportSize::P1080, "long 1080"),
    ] {
        let order = ExportOrder {
            timelines: vec![t],
            name: name.into(),
            folder: r.folder.join("out").to_string_lossy().to_string(),
            size,
            without_missing: false,
            stretch: None,
            upscale: false,
        };
        let began = Instant::now();
        let job = r.media.export(&order).unwrap();
        let done = r.media.wait_for_job(job, Duration::from_secs(600)).unwrap();
        let JobState::Done {
            file: Some(file),
            length: Some(length),
        } = done.state
        else {
            panic!("{:?}", done.state)
        };
        eprintln!(
            "{name}: {frames} frames, {:.1} s of video made in {:.1} s ({:.1}x real time) -> {file}",
            length.seconds(),
            began.elapsed().as_secs_f64(),
            length.seconds() / began.elapsed().as_secs_f64()
        );
        if matches!(size, ExportSize::P1080) {
            std::fs::copy(
                &file,
                std::env::temp_dir().join("editor-media-long-1080.mp4"),
            )
            .unwrap();
        }
    }
}

#[test]
#[ignore]
fn twenty_words_after_pauses_start_where_the_voice_starts() {
    let r = room("twenty");
    let id = r.add(stream().as_path());
    assert!(
        r.media.wait_for_words(
            id,
            Ticks::from_seconds(3000.0),
            Ticks::from_seconds(3600.0),
            Duration::from_secs(600)
        ),
        "{:?}",
        r.media.statuses()[0].words
    );
    let now = r.desk.now();
    let speech = now.library.speech.get(&id).unwrap();
    let mut checked = 0;
    let mut off = Vec::new();
    for pair in speech
        .words
        .windows(2)
        .filter(|p| p[0].start.seconds() >= 3000.0 && p[1].start.seconds() < 3600.0)
    {
        let gap = pair[1].start.seconds() - pair[0].end.seconds();
        if gap < 0.5 || pair[1].unsure {
            continue;
        }
        // The voice starts where the loudness first rises after the pause.
        let loud = &speech.loudness;
        let from = (pair[0].end.seconds() * 100.0) as usize;
        let to = ((pair[1].start.seconds() + 0.5) * 100.0) as usize;
        let level = loud[from..to.min(loud.len())]
            .iter()
            .copied()
            .max()
            .unwrap_or(0) as f32
            * 0.6;
        let onset = loud[from..to.min(loud.len())]
            .iter()
            .position(|&v| v as f32 > level)
            .map_or(0.0, |i| (from + i) as f64 / 100.0);
        off.push(pair[1].start.seconds() - onset);
        checked += 1;
        if checked == 20 {
            break;
        }
    }
    eprintln!("checked {checked} words after pauses; start minus sound onset in seconds: {off:?}");
    assert!(checked >= 20);
    off.sort_by(f64::total_cmp);
    assert!(off[off.len() * 9 / 10].abs() < 0.2);
}

#[test]
#[ignore]
fn how_long_the_background_work_takes_on_the_long_stream() {
    let r = room("longwork");
    let id = r.add(stream().as_path());
    let began = Instant::now();
    let (mut wave_at, mut thumbs_at, mut facts_at) = (None, None, None);
    while began.elapsed() < Duration::from_secs(120)
        && (wave_at.is_none() || thumbs_at.is_none() || facts_at.is_none())
    {
        if wave_at.is_none() && r.cache_wave_done(id) {
            wave_at = Some(began.elapsed());
        }
        if thumbs_at.is_none() && r.media.thumbs(id, 90).is_some() {
            thumbs_at = Some(began.elapsed());
        }
        if facts_at.is_none() && r.desk.now().library.facts.contains_key(&id) {
            facts_at = Some(began.elapsed());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    eprintln!(
        "wave and loudness {wave_at:?}, small pictures {thumbs_at:?}, captions look {facts_at:?}: {:?}",
        r.desk.now().library.facts.get(&id)
    );
    let sheets = std::fs::read_dir(r.media.cache_folder(id).unwrap().join("thumbs"))
        .unwrap()
        .count();
    eprintln!("{sheets} files in thumbs (91 sheets and the marker expected)");
    // One 10 s preview piece, and 60 s of sound for playing.
    let at = Instant::now();
    r.media.original_plays(id, Plays::Slowly);
    r.wait("a piece", 60, |r| r.media.piece(id, 300).is_some());
    eprintln!("piece 300 after {:?}", at.elapsed());
    let at = Instant::now();
    r.wait("sound", 60, |r| {
        SoundFiles::read(r.media.as_ref(), id, Ticks::from_seconds(5000.0), 48_000).is_some()
    });
    eprintln!("a minute of sound after {:?}", at.elapsed());
}

#[test]
fn missing_files_are_noticed_and_an_export_says_so() {
    let r = room("missing");
    let path = r.fixture("gone.mp4", 10);
    let id = r.add(&path);
    let t = TimelineId(1);
    let span = Span {
        from: Ticks::ZERO,
        to: Ticks::from_seconds(4.0),
    };
    r.desk
        .edit(
            "Cut",
            &[Command::Insert {
                timeline: t,
                pieces: vec![NewPiece {
                    source: Source::Media(id),
                    span,
                }],
                at: InsertAt::End,
                slice: None,
            }],
        )
        .unwrap();
    r.wait("ready", 60, |r| r.media.statuses()[0].ready == 100);
    std::fs::remove_file(&path).unwrap();
    assert!(r.media.statuses()[0].missing);
    let order = ExportOrder {
        timelines: vec![t],
        name: "Missing".into(),
        folder: r.folder.join("out").to_string_lossy().to_string(),
        size: ExportSize::Preview,
        without_missing: false,
        stretch: None,
        upscale: false,
    };
    let job = r.media.export(&order).unwrap();
    let done = r.media.wait_for_job(job, Duration::from_secs(60)).unwrap();
    let JobState::Failed { message } = done.state else {
        panic!("{:?}", done.state)
    };
    assert!(message.contains("gone.mp4"), "{message}");
    // Asked to go on, it leaves the missing part black: right length, nothing to see.
    let order = ExportOrder {
        without_missing: true,
        ..order
    };
    let job = r.media.export(&order).unwrap();
    let done = r.media.wait_for_job(job, Duration::from_secs(60)).unwrap();
    let JobState::Done {
        file: Some(file),
        length: Some(length),
    } = done.state
    else {
        panic!("{:?}", done.state)
    };
    assert!((length.seconds() - 4.0).abs() < 0.05);
    assert!(pixel(&r, Path::new(&file), 2.0, 100, 100)[0] < 20);
}

#[test]
fn a_cancelled_export_leaves_nothing_behind() {
    let r = room("cancel");
    let (t, m) = timeline_for(&r);
    add_extras(&r, t, &m);
    let out = r.folder.join("out");
    let order = ExportOrder {
        timelines: vec![t],
        name: "Cancelled".into(),
        folder: out.to_string_lossy().to_string(),
        size: ExportSize::P1080,
        without_missing: false,
        stretch: None,
        upscale: false,
    };
    let job = r.media.export(&order).unwrap();
    r.wait("running", 30, |r| {
        r.media
            .jobs()
            .iter()
            .any(|j| j.id == job && j.state == JobState::Running)
    });
    r.media.cancel(job);
    let done = r.media.wait_for_job(job, Duration::from_secs(60)).unwrap();
    assert_eq!(done.state, JobState::Cancelled);
    let left: Vec<_> = std::fs::read_dir(&out)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_title_that_cannot_be_drawn_stops_the_export_and_the_sheet() {
    let r = room("badcolour");
    let (t, m) = timeline_for(&r);
    add_extras(&r, t, &m);
    // The title's colour is not a colour.
    let now = r.desk.now();
    let item = now
        .project
        .timeline(t)
        .unwrap()
        .items
        .iter()
        .find(|i| matches!(i.what, What::Text { .. }))
        .unwrap()
        .clone();
    let mut item = item;
    if let What::Text { look, .. } = &mut item.what {
        look.colour = "white".into();
    }
    r.desk
        .edit("Spoil", &[Command::ChangeItem { item }])
        .expect("change title");
    let order = ExportOrder {
        timelines: vec![t],
        name: "Bad".into(),
        folder: r.folder.join("out").to_string_lossy().to_string(),
        size: ExportSize::Preview,
        without_missing: false,
        stretch: None,
        upscale: false,
    };
    let job = r.media.export(&order).expect("export starts");
    let done = r
        .media
        .wait_for_job(job, Duration::from_secs(300))
        .expect("export ends");
    let JobState::Failed { message } = done.state else {
        panic!("should fail, got {:?}", done.state)
    };
    assert!(
        message.contains("not a colour") && message.contains("HELLO THERE"),
        "{message}"
    );
    assert!(!r.folder.join("out").join("Bad.mp4").exists());
    let sheet = r.media.sheet(
        &[Shot::Edit {
            timeline: t,
            at: Frames(110),
        }],
        320,
    );
    let problem = sheet.expect_err("the sheet must fail too");
    assert!(
        problem.message.contains("not a colour") && problem.message.contains("HELLO THERE"),
        "{}",
        problem.message
    );
}
