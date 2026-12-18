//! Faults the testers found: a file changed after import, sound effects and the missing speech model.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use editor_core::*;
use editor_desk::Desk;
use editor_media::{MediaRoom, Tools};
use editor_messages::{ExportOrder, ExportSize, JobState, WordsStatus};

struct Lab {
    folder: std::path::PathBuf,
    desk: Arc<Desk>,
    media: Arc<MediaRoom>,
    tools: Tools,
}

fn lab(name: &str, whisper: Option<&Path>) -> Lab {
    let folder = std::env::temp_dir().join(format!("editor-media-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("folder");
    let (events, _keep) = tokio::sync::broadcast::channel(16);
    let desk = Arc::new(Desk::open(&folder.join("project"), "Test", events).expect("open"));
    let mut tools = Tools::find();
    if let Some(whisper) = whisper {
        tools.whisper = whisper.to_path_buf();
    }
    let media = MediaRoom::start(desk.clone(), tools.clone());
    Lab {
        folder,
        desk,
        media,
        tools,
    }
}

impl Lab {
    fn make(&self, file: &str, input: &str, extra: &[&str]) -> std::path::PathBuf {
        let path = self.folder.join(file);
        let status = self
            .tools
            .ffmpeg()
            .args(["-f", "lavfi", "-i", input])
            .args(extra)
            .arg(&path)
            .status()
            .expect("ffmpeg");
        assert!(status.success());
        path
    }

    fn add(&self, path: &Path) -> MediaId {
        let found = self.media.probe(path).expect("probe");
        let id = self
            .desk
            .edit("Add", &[Command::AddMedia { media: found }])
            .expect("add")
            .made
            .media[0];
        self.media.new_files(&[id]);
        id
    }

    fn words(&self, id: MediaId) -> WordsStatus {
        self.media
            .statuses()
            .into_iter()
            .find(|s| s.id == id)
            .expect("status")
            .words
    }

    fn finish(self) {
        self.media.stop();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn a_file_changed_after_import_is_noticed_and_not_exported() {
    let lab = lab("changed", None);
    let video = lab.make(
        "chg.mp4",
        "testsrc2=s=320x240:r=30:d=5",
        &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
    );
    let id = lab.add(&video);
    lab.desk
        .edit(
            "Cut",
            &[Command::Insert {
                timeline: TimelineId(1),
                pieces: vec![NewPiece {
                    source: Source::Media(id),
                    span: Span {
                        from: Ticks::ZERO,
                        to: Ticks::from_seconds(4.0),
                    },
                }],
                at: InsertAt::End,
                slice: None,
            }],
        )
        .expect("insert");
    let status = |lab: &Lab| {
        lab.media
            .statuses()
            .into_iter()
            .find(|s| s.id == id)
            .unwrap()
    };
    assert!(!status(&lab).missing);
    // Another, shorter clip is put in its place.
    let other = lab.make(
        "other.mp4",
        "testsrc=s=100x100:r=30:d=1",
        &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
    );
    std::fs::copy(&other, &video).expect("overwrite");
    assert!(
        status(&lab).missing,
        "the changed file is not shown as changed"
    );
    let order = ExportOrder {
        timelines: vec![TimelineId(1)],
        name: "Out".into(),
        folder: lab.folder.join("out").to_string_lossy().to_string(),
        size: ExportSize::Preview,
        without_missing: false,
        stretch: None,
        upscale: false,
    };
    let message = match lab.media.export(&order) {
        Err(refused) => refused.message,
        Ok(job) => match lab.media.wait_for_job(job, Duration::from_secs(60)) {
            Some(done) => match done.state {
                JobState::Failed { message } => message,
                other => panic!("the export went on with changed content: {other:?}"),
            },
            None => panic!("no end"),
        },
    };
    assert!(message.contains("changed"), "{message}");
    lab.finish();
}

#[test]
fn sound_effects_never_wait_for_the_speech_model() {
    // Whisper is looked for in an empty folder: the model is missing.
    let empty = std::env::temp_dir().join(format!("editor-media-nowhisper-{}", std::process::id()));
    std::fs::create_dir_all(&empty).expect("folder");
    let lab = lab("effects", Some(&empty));
    let boop = lab.make("boop.wav", "sine=f=440:d=1", &[]);
    let long = lab.make("talk.wav", "sine=f=220:d=30", &[]);
    let (boop, long) = (lab.add(&boop), lab.add(&long));
    assert_eq!(lab.words(boop), WordsStatus::NoSpeech);
    assert!(lab.media.wait_for_words(
        boop,
        Ticks::ZERO,
        Ticks::from_seconds(1.0),
        Duration::from_secs(1)
    ));
    // A long recording may hold speech: the model is what is missing, and the message says where.
    let WordsStatus::Failed { message } = lab.words(long) else {
        panic!("{:?}", lab.words(long));
    };
    let folder = empty.join("models").to_string_lossy().to_string();
    assert!(message.contains(&folder), "{message}");
    assert!(!message.contains(".."), "{message}");
    lab.finish();
    let _ = std::fs::remove_dir_all(&empty);
}

#[test]
fn the_model_message_names_a_real_folder_without_dots() {
    let found = Tools::find();
    if let Some(message) = found.whisper_missing() {
        assert!(!message.contains("../"), "{message}");
        assert!(!message.contains(r"\\?\"), "{message}");
    }
}

#[test]
fn a_jpeg_can_be_shown_and_drawn_into_a_sheet() {
    // ffmpeg finds no frame in a JPEG when told to seek (even to 0), which broke every JPEG on an edit.
    let lab = lab("jpeg", None);
    let jpg = lab.make("pic.jpg", "testsrc=s=300x200:d=1", &["-frames:v", "1"]);
    let id = lab.add(&jpg);
    let still = lab
        .media
        .still(id, Ticks::ZERO, 120)
        .expect("a JPEG gives a picture");
    assert!(still.len() > 100);
    let sheet = lab
        .media
        .sheet(
            &[editor_media::Shot::File {
                media: id,
                at: Ticks::ZERO,
            }],
            200,
        )
        .expect("a JPEG goes on a sheet");
    assert!(sheet.len() > 100);
    lab.finish();
}
