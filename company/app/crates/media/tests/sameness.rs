//! Crop and split screen in the export (CREATIVE.md slice P1), with real ffmpeg and a tiny test pattern.
//!
//! - `a_crop_fills_the_frame_and_a_split_clips_its_cells`: runs with the other tests. A real export of a
//!   static test pattern, then single pixels and a whole picture are checked against what the rule says:
//!   the cropped part fills its box, a cell shows only inside its box, a colour cell is a box, not the frame.
//! - `make_the_sameness_project` (ignored): writes the project that `company/tests/sameness/run.mjs`
//!   opens in the page and exports, to compare the preview with the export. Run by that script:
//!   `SAMENESS_OUT=<folder> cargo test -p editor-media --test sameness -- --ignored make_the_sameness_project`.

use std::path::{Path, PathBuf};
use std::process::Command as Process;
use std::sync::Arc;
use std::time::Duration;

use editor_core::*;
use editor_desk::Desk;
use editor_media::{MediaRoom, Tools};
use editor_messages::{ExportOrder, ExportSize, JobState};

/// Colour bars with a grid: static, so that preview and export need not be on the same frame, and full
/// of straight lines, so that a part that is placed wrong shows at once.
fn pattern(tools: &Tools, path: &Path, name_size: &str, seconds: u32, tint: bool) {
    let source = format!(
        "smptehdbars=s={name_size}:r=30:d={seconds},drawgrid=w=iw/8:h=ih/8:t=2:c=white@0.7{}",
        if tint { ",hue=h=90" } else { "" }
    );
    let status = Process::new(&tools.ffmpeg)
        .args(["-y", "-v", "error", "-nostdin", "-f", "lavfi", "-i", &source])
        .args(["-f", "lavfi", "-i", &format!("anullsrc=r=48000:d={seconds}")])
        // Tagged as BT.709 like a real recording: the page and ffmpeg then read the same colours.
        .args(["-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p"])
        .args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"])
        .args(["-c:v", "libx264", "-g", "30", "-c:a", "aac", "-shortest"])
        .arg(path)
        .status()
        .expect("ffmpeg");
    assert!(status.success(), "the test pattern");
}

struct Room {
    desk: Arc<Desk>,
    media: Arc<MediaRoom>,
    tools: Tools,
    folder: PathBuf,
}

fn room(folder: PathBuf) -> Room {
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let (events, _) = tokio::sync::broadcast::channel(256);
    let desk = Arc::new(Desk::open(&folder.join("project"), "Sameness", events).expect("open"));
    let tools = Tools::find();
    let media = MediaRoom::start(desk.clone(), tools.clone());
    Room {
        desk,
        media,
        tools,
        folder,
    }
}

impl Room {
    fn add(&self, path: &Path) -> MediaId {
        let found = self.media.probe(path).expect("probe");
        let done = self
            .desk
            .edit("Add", &[Command::AddMedia { media: found }])
            .expect("add");
        done.made.media[0]
    }

    /// The video on the reel as `pieces` of the file, one after the other.
    fn reel(&self, media: MediaId, pieces: &[(f64, f64)]) -> Vec<ClipId> {
        let pieces = pieces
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
                "Reel",
                &[Command::Insert {
                    timeline: TimelineId(1),
                    pieces,
                    at: InsertAt::End,
                    slice: None,
                }],
            )
            .expect("insert")
            .made
            .clips
    }

    fn crop(&self, clip: ClipId, crop: Crop) {
        self.desk
            .edit(
                "Crop",
                &[Command::ChangeClips {
                    clips: vec![clip],
                    to: ClipChange {
                        crop: Some(crop),
                        ..ClipChange::default()
                    },
                }],
            )
            .expect("crop");
    }

    fn split(&self, from: f64, until: f64, layout: SplitLayout, cells: Vec<Cell>, moves: (SplitMove, i64)) {
        let rate = Rate::THIRTY;
        let (start, length) = (rate.frames(Ticks::from_seconds(from), 100), rate.frames(Ticks::from_seconds(until - from), 100));
        let item = Item {
            id: ItemId(0),
            lane: LaneKind::Effects,
            row: 0,
            start: Anchor::Timeline(start),
            end: End::After(length),
            what: What::Split {
                layout,
                cells,
                gap: 0.02,
                background: "#101010".into(),
                enter: moves.0,
                leave: moves.0,
                length_in: Frames(moves.1),
                length_out: Frames(moves.1),
            },
            by_hand: vec![],
            inside: None,
        };
        self.desk
            .edit(
                "Split",
                &[Command::AddItem {
                    timeline: TimelineId(1),
                    item,
                }],
            )
            .expect("split");
    }

    /// Export the first edit at its own size and give one frame of it as red, green, blue bytes.
    fn exported_frame(&self, at: f64, width: u32, height: u32) -> Vec<u8> {
        let order = ExportOrder {
            timelines: vec![TimelineId(1)],
            name: "same".into(),
            folder: self.folder.join("out").to_string_lossy().to_string(),
            size: ExportSize::SameAsVideo,
            without_missing: false,
            stretch: None,
            upscale: false,
        };
        let job = self.media.export(&order).expect("export starts");
        let done = self
            .media
            .wait_for_job(job, Duration::from_secs(120))
            .expect("export ends");
        let JobState::Done {
            file: Some(file), ..
        } = done.state
        else {
            panic!("{:?}", done.state)
        };
        frame_of(&self.tools, Path::new(&file), at, width, height)
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        self.media.stop();
    }
}

fn frame_of(tools: &Tools, file: &Path, at: f64, width: u32, height: u32) -> Vec<u8> {
    let out = Process::new(&tools.ffmpeg)
        .args(["-v", "error", "-nostdin", "-ss", &format!("{at:.3}"), "-i"])
        .arg(file)
        .args(["-frames:v", "1", "-vf", &format!("scale={width}:{height}"), "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .expect("ffmpeg");
    assert_eq!(out.stdout.len(), (width * height * 3) as usize, "a frame");
    out.stdout
}

fn pixel(frame: &[u8], width: u32, x: u32, y: u32) -> [i32; 3] {
    let at = ((y * width + x) * 3) as usize;
    [i32::from(frame[at]), i32::from(frame[at + 1]), i32::from(frame[at + 2])]
}

fn near(a: [i32; 3], b: [i32; 3], by: i32) -> bool {
    a.iter().zip(b).all(|(p, q)| (p - q).abs() <= by)
}

/// How much two pictures of the same size differ: the share of pixels where any colour is off by more
/// than `by`.
fn share_off(a: &[u8], b: &[u8], by: i32) -> f64 {
    let off = a
        .as_chunks::<3>()
        .0
        .iter()
        .zip(b.as_chunks::<3>().0)
        .filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| (i32::from(*x) - i32::from(*y)).abs() > by))
        .count();
    off as f64 / (a.len() / 3) as f64
}

#[test]
fn a_crop_fills_the_frame_and_a_split_clips_its_cells() {
    let r = room(std::env::temp_dir().join(format!("editor-sameness-{}", std::process::id())));
    let file = r.folder.join("bars.mp4");
    pattern(&r.tools, &file, "640x360", 3, false);
    let media = r.add(&file);
    let clips = r.reel(media, &[(0.0, 1.5), (1.5, 3.0)]);
    // First piece: the left half and the top half of the picture, which fill the frame.
    r.crop(
        clips[0],
        Crop {
            left: 0.0,
            top: 0.0,
            right: 0.5,
            bottom: 0.5,
        },
    );
    // Second piece: a split with the main picture (a quarter of it) on the left and a colour on the right.
    let mut cells = SplitLayout::LeftRight.starting_cells(0.04);
    cells[0].crop = Crop {
        left: 0.0,
        top: 0.0,
        right: 0.5,
        bottom: 0.5,
    };
    cells[1].source = CellSource::Colour("#2a2a6a".into());
    r.split(1.5, 3.0, SplitLayout::LeftRight, cells, (SplitMove::Cut, 0));

    let (w, h) = (640u32, 360u32);
    // The cropped piece: what the rule says is the quarter of the source, scaled to the frame.
    let cropped = r.exported_frame(0.5, w, h);
    let expected = {
        let out = Process::new(&r.tools.ffmpeg)
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(&file)
            .args(["-frames:v", "1", "-vf", "crop=iw/2:ih/2:0:0,scale=640:360", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
            .output()
            .unwrap();
        out.stdout
    };
    let off = share_off(&cropped, &expected, 24);
    assert!(off < 0.03, "the crop does not fill the frame: {:.1}% of the pixels are off", off * 100.0);

    // The split: the right cell is a colour box and nothing else, the gap shows the background.
    let split = r.exported_frame(2.0, w, h);
    let right = pixel(&split, w, w * 3 / 4, h / 2);
    assert!(near(right, [0x2a, 0x2a, 0x6a], 12), "the right cell is {right:?}");
    let gap = pixel(&split, w, w / 2, h / 2);
    assert!(near(gap, [0x10, 0x10, 0x10], 12), "the gap is {gap:?}");
    // The left cell shows the cropped part of the picture, within its box: the same as the cropped
    // piece, scaled into the left half.
    let left_cell: Vec<u8> = {
        let mut cell = Vec::new();
        for y in 0..h {
            for x in 0..(w * 49 / 100) {
                cell.extend_from_slice(&split[((y * w + x) * 3) as usize..((y * w + x) * 3 + 3) as usize]);
            }
        }
        cell
    };
    assert!(left_cell.iter().map(|b| u64::from(*b)).sum::<u64>() > 1000, "the left cell is empty");
    // A colour box must not spill over the left cell: no pixel of it is the cell's colour.
    let spill = left_cell
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|p| near([i32::from(p[0]), i32::from(p[1]), i32::from(p[2])], [0x2a, 0x2a, 0x6a], 4))
        .count();
    assert!(spill < left_cell.len() / 3 / 50, "the colour covers the left cell: {spill} pixels");
}

/// Writes the project the page and the export are compared on. Frames to look at are written to
/// `frames.json` as `[{name, seconds}]`.
#[test]
#[ignore]
fn make_the_sameness_project() {
    let out = PathBuf::from(std::env::var("SAMENESS_OUT").expect("SAMENESS_OUT"));
    let r = room(out.clone());
    let main = out.join("bars.mp4");
    let other = out.join("other.mp4");
    pattern(&r.tools, &main, "1280x720", 10, false);
    pattern(&r.tools, &other, "1280x720", 10, true);
    let (m1, m2) = (r.add(&main), r.add(&other));
    let clips = r.reel(m1, &[(0.0, 2.0), (2.0, 10.0)]);
    r.crop(
        clips[0],
        Crop {
            left: 0.1,
            top: 0.1,
            right: 0.4,
            bottom: 0.3,
        },
    );
    let half = Crop {
        left: 0.0,
        top: 0.0,
        right: 0.6,
        bottom: 0.5,
    };
    // G: thirds over the cropped clip: the cell crop is counted on what the clip shows.
    let mut thirds = SplitLayout::Thirds.starting_cells(0.02);
    thirds[1].source = CellSource::Main;
    thirds[1].crop = half;
    thirds[2].source = CellSource::Colour("#6a2a2a".into());
    r.split(1.2, 1.9, SplitLayout::Thirds, thirds, (SplitMove::Cut, 0));
    // B: left and right, the main picture cropped, a colour.
    let mut cells = SplitLayout::LeftRight.starting_cells(0.02);
    cells[0].crop = half;
    cells[1].source = CellSource::Colour("#2a2a6a".into());
    r.split(2.5, 3.5, SplitLayout::LeftRight, cells, (SplitMove::Cut, 0));
    // C: top and bottom, the main picture and another file.
    let mut cells = SplitLayout::TopBottom.starting_cells(0.02);
    cells[1].source = CellSource::Media {
        media: m2,
        from: Ticks::ZERO,
    };
    r.split(4.0, 5.0, SplitLayout::TopBottom, cells, (SplitMove::Cut, 0));
    // D: picture in picture, both cells from the same video at the same moment.
    let mut cells = SplitLayout::PictureInPicture {
        corner: Corner::BottomRight,
    }
    .starting_cells(0.0);
    cells[1].source = CellSource::Main;
    cells[1].crop = half;
    r.split(
        5.5,
        6.5,
        SplitLayout::PictureInPicture {
            corner: Corner::BottomRight,
        },
        cells,
        (SplitMove::Cut, 0),
    );
    // E: the way in is a slide, looked at half way.
    let mut cells = SplitLayout::LeftRight.starting_cells(0.02);
    cells[0].crop = half;
    r.split(7.0, 9.0, SplitLayout::LeftRight, cells, (SplitMove::Slide, 30));
    // F: round corners.
    let mut cells = SplitLayout::LeftRight.starting_cells(0.03);
    for c in &mut cells {
        c.round = 0.05;
    }
    cells[0].crop = half;
    r.split(9.2, 9.9, SplitLayout::LeftRight, cells, (SplitMove::Cut, 0));
    r.media.stop();
    let frames = [
        ("crop", 1.0),
        ("thirds_over_crop", 1.5),
        ("left_right", 3.0),
        ("top_bottom_two_files", 4.5),
        ("picture_in_picture_same_video", 6.0),
        ("slide_half_way", 7.5),
        ("round_corners", 9.5),
    ];
    let list: Vec<String> = frames
        .iter()
        .map(|(n, s)| format!("{{\"name\":\"{n}\",\"seconds\":{s}}}"))
        .collect();
    std::fs::write(out.join("frames.json"), format!("[{}]", list.join(","))).unwrap();
}

// ---- Export fixes (slice P0) ----

/// Stopped on purpose is "Cancelled", never "Failed", whatever error the stopped work gives.
#[test]
fn a_stopped_export_ends_as_cancelled() {
    let r = room(std::env::temp_dir().join(format!("editor-cancelled-{}", std::process::id())));
    let file = r.folder.join("long.mp4");
    pattern(&r.tools, &file, "1280x720", 60, false);
    let media = r.add(&file);
    r.reel(media, &[(0.0, 60.0)]);
    let order = ExportOrder {
        timelines: vec![TimelineId(1)],
        name: "stopped".into(),
        folder: r.folder.join("out").to_string_lossy().to_string(),
        size: ExportSize::SameAsVideo,
        without_missing: false,
        stretch: None,
        upscale: false,
    };
    let job = r.media.export(&order).expect("export starts");
    std::thread::sleep(Duration::from_millis(2500));
    r.media.cancel(job);
    let done = r
        .media
        .wait_for_job(job, Duration::from_secs(60))
        .expect("the job ends");
    assert!(
        matches!(done.state, JobState::Cancelled),
        "stopped on purpose, but it says {:?}",
        done.state
    );
}
