//! Tests of the door and the scripts. The words are made up: a transcript with a few sentences we plant
//! at known times, in filler that cannot be mistaken for them. Real words come from Whisper later.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use editor_core::apply::By;
use editor_core::{
    Command, HeardPart, LibrarySound, Media, MediaId, MediaKind, Rate, Span, Ticks, Word, apply,
};
use editor_engine::{Engine, NoWindow, Options as EngineOptions};
use editor_media::Tools;
use editor_messages::{AssistantOrder, ExportSize};

use crate::door::{self, Who};
use crate::{Claude, Options, Outcome, start_with};

pub struct Lab {
    pub engine: Arc<Engine>,
    pub claude: Arc<Claude>,
    pub home: std::path::PathBuf,
}

impl Drop for Lab {
    fn drop(&mut self) {
        self.engine.close();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

pub fn lab(name: &str) -> Lab {
    lab_with(name, Tools::find())
}

pub fn lab_with(name: &str, tools: Tools) -> Lab {
    let home =
        std::env::temp_dir().join(format!("editor-claude-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let engine = Engine::start(EngineOptions {
        home: home.clone(),
        project: None,
        window: Box::new(NoWindow),
        tools,
    })
    .expect("engine");
    let claude = start_with(
        &engine,
        Options {
            home: Some(home.clone()),
            port: None,
            no_server: true,
        },
    )
    .expect("claude");
    Lab {
        engine,
        claude,
        home,
    }
}

/// Sentences at known seconds, among filler words that are never the same as theirs.
pub fn talk(plants: &[(f64, &str)], length: f64) -> (Vec<Word>, Vec<Span>) {
    let filler = [
        "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliet",
    ];
    let (mut words, mut quiet) = (Vec::new(), Vec::new());
    let (mut at, mut seed) = (0.5f64, 7u64);
    let mut next = 0;
    let say = |at: f64, text: &str, words: &mut Vec<Word>| -> f64 {
        let list: Vec<&str> = text.split_whitespace().collect();
        for (n, w) in list.iter().enumerate() {
            let start = at + n as f64 * 0.3;
            words.push(Word {
                start: Ticks::from_seconds(start),
                end: Ticks::from_seconds(start + 0.25),
                text: w.to_string(),
                unsure: false,
            });
        }
        at + list.len() as f64 * 0.3
    };
    while at < length - 5.0 {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let gap = 0.3 + ((seed >> 33) % 2200) as f64 / 1000.0;
        let plant = plants.get(next).copied();
        let (start, end) = match plant {
            Some((t, text)) if t < at + 12.0 => {
                next += 1;
                let start = t.max(at);
                (start, say(start, text, &mut words))
            }
            _ => {
                let n = 4 + (seed >> 20) as usize % 5;
                let text: Vec<String> = (0..n)
                    .map(|i| {
                        format!(
                            "{}{}",
                            filler[(seed as usize >> (i + 3)) % 10],
                            if i == n - 1 { "." } else { "" }
                        )
                    })
                    .collect();
                let start = at;
                (start, say(start, &text.join(" "), &mut words))
            }
        };
        let _ = start;
        quiet.push(Span {
            from: Ticks::from_seconds(end),
            to: Ticks::from_seconds(end + gap),
        });
        at = end + gap;
    }
    (words, quiet)
}

pub fn video(lab: &Lab, name: &str, length: f64, plants: &[(f64, &str)]) -> MediaId {
    // A real (empty) file, so that the file is not "missing". The folder name is what must never be told.
    let folder = lab.home.join("nowhere").join("secret-folder");
    std::fs::create_dir_all(&folder).expect("folder");
    let path = folder.join(name);
    std::fs::write(&path, b"x").expect("file");
    let media = Media {
        id: MediaId(0),
        name: name.into(),
        path: path.to_string_lossy().to_string(),
        fingerprint: name.into(),
        kind: MediaKind::Video {
            length: Ticks::from_seconds(length),
            rate: Rate::THIRTY,
            width: 640,
            height: 360,
            has_sound: true,
        },
        word_fixes: Vec::new(),
    };
    let desk = lab.engine.open().desk;
    let id = desk
        .edit("Add", &[Command::AddMedia { media }])
        .expect("add")
        .made
        .media[0];
    let (words, quiet) = talk(plants, length);
    let span = Span {
        from: Ticks::ZERO,
        to: Ticks::from_seconds(length),
    };
    desk.heard(
        id,
        HeardPart {
            span,
            words,
            quiet,
            finished: true,
        },
        None,
    );
    id
}

pub fn library(lab: &Lab) {
    let media = Media {
        id: MediaId(0),
        name: "record_scratch.wav".into(),
        path: "C:/app/sounds/record_scratch.wav".into(),
        fingerprint: "library-record_scratch".into(),
        kind: MediaKind::Sound {
            length: Ticks::from_seconds(1.5),
        },
        word_fixes: Vec::new(),
    };
    let sound = LibrarySound {
        name: "record_scratch".into(),
        good_for: "a sudden stop, an awkward moment".into(),
        credit: "test".into(),
        hit: Ticks::from_seconds(0.4),
        media,
    };
    lab.engine.open().desk.set_sounds(Arc::new(vec![sound]));
}

/// Scripts say "m1" for the first file; the first name in a new project is m2.
pub fn run(lab: &Lab, script: &str) -> door::Answer {
    let first = lab
        .engine
        .open()
        .desk
        .now()
        .project
        .media
        .first()
        .map_or(1, |m| m.id.0);
    let script = script
        .replace("\"m1\"", &format!("\"m{first}\""))
        .replace("'m1'", &format!("'m{first}'"));
    door::run_script(&lab.claude, &script)
}

const PLANTS: &[(f64, &str)] = &[
    (100.0, "So the alarm goes off."),
    (104.0, "And we are fine."),
    (300.0, "Pull up pull up!"),
    (400.0, "Not a single one."),
    (500.0, "It was a trap."),
];

const EXAMPLE: &str = r#"
const t = timeline("Pull up", {shape: "tall_fit", captions: true});
const a = t.add("m1", {from: "so the alarm goes off", to: "we are fine"});
const b = t.add("m1", {from: "pull up pull up", to: "pull up pull up"});
t.zoom({at: "pull up", which: 1, amount: 1.4, arrive: 0, for: 1.5});
t.sound("record_scratch", {at: "alarm", volume: 70, talk: 50});
t.text("Uh oh", {at: "we are fine", for: 2});
return {a, b, check: t.check()};
"#;

#[test]
fn the_example_script_makes_one_step() {
    let lab = lab("example");
    library(&lab);
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let before = lab.engine.open().desk.now().step;
    let answer = run(&lab, EXAMPLE);
    assert!(!answer.failed(), "{}", answer.text);
    let now = lab.engine.open().desk.now();
    assert_eq!(now.step, before + 1, "one script is one step");
    let t = now
        .project
        .timelines
        .iter()
        .find(|t| t.name == "Pull up")
        .expect("the edit");
    assert_eq!(t.main.iter().filter(|c| c.is_live()).count(), 2);
    assert_eq!(t.items.len(), 3, "a zoom, a sound and a label");
    assert!(answer.text.contains("alarm goes off"), "{}", answer.text);
    assert!(answer.text.contains("length"), "{}", answer.text);
    // The path of a file is never told to Claude.
    assert!(!answer.text.contains("nowhere"));
    assert!(matches!(answer.receipt.outcome, Outcome::Changed));
    assert!(
        answer.receipt.commands.contains(&"Insert".to_string()),
        "{:?}",
        answer.receipt.commands
    );
    let receipts =
        std::fs::read_to_string(lab.claude.folder.join("receipts.jsonl")).expect("receipts");
    assert_eq!(receipts.lines().count(), 1);
}

#[test]
fn the_sound_hit_lands_on_the_word() {
    let lab = lab("hit");
    library(&lab);
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("X"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); t.sound("record_scratch", {at:"alarm", volume:70}); return t.items();"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let t = lab.engine.open().desk.now().project.timelines[0].clone();
    let layout = editor_core::lay_out(&t);
    let sound = layout
        .items
        .iter()
        .find(|p| matches!(t.items[p.index].what, editor_core::What::Sound { .. }))
        .expect("sound");
    // "alarm" is the 4th word of the sentence at 100 s. The clip starts about 0.12 s before "Right".
    let clip = &t.main[layout.clips[0].index];
    let word_frame = clip
        .offset_of(Ticks::from_seconds(100.0 + 2.0 * 0.3), t.rate)
        .0;
    let hit_frame = sound.from.0 + (0.4 * 30.0) as i64;
    assert!(
        (hit_frame - word_frame).abs() <= 1,
        "hit at {hit_frame}, word at {word_frame}"
    );
}

#[test]
fn a_failing_script_changes_nothing() {
    let lab = lab("fail");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let desk = lab.engine.open().desk;
    let before = (desk.now().step, desk.now().project);
    let answer = run(
        &lab,
        r#"const t = timeline("Half"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); throw new Error("oops");"#,
    );
    assert!(answer.failed());
    assert!(
        answer.text.contains("oops") && answer.text.contains("Nothing was changed"),
        "{}",
        answer.text
    );
    assert!(answer.text.contains("Line 1"), "{}", answer.text);
    assert_eq!(desk.now().step, before.0);
    assert_eq!(desk.now().project, before.1);
    // Also a mistake that Claude can fix is a failure with a plain sentence, and has a receipt.
    let answer = run(
        &lab,
        r#"const t = timeline("Half"); t.add("m1", {from:"so the alarm goes off", to:"words that are never said"});"#,
    );
    assert!(
        answer.failed() && answer.text.contains("words_not_found"),
        "{}",
        answer.text
    );
    assert_eq!(desk.now().project, before.1);
    let receipts =
        std::fs::read_to_string(lab.claude.folder.join("receipts.jsonl")).expect("receipts");
    assert_eq!(receipts.lines().count(), 2);
    assert!(receipts.lines().all(|l| l.contains("Failed")));
}

#[test]
fn an_endless_loop_is_stopped() {
    let lab = lab("loop");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let began = Instant::now();
    let answer = run(&lab, "timeline('A'); while (true) {}");
    let took = began.elapsed();
    assert!(
        answer.failed() && answer.text.contains("too_slow"),
        "{}",
        answer.text
    );
    assert!(took < Duration::from_secs(8), "{took:?}");
    assert_eq!(
        lab.engine.open().desk.now().project.timelines[0].name,
        "Edit 1"
    );
}

#[test]
fn too_much_memory_is_stopped() {
    let lab = lab("memory");
    let answer = run(
        &lab,
        "const a = []; while (true) { a.push(new Array(100000).fill(1)); }",
    );
    assert!(answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("too_much_memory") || answer.text.contains("too_slow"),
        "{}",
        answer.text
    );
    // And the next script still works: nothing was left in a bad state.
    assert!(!run(&lab, "return 1 + 1").failed());
}

#[test]
fn no_clock_no_random_no_files() {
    let lab = lab("sandbox");
    for script in [
        "return Math.random()",
        "return Date.now()",
        "return new Date()",
        "return require('fs')",
        "return fetch('http://x')",
        "return readFile('a')",
        "return std.open('a')",
    ] {
        assert!(run(&lab, script).failed(), "{script} should not work");
    }
}

#[test]
fn a_person_editing_during_a_script_runs_it_again() {
    let lab = lab("moved");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let desk = lab.engine.open().desk;
    let runs = Arc::new(AtomicU32::new(0));
    let (d, r) = (desk.clone(), runs.clone());
    lab.claude.before_commit(move |attempt| {
        r.fetch_add(1, Ordering::Relaxed);
        if attempt == 1 {
            d.edit(
                "Rename",
                &[Command::RenameProject {
                    name: "The person was here".into(),
                }],
            )
            .expect("the person edits");
        }
    });
    let answer = run(
        &lab,
        r#"const t = timeline("Again"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); return "done""#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert_eq!(
        runs.load(Ordering::Relaxed),
        2,
        "it ran again on the new project"
    );
    let project = desk.now().project;
    assert_eq!(
        project.name, "The person was here",
        "the person's change is kept"
    );
    assert!(
        project
            .timelines
            .iter()
            .any(|t| t.name == "Again" && t.main.len() == 1),
        "and so is the script's"
    );
    // The person at every try: it gives up after three, and changes nothing.
    let d = desk.clone();
    lab.claude.before_commit(move |n| {
        d.edit(
            "Rename",
            &[Command::RenameProject {
                name: format!("again {n}"),
            }],
        )
        .expect("the person edits");
    });
    let step = desk.now().step;
    let answer = run(&lab, r#"timeline().rename("Never"); return 1"#);
    assert!(
        answer.failed() && answer.text.contains("person_is_editing"),
        "{}",
        answer.text
    );
    assert!(
        desk.now()
            .project
            .timelines
            .iter()
            .all(|t| t.name != "Never")
    );
    assert_eq!(desk.now().step, step + 3, "only the person's three steps");
}

#[test]
fn the_person_tells_claude_what_they_changed() {
    let lab = lab("told");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    assert!(!run(&lab, "return 1").failed());
    lab.engine
        .open()
        .desk
        .edit(
            "Rename project",
            &[Command::RenameProject {
                name: "Mine".into(),
            }],
        )
        .expect("edit");
    let answer = run(&lab, "return project()");
    assert!(
        answer
            .text
            .contains("since you last looked: Rename project"),
        "{}",
        answer.text
    );
    let again = run(&lab, "return 1");
    assert!(
        !again.text.contains("by the person"),
        "told only once: {}",
        again.text
    );
}

#[test]
fn files_and_deleting_are_refused() {
    let lab = lab("refuse");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    // No command takes a path, and the editor's own refusal stands behind that.
    let mut draft = lab.engine.open().desk.draft();
    let media = Media {
        id: MediaId(0),
        name: "x".into(),
        path: "C:/other.mp4".into(),
        fingerprint: "x".into(),
        kind: MediaKind::Image {
            width: 1,
            height: 1,
        },
        word_fixes: Vec::new(),
    };
    for command in [
        Command::AddMedia { media },
        Command::RemoveMedia {
            media: MediaId(1),
            with_clips: true,
        },
        Command::EmptyBin,
        Command::RelinkMedia {
            media: MediaId(1),
            path: "C:/x".into(),
            fingerprint: "x".into(),
            kind: MediaKind::Image {
                width: 1,
                height: 1,
            },
        },
    ] {
        let refused =
            apply(&mut draft.project, &draft.library, By::CLAUDE, &command).expect_err("refused");
        assert_eq!(refused.code, "person_only");
    }
    for script in [
        "return openFile('C:/other.mp4')",
        "t = timeline('A'); return t.remove('m1')",
        "return emptyBin()",
        "return t.add('C:/x.mp4', {from:1, to:2})",
    ] {
        let answer = run(&lab, script);
        assert!(answer.failed(), "{script}: {}", answer.text);
    }
    assert_eq!(lab.engine.open().desk.now().project.media.len(), 1);
    // Removing a clip only switches it off: it can come back.
    let answer = run(
        &lab,
        r#"const t = timeline("R"); const a = t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); t.remove(a.clips[0]); return t.clips()"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let t = lab.engine.open().desk.now().project.timelines[0].clone();
    assert!(
        t.main.iter().all(|c| !c.is_live()) && !t.main.is_empty(),
        "still there, switched off"
    );
}

#[test]
fn a_new_claude_waits_for_allow() {
    let lab = lab("allow");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let who = Who::mcp("A new Claude");
    let (claude, w) = (lab.claude.clone(), who.clone());
    let sent = std::thread::spawn(move || {
        door::run_script_as(&claude, &w, r#"timeline("Allowed"); return 1"#)
    });
    wait_until(|| {
        !editor_engine::Assistant::status(lab.claude.as_ref())
            .connections
            .is_empty()
    });
    let status = editor_engine::Assistant::status(lab.claude.as_ref());
    assert_eq!(status.connections.len(), 1);
    assert!(!status.connections[0].allowed);
    assert!(!sent.is_finished(), "nothing runs before Allow");
    assert_eq!(
        lab.engine.open().desk.now().project.timelines[0].name,
        "Edit 1"
    );
    editor_engine::Assistant::order(
        lab.claude.as_ref(),
        AssistantOrder::Allow {
            connection: who.id.clone(),
        },
    );
    let answer = sent.join().expect("thread");
    assert!(!answer.failed(), "{}", answer.text);
    // Remembered in a file.
    let saved = std::fs::read_to_string(lab.claude.folder.join("connections.json")).expect("file");
    assert!(saved.contains("A new Claude") && saved.contains("true"));
    // Removing it makes it ask again.
    editor_engine::Assistant::order(
        lab.claude.as_ref(),
        AssistantOrder::Remove {
            connection: who.id.clone(),
        },
    );
    assert!(
        editor_engine::Assistant::status(lab.claude.as_ref())
            .connections
            .is_empty()
    );
}

#[test]
fn stop_ends_a_running_script_and_pauses() {
    let lab = lab("stop");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let claude = lab.claude.clone();
    let runner = std::thread::spawn(move || {
        door::run_script(
            &claude,
            "timeline('Long'); let n = 0; while (true) { n++; }",
        )
    });
    wait_until(|| {
        matches!(
            editor_engine::Assistant::status(lab.claude.as_ref()).state,
            editor_messages::AssistantState::Working { .. }
        )
    });
    std::thread::sleep(Duration::from_millis(200));
    editor_engine::Assistant::order(lab.claude.as_ref(), AssistantOrder::Stop);
    let answer = runner.join().expect("thread");
    assert!(
        answer.failed() && answer.text.contains("Stop"),
        "{}",
        answer.text
    );
    // Paused: reading works, changing does not.
    assert!(!run(&lab, "return project()").failed());
    let answer = run(&lab, "timeline('Nope'); return 1");
    assert!(
        answer.failed() && answer.text.contains("paused"),
        "{}",
        answer.text
    );
    editor_engine::Assistant::order(lab.claude.as_ref(), AssistantOrder::Continue);
    assert!(!run(&lab, "timeline('Yes'); return 1").failed());
}

#[test]
fn limits_stop_videos_before_anything_changes() {
    let lab = lab("limits");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let script = r#"const t = timeline("V"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); t.export({name:"V"}); return 1"#;
    let desk = lab.engine.open().desk;
    // The disk: nobody has a million gigabytes.
    crate::lock(&lab.claude.settings).min_free_gb = 1_000_000;
    let step = desk.now().step;
    let answer = run(&lab, script);
    assert!(
        answer.failed() && answer.text.contains("disk_low"),
        "{}",
        answer.text
    );
    assert_eq!(desk.now().step, step);
    // Videos per hour.
    crate::lock(&lab.claude.settings).min_free_gb = 0;
    crate::lock(&lab.claude.settings).videos_per_hour = 2;
    *crate::lock(&lab.claude.exports) =
        vec![editor_desk::seconds_now(), editor_desk::seconds_now()];
    let answer = run(&lab, script);
    assert!(
        answer.failed() && answer.text.contains("video_limit"),
        "{}",
        answer.text
    );
    assert_eq!(desk.now().step, step);
}

#[test]
fn natural_cuts_are_warned_about() {
    let lab = lab("natural");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    // Starts and ends inside a sentence.
    let answer = run(
        &lab,
        r#"const t = timeline("W"); return t.add("m1", {from:"alarm goes", to:"we are"})"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("middle of a sentence"),
        "{}",
        answer.text
    );
    // Between sentences: no warning.
    let answer = run(
        &lab,
        r#"const t = timeline("W"); return t.add("m1", {from:"so the alarm goes off", to:"we are fine"})"#,
    );
    assert!(
        !answer.text.contains("middle of a sentence"),
        "{}",
        answer.text
    );
    // Said twice: Claude is told where, and is not left to guess.
    let answer = run(
        &lab,
        r#"const t = timeline("W"); return t.zoom({at:"alpha", amount:1.3})"#,
    );
    assert!(answer.failed());
}

#[test]
fn pauses_shorten_to_a_breath_between_sentences_only() {
    let lab = lab("pauses");
    // Sentences of 2.4 s with a 3 s pause after each, and a pause inside the second one.
    let plants = [
        (10.0, "One two three four five six seven eight."),
        (
            16.4,
            "Nine ten eleven twelve thirteen fourteen fifteen sixteen.",
        ),
        (
            23.0,
            "Seventeen eighteen nineteen twenty twenty-one twenty-two twenty-three twenty-four.",
        ),
    ];
    video(&lab, "Talk.mp4", 120.0, &plants);
    let answer = run(
        &lab,
        r#"const t = timeline("P"); return t.add("m1", {from:"one two three", to:"twenty-four", pauses:"gentle"})"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let t = lab.engine.open().desk.now().project.timelines[0].clone();
    let cuts: Vec<f64> = t
        .main
        .iter()
        .filter(|c| !c.is_live())
        .map(|c| c.length.seconds(t.rate))
        .collect();
    // Each cut leaves a breath: no pause is closed to nothing.
    let quiet_before: f64 = 3.0;
    for cut in &cuts {
        assert!(*cut < quiet_before - 0.3, "{cut}");
    }
    let live: Vec<f64> = t
        .main
        .iter()
        .filter(|c| c.is_live())
        .map(|c| c.length.seconds(t.rate))
        .collect();
    assert!(live.iter().all(|l| *l >= 2.0), "{live:?}");
}

#[test]
fn many_moments_in_any_order_and_changes_by_id() {
    let lab = lab("many");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"
        const t = timeline("Best of");
        const parts = [["it was a trap", "it was a trap"], ["not a single one", "not a single one"], ["so the alarm goes off", "we are fine"]];
        const made = parts.map(p => t.add("m1", {from: p[0], to: p[1]}));
        t.move(made[2].clips[0], {first: true});
        t.trim(made[0].clips[0], {end: 500.0 + 1.0});
        t.speed(made[1].clips[0], 1.5);
        t.fade(made[1].clips[0], {in: 0.2, out: 0.3});
        t.reframe([made[0].clips[0], made[1].clips[0]], {scale: 1.25, alternate: true});
        t.flash({at: made[1].at}); t.shake({at: 6, for: 0.4}); t.black({at: 7, for: 0.5}); t.grey({at: 3, for: 1});
        t.cover({at: 1, for: 2, box: [0, 0.8, 1, 1]});
        t.place("m1", {at: 2, for: 2, x: 0.8, y: 0.2});
        t.captions({on: true, look: "bold"});
        return t.clips();
    "#,
    );
    // m1 is a video, so place works as a second video on top.
    assert!(!answer.failed(), "{}", answer.text);
    let t = lab.engine.open().desk.now().project.timelines[0].clone();
    let order: Vec<i64> = t
        .main
        .iter()
        .filter(|c| c.is_live())
        .map(|c| (c.start.seconds() / 100.0).round() as i64)
        .collect();
    assert_eq!(
        order,
        vec![1, 5, 4],
        "the alarm (100 s) first, then the trap (500 s), then 400 s: {order:?}"
    );
}

#[test]
fn search_and_the_description_are_short() {
    assert!(crate::help::search("zoom to a face").len() < 1600);
    assert!(crate::help::EXECUTE.contains("natural") || crate::help::EXECUTE.contains("Natural"));
}

/// Threads start when they like, especially when other programs are building.
fn wait_until(mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < until, "waited too long");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// ---- The MCP address, with a real client ----

fn raw_post(address: &str, host: &str, origin: Option<&str>) -> String {
    use std::io::{Read, Write};
    let port = address
        .rsplit(':')
        .next()
        .and_then(|p| p.split('/').next())
        .unwrap_or("0");
    let mut stream = std::net::TcpStream::connect(format!("127.0.0.1:{port}")).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    let origin = origin.map_or(String::new(), |o| format!("Origin: {o}\r\n"));
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"x","version":"1"}}}"#;
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: {host}\r\n{origin}Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).expect("write");
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    answer.lines().next().unwrap_or("").to_string()
}

#[test]
fn a_fresh_client_lists_two_tools_and_runs_the_example_over_mcp() {
    use rmcp::ServiceExt;
    use rmcp::model::{CallToolRequestParams, ContentBlock};
    use rmcp::transport::StreamableHttpClientTransport;
    let lab = lab("mcp");
    library(&lab);
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let claude = start_with(
        &lab.engine,
        Options {
            home: Some(lab.home.clone()),
            port: Some(0),
            no_server: false,
        },
    )
    .expect("start");
    let address = claude.address();
    assert!(address.starts_with("http://127.0.0.1:"), "{address}");
    // The person presses Allow when the new Claude shows up.
    let over = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let person = {
        let (claude, over) = (claude.clone(), over.clone());
        std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(20);
            while Instant::now() < until && !over.load(std::sync::atomic::Ordering::Relaxed) {
                for c in editor_engine::Assistant::status(claude.as_ref())
                    .connections
                    .iter()
                    .filter(|c| !c.allowed)
                {
                    editor_engine::Assistant::order(
                        claude.as_ref(),
                        AssistantOrder::Allow {
                            connection: c.id.clone(),
                        },
                    );
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        })
    };
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let (tools, text) = runtime.block_on(async {
        let client =
            ().serve(StreamableHttpClientTransport::from_uri(address.as_str()))
                .await
                .expect("client");
        let tools = client.list_all_tools().await.expect("tools");
        let script = EXAMPLE.replace(
            "\"m1\"",
            &format!(
                "\"m{}\"",
                lab.engine.open().desk.now().project.media[0].id.0
            ),
        );
        let arguments = serde_json::json!({ "code": script })
            .as_object()
            .cloned()
            .unwrap_or_default();
        let result = client
            .call_tool(CallToolRequestParams::new("execute").with_arguments(arguments))
            .await
            .expect("call");
        let text: String = result
            .content
            .iter()
            .filter_map(|c| {
                if let ContentBlock::Text(t) = c {
                    Some(t.text.clone())
                } else {
                    None
                }
            })
            .collect();
        assert_ne!(result.is_error, Some(true), "{text}");
        let search = client
            .call_tool(
                CallToolRequestParams::new("search").with_arguments(
                    serde_json::json!({ "query": "zoom" })
                        .as_object()
                        .cloned()
                        .unwrap_or_default(),
                ),
            )
            .await
            .expect("search");
        assert!(format!("{:?}", search.content).contains("t.zoom"));
        let _ = client.cancel().await;
        (tools, text)
    });
    let mut names: Vec<String> = tools.iter().map(|t| t.name.to_string()).collect();
    names.sort();
    assert_eq!(names, ["execute", "search"]);
    assert!(text.contains("alarm goes off"), "{text}");
    assert_eq!(
        lab.engine
            .open()
            .desk
            .now()
            .project
            .timelines
            .iter()
            .filter(|t| t.name == "Pull up")
            .count(),
        1
    );
    // A web page is kept out: wrong Host, or any Origin.
    let ok = raw_post(
        &address,
        &format!(
            "127.0.0.1:{}",
            address
                .rsplit(':')
                .next()
                .unwrap_or("")
                .trim_end_matches("/mcp")
        ),
        None,
    );
    assert!(ok.contains("200"), "{ok}");
    assert!(raw_post(&address, "evil.example", None).contains("403"));
    assert!(raw_post(&address, "127.0.0.1", Some("https://evil.example")).contains("403"));
    over.store(true, std::sync::atomic::Ordering::Relaxed);
    person.join().expect("person");
}

#[test]
fn the_command_line_runs_a_script_and_a_wrong_secret_does_not() {
    use std::io::{Read, Write};
    let lab = lab("cli");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let claude = start_with(
        &lab.engine,
        Options {
            home: Some(lab.home.clone()),
            port: Some(0),
            no_server: false,
        },
    )
    .expect("start");
    let answer =
        crate::cli::send(Some(lab.home.clone()), "execute", "return 1 + 1").expect("answer");
    assert_eq!(answer["ok"], true);
    assert!(
        answer["text"].as_str().unwrap_or("").starts_with('2'),
        "{answer}"
    );
    // The bridge is off unless it is set up.
    let status = crate::cli::send(Some(lab.home.clone()), "bridge", "status").expect("answer");
    assert!(
        status["text"].as_str().unwrap_or("").starts_with("Off"),
        "{status}"
    );
    // Without the secret from the file, nothing runs.
    let port = claude
        .address()
        .rsplit(':')
        .next()
        .unwrap_or("0")
        .trim_end_matches("/mcp")
        .to_string();
    let mut stream = std::net::TcpStream::connect(format!("127.0.0.1:{port}")).expect("connect");
    let body = r#"{"tool":"execute","input":"return 1"}"#;
    let request = format!(
        "POST /do HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer wrong\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).expect("write");
    let mut text = String::new();
    let _ = stream.read_to_string(&mut text);
    assert!(text.starts_with("HTTP/1.1 401"), "{text}");
}

// ---- The 5 clip job on the long stream ----

/// The long test video: the file named by EDITOR_TEST_VIDEO, else Downloads/videoplayback.mp4 in the home folder.
fn long_video() -> std::path::PathBuf {
    if let Some(video) = std::env::var_os("EDITOR_TEST_VIDEO") {
        return video.into();
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
    std::path::PathBuf::from(home).join("Downloads").join("videoplayback.mp4")
}

/// A stand-in for a fresh Claude doing the 5 clip job, and the length of everything it is told.
/// The video is the real file when it is there (read only, for its length); the words are made up, at
/// the size of the real ones (about 1.8 words a second).
#[test]
fn the_five_clip_job_on_the_long_stream_stays_under_40000_tokens() {
    let lab = lab("long");
    library(&lab);
    let plants: Vec<(f64, String)> = (0..10).map(|i| (900.0 + i as f64 * 840.0, format!("Moment{i} one is here. And moment{i} two follows. Then moment{i} three ends it!"))).collect();
    let plants: Vec<(f64, &str)> = plants.iter().map(|(t, s)| (*t, s.as_str())).collect();
    let desk = lab.engine.open().desk;
    let mut length = 9060.0;
    let probed = long_video().as_path()
        .exists()
        .then(|| {
            lab.engine
                .open()
                .media
                .probe(long_video().as_path())
                .ok()
        })
        .flatten();
    let id = match probed {
        Some(media) => {
            length = media.kind.length().map_or(length, |l| l.seconds());
            let id = desk
                .edit("Add", &[Command::AddMedia { media }])
                .expect("add")
                .made
                .media[0];
            let (words, quiet) = talk(&plants, length);
            desk.heard(
                id,
                HeardPart {
                    span: Span {
                        from: Ticks::ZERO,
                        to: Ticks::from_seconds(length),
                    },
                    words,
                    quiet,
                    finished: true,
                },
                None,
            );
            id
        }
        None => video(&lab, "Stream.mp4", length, &plants),
    };
    let m = format!("m{}", id.0);
    let mut told = 0usize;
    let mut wrote = 0usize;
    let mut step = |script: String| -> String {
        let answer = door::run_script(&lab.claude, &script);
        assert!(!answer.failed(), "{}\n{script}", answer.text);
        told += answer.text.chars().count();
        wrote += script.chars().count();
        answer.text
    };
    let first = step("return project()".into());
    assert!(
        !first.contains("videoplayback") || first.contains("m"),
        "{first}"
    );
    assert!(!first.contains("Downloads"), "no path is told: {first}");
    step(format!("return outline(\"{m}\", {{step: 300}})"));
    // Reads three minutes around eight places that looked good in the outline.
    step(format!(
        "return [1500, 2400, 3300, 4200, 5100, 6000, 6900, 7800].map(s => words(\"{m}\", s, s + 180)).join(\"\\n\")"
    ));
    step(format!("return find(\"{m}\", \"moment3 one is here\")"));
    // Five clips, two moments each from across the stream, with zooms, a sound and a label.
    let mut script = String::new();
    for clip in 0..5 {
        let (a, b) = (clip * 2, clip * 2 + 1);
        script.push_str(&format!(
            "{{ const t = timeline(undefined, {{shape: \"tall_fit\"}});\n  t.add(\"{m}\", {{from: \"moment{a} one is here\", to: \"moment{a} three ends it\", pauses: \"gentle\"}});\n  t.add(\"{m}\", {{from: \"moment{b} one is here\", to: \"moment{b} three ends it\"}});\n  t.zoom({{at: \"moment{a} two follows\", amount: 1.4, arrive: 0.3, for: 1.5}});\n  t.sound(\"record_scratch\", {{at: \"moment{b} three\", volume: 70, talk: 40}});\n  t.text(\"Wait for it\", {{at: \"moment{a} one\", for: 2, enter: \"pop\"}});\n  out.push(t.check()); }}\n"
        ));
    }
    let answer = step(format!(
        "const out = [];\n{script}return out.map(c => c.length + \" | \" + c.warnings);"
    ));
    assert!(answer.lines().count() >= 5, "{answer}");
    let tokens = told / 4;
    let wrote_tokens = wrote / 4;
    let startup = (crate::help::EXECUTE.len() + crate::help::SEARCH.len()) / 4;
    println!(
        "long stream {length:.0} s: answers {tokens} tokens, scripts {wrote_tokens} tokens, start-up {startup} tokens"
    );
    assert!(tokens < 40_000, "{tokens} tokens");
    let t = desk.now().project;
    // One edit holds all five clips (a project has one edit).
    assert_eq!(t.timelines.len(), 1);
    assert!(t.timelines[0].main.iter().filter(|c| c.is_live()).count() >= 5);
}

#[test]
#[ignore = "prints what Claude would see"]
fn show_answers() {
    let lab = lab("show");
    library(&lab);
    video(&lab, "Stream.mp4", 900.0, PLANTS);
    for script in [
        "return project()",
        "return outline('m1', {step: 300})",
        "return words('m1', 98, 108)",
        "return find('m1', 'we are fine')",
        "return sounds('stop')",
        "const t = timeline('Best', {shape:'tall_fit'}); const a = t.add('m1', {from:'so the alarm goes off', to:'we are fine'}); const b = t.add('m1', {from:'not a single one', to:'single'}); t.zoom({at:'we are', amount:1.5}); t.text('Hi', {at:'alarm', for: 2}); t.sound('record_scratch', {at:'alarm'}); return {a, b, check: t.check()}",
        "const t = timeline('Best'); return [t.clips(), t.items()]",
        "return history()",
    ] {
        let answer = run(&lab, script);
        println!("--- {script}\n{}\n", answer.text);
    }
}

#[test]
fn words_that_are_not_written_down_yet_are_a_plain_wait() {
    // Stand-ins for Whisper and its model, so this test does not depend on what is installed here.
    // The file below does not exist, so Whisper is never started.
    let tools_folder =
        std::env::temp_dir().join(format!("editor-claude-fake-whisper-{}", std::process::id()));
    for file in ["models/turbo.bin", "whisper/whisper-cli.exe"] {
        let path = tools_folder.join(file);
        std::fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        std::fs::write(&path, b"stand-in").expect("stand-in");
    }
    let mut tools = Tools::find();
    tools.whisper = tools_folder.clone();
    let lab = lab_with("waiting", tools);
    let media = Media {
        id: MediaId(0),
        name: "New.mp4".into(),
        path: "C:/nowhere/new.mp4".into(),
        fingerprint: "new".into(),
        kind: MediaKind::Video {
            length: Ticks::from_seconds(600.0),
            rate: Rate::THIRTY,
            width: 640,
            height: 360,
            has_sound: true,
        },
        word_fixes: Vec::new(),
    };
    let desk = lab.engine.open().desk;
    desk.edit("Add", &[Command::AddMedia { media }])
        .expect("add");
    let answer = run(&lab, r#"return words("m2", 0, 60)"#);
    assert!(
        answer.failed()
            && answer.text.contains("words_not_ready")
            && answer.text.contains("Getting the words of New.mp4 for 0:00 to 1:00")
            && answer.text.contains("0%")
            && answer.text.contains("Call again"),
        "{}",
        answer.text
    );
    // The ask is kept when the call ends: exactly that stretch is being made, with its own line.
    let jobs = lab.engine.open().media.jobs();
    assert!(
        jobs.iter().any(|j| matches!(j.kind, editor_messages::JobKind::Words { .. })
            && j.title.contains("0:00 to 1:00")),
        "{jobs:?}"
    );
    // A search and a spelling fix use the words that exist, and say what is missing. They start nothing.
    let found = run(&lab, r#"return find("m2", "hello")"#);
    assert!(
        found.text.contains("No words are made for this file yet"),
        "{}",
        found.text
    );
    let asks = lab.engine.open().media.jobs().len();
    assert_eq!(asks, jobs.len(), "a search must not ask for words");
    assert!(
        run(&lab, "return project()")
            .text
            .contains("words: not made yet")
    );
    let _ = std::fs::remove_dir_all(&tools_folder);
}

#[test]
fn what_the_person_set_by_hand_is_left_alone() {
    let lab = lab("hand");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("H"); return t.add("m1", {from:"so the alarm goes off", to:"we are fine"}).clips[0]"#,
    );
    let clip = answer
        .text
        .lines()
        .find(|l| l.starts_with('c') && l[1..].chars().all(|c| c.is_ascii_digit()))
        .expect("the clip")
        .to_string();
    let id = clip.trim_start_matches('c').parse().expect("a clip id");
    let start = lab.engine.open().desk.now().project.timelines[0].main[0].start;
    lab.engine
        .open()
        .desk
        .edit(
            "Trim",
            &[Command::Trim {
                clip: editor_core::ClipId(id),
                edge: editor_core::Edge::Start,
                to: start + Ticks::from_seconds(1.0),
            }],
        )
        .expect("the person trims");
    let answer = run(
        &lab,
        &format!(
            r#"const t = timeline("H"); t.trim("{clip}", {{start: {}}}); return 1"#,
            start.seconds()
        ),
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(answer.text.contains("left alone"), "{}", answer.text);
    let t = lab.engine.open().desk.now().project.timelines[0].clone();
    assert_eq!(
        t.clip(editor_core::ClipId(id)).map(|c| c.start),
        Some(start + Ticks::from_seconds(1.0)),
        "the person's trim stands"
    );
}

/// Makes a 12 second clip of the real long stream, with ffmpeg. Heavy, so only when asked for.
#[test]
#[ignore = "runs ffmpeg on the long stream"]
fn a_short_clip_of_the_long_stream_is_really_exported() {
    let lab = lab("export");
    let video = long_video();
    let path = video.as_path();
    let media = lab.engine.open().media.probe(path).expect("probe");
    let desk = lab.engine.open().desk;
    let id = desk
        .edit("Add", &[Command::AddMedia { media }])
        .expect("add")
        .made
        .media[0];
    let began = Instant::now();
    let answer = run(
        &lab,
        &format!(
            r#"const t = timeline("Real"); t.add("m{}", {{from: 5000, to: 5012}}); t.export({{name: "Real clip"}}); return t.check()"#,
            id.0
        ),
    );
    println!("{}\n({:.1} s)", answer.text, began.elapsed().as_secs_f64());
    assert!(!answer.failed(), "{}", answer.text);
}

#[test]
fn removing_an_edit_moves_it_to_the_bin_and_it_can_come_back() {
    let lab = lab("bin");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let desk = lab.engine.open().desk;
    assert!(!run(&lab, r#"const t = timeline("Gone"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); return t.remove(t.id)"#).failed());
    let project = desk.now().project;
    assert!(project.timelines.iter().all(|t| t.name != "Gone"));
    assert_eq!(project.bin.len(), 1, "in the bin, not destroyed");
    assert!(
        !run(
            &lab,
            &format!(r#"restore("t{}")"#, project.bin[0].timeline.id.0)
        )
        .failed()
    );
    assert!(
        desk.now()
            .project
            .timelines
            .iter()
            .any(|t| t.name == "Gone" && !t.main.is_empty())
    );
}

// ---- The architect's second round ----

/// A permit that says yes, and writes down every id it gave and every id it was told about.
#[derive(Default)]
struct Pretend {
    asked: std::sync::Mutex<Vec<String>>,
    settled: std::sync::Mutex<Vec<(String, bool)>>,
}

impl door::Permit for Pretend {
    fn ask(&self, videos: &[door::Wanted]) -> Result<Vec<String>, String> {
        let mut asked = crate::lock(&self.asked);
        let ids: Vec<String> = videos
            .iter()
            .map(|v| format!("job{}-{}", asked.len(), v.name))
            .collect();
        asked.extend(ids.clone());
        Ok(ids)
    }

    fn done(&self, jobs: &[String], made: bool) {
        crate::lock(&self.settled).extend(jobs.iter().map(|j| (j.clone(), made)));
    }
}

fn pretend_who(permit: &Arc<Pretend>) -> Who {
    Who {
        permit: Some(permit.clone()),
        ..Who::cli()
    }
}

/// Every id that was allowed is settled, once, and none that was not.
fn all_settled_once(permit: &Pretend) {
    let asked = crate::lock(&permit.asked).clone();
    let mut settled: Vec<String> = crate::lock(&permit.settled)
        .iter()
        .map(|(j, _)| j.clone())
        .collect();
    settled.sort();
    let mut wanted = asked.clone();
    wanted.sort();
    assert_eq!(settled, wanted, "asked {asked:?}");
}

/// The bridge counts a video by what it is made of: a renamed copy is the same video, a change is not.
#[test]
fn a_copy_of_an_edit_is_the_same_video_for_the_permit() {
    let lab = lab("same_video");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let desk = lab.engine.open().desk;
    let first = desk.now().project.media[0].id.0;
    let script = format!(
        r#"const t = timeline("V"); t.add("m{first}", {{from:"so the alarm goes off", to:"we are fine"}}); return 1"#
    );
    assert!(!run(&lab, &script).failed());
    let original = desk.now().project.timelines[0].id;
    desk.edit(
        "Copy",
        &[Command::CopyTimeline {
            timeline: original,
            name: "Another name".into(),
        }],
    )
    .expect("the person copies it");
    let project = desk.now().project;
    let (a, b) = (&project.timelines[0], &project.timelines[1]);
    assert_ne!(a.main[0].id, b.main[0].id, "a copy has its own ids");
    let print = |t, size| door::edit_fingerprint(&project, t, size);
    assert_eq!(print(a, ExportSize::P1080), print(b, ExportSize::P1080));
    assert_ne!(
        print(a, ExportSize::P1080),
        print(a, ExportSize::SameAsVideo)
    );

    let copy = b.id;
    let clip = b.main[0].id;
    desk.edit(
        "Quieter",
        &[Command::ChangeClips {
            clips: vec![clip],
            to: editor_core::ClipChange {
                volume: Some(50),
                ..Default::default()
            },
        }],
    )
    .expect("the person changes the copy");
    let project = desk.now().project;
    let changed = project.timeline(copy).expect("copy");
    assert_ne!(
        door::edit_fingerprint(&project, &project.timelines[0], ExportSize::P1080),
        door::edit_fingerprint(&project, changed, ExportSize::P1080)
    );
}

#[test]
fn a_permit_is_never_left_open() {
    let lab = lab("permit");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let desk = lab.engine.open().desk;
    let moment = r#"const t = timeline("V"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"});"#;
    let first = lab.engine.open().desk.now().project.media[0].id.0;

    // The person keeps changing things: three tries, no video, and the two allowed names are settled.
    let permit = Arc::new(Pretend::default());
    let d = desk.clone();
    lab.claude.before_commit(move |n| {
        d.edit(
            "Rename",
            &[Command::RenameProject {
                name: format!("again {n}"),
            }],
        )
        .expect("the person edits");
    });
    let script = format!("{moment} t.export({{name:'Same'}}); t.export({{name:'Same'}}); return 1")
        .replace("m1", &format!("m{first}"));
    let answer = door::run_script_as(&lab.claude, &pretend_who(&permit), &script);
    assert!(
        answer.failed() && answer.text.contains("person_is_editing"),
        "{}",
        answer.text
    );
    assert_eq!(
        crate::lock(&permit.asked).len(),
        2,
        "two exports with one name are two jobs"
    );
    all_settled_once(&permit);
    assert!(crate::lock(&permit.settled).iter().all(|(_, made)| !made));

    // The second run wants other names: what the first was allowed is given back before the new ones are asked.
    let permit = Arc::new(Pretend::default());
    let d = desk.clone();
    lab.claude.before_commit(move |n| {
        if n == 1 {
            d.edit(
                "Rename",
                &[Command::RenameProject {
                    name: "once".into(),
                }],
            )
            .expect("the person edits");
        }
    });
    let script = format!("{moment} t.export({{name:'N ' + history()[0].split(' ')[0]}}); return 1")
        .replace("m1", &format!("m{first}"));
    let _ = door::run_script_as(&lab.claude, &pretend_who(&permit), &script);
    assert!(
        crate::lock(&permit.asked).len() >= 2,
        "asked again for the new name"
    );
    all_settled_once(&permit);

    // The script throws on its second run.
    let permit = Arc::new(Pretend::default());
    let d = desk.clone();
    lab.claude.before_commit(move |n| {
        if n == 1 {
            d.edit(
                "Rename",
                &[Command::RenameProject {
                    name: "twice".into(),
                }],
            )
            .expect("the person edits");
        }
    });
    let script = format!("{moment} t.export({{name:'Throws'}}); if (history()[0].includes('Rename')) throw new Error('on purpose'); return 1").replace("m1", &format!("m{first}"));
    let answer = door::run_script_as(&lab.claude, &pretend_who(&permit), &script);
    assert!(answer.failed(), "{}", answer.text);
    assert_eq!(crate::lock(&permit.asked).len(), 1);
    all_settled_once(&permit);
}

#[test]
fn one_jump_cut_is_one_warning_with_its_clip_and_a_fix() {
    let lab = lab("jump");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("J"); t.add("m1", {from:"so the alarm goes off", to:"so the alarm goes off"}); t.add("m1", {from:"and we are fine", to:"and we are fine"}); return t.check().warnings"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert_eq!(answer.text.matches("Fix:").count(), 1, "{}", answer.text);
    assert!(
        answer.text.contains("same shot")
            && answer.text.contains("t.reframe")
            && answer.text.contains(" c"),
        "{}",
        answer.text
    );
    // The old rules of this crate are gone: nothing is said twice.
    assert_eq!(
        answer.text.matches("jump cut").count(),
        0,
        "{}",
        answer.text
    );
}

#[test]
fn shortening_pauses_is_the_rule_of_the_window() {
    let lab = lab("shorten");
    let plants = [
        (10.0, "One two three four five six seven eight."),
        (
            16.4,
            "Nine ten eleven twelve thirteen fourteen fifteen sixteen.",
        ),
        (
            23.0,
            "Seventeen eighteen nineteen twenty twenty-one twenty-two twenty-three twenty-four.",
        ),
    ];
    video(&lab, "Talk.mp4", 120.0, &plants);
    // Later, on the clips that add made, and the answer carries the rule's own notes.
    let answer = run(
        &lab,
        r#"const t = timeline("P"); const a = t.add("m1", {from:"one two three", to:"twenty-four"}); return t.shorten_pauses(a.clips, "strong")"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("Shortened") || answer.text.contains("No pauses"),
        "{}",
        answer.text
    );
    // A number of seconds is not a strength any more.
    let answer = run(
        &lab,
        r#"const t = timeline(); return t.add("m1", {from:"one two three", to:"twenty-four", pauses: 1.2})"#,
    );
    assert!(
        answer.failed() && answer.text.contains("gentle"),
        "{}",
        answer.text
    );
}

#[test]
fn cuts_land_in_the_quiet_next_to_the_words_and_never_in_the_next_one() {
    let lab = lab("cutpoints");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    run(
        &lab,
        r#"const t = timeline("C"); return t.add("m1", {from:"so the alarm goes off", to:"we are fine"})"#,
    );
    let state = lab.engine.open().desk.now();
    let t = &state.project.timelines[0];
    let clip = t.main.iter().find(|c| c.is_live()).expect("a clip");
    let speech = state.library.speech.values().next().expect("words");
    // "So" is the first word, heard at 100.0; the neighbour before it ends well before the start.
    let before = speech
        .words
        .iter()
        .rev()
        .find(|w| w.end <= Ticks::from_seconds(100.0))
        .expect("a word before");
    assert!(
        clip.start >= before.end && clip.start <= Ticks::from_seconds(100.0),
        "starts in the pause before the first word: {:?}",
        clip.start
    );
    let last = speech
        .words
        .iter()
        .find(|w| w.text.starts_with("fine"))
        .expect("fine");
    let after = speech
        .words
        .iter()
        .find(|w| w.start >= last.end)
        .expect("a word after");
    let end = clip.end(t.rate);
    assert!(
        end >= last.end && end <= after.start,
        "ends in the pause after the last word: {end:?}"
    );
    // t.cut with words leaves the words next to the cut whole.
    let answer = run(
        &lab,
        r#"const t = timeline("C"); return t.cut("and we are fine", {why: "test"})"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
}

#[test]
fn a_bad_colour_is_refused_with_a_good_one_to_copy() {
    let lab = lab("colour");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r##"const t = timeline("K"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); return t.text("Hi", {at: 1, colour: "red"})"##,
    );
    assert!(
        answer.failed()
            && answer.text.contains("#ffcc00")
            && answer.text.contains("Nothing was changed"),
        "{}",
        answer.text
    );
    let answer = run(
        &lab,
        r##"const t = timeline("K"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); return t.text("Hi", {at: 1, background: "#00"})"##,
    );
    assert!(
        answer.failed() && answer.text.contains("background"),
        "{}",
        answer.text
    );
    let answer = run(
        &lab,
        r##"const t = timeline("K"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); return t.text("Hi", {at: 1, colour: "#ffcc00", background: "#000000cc"})"##,
    );
    assert!(!answer.failed(), "{}", answer.text);
}

#[test]
fn when_the_words_failed_claude_is_told_so_without_a_path() {
    // Whisper is looked for in an empty folder, so the model is missing, and its message names that folder.
    let mut tools = Tools::find();
    let empty =
        std::env::temp_dir().join(format!("editor-claude-no-whisper-{}", std::process::id()));
    std::fs::create_dir_all(&empty).expect("folder");
    tools.whisper = empty.clone();
    let lab = lab_with("failed", tools.clone());
    let clip = lab.home.join("tone.mp4");
    let made = tools
        .ffmpeg()
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=3",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=320x180:d=3",
            "-shortest",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&clip)
        .status();
    if !made.is_ok_and(|s| s.success()) {
        println!("ffmpeg is not here: this test cannot run");
        return;
    }
    let open = lab.engine.open();
    let media = open.media.probe(&clip).expect("probe");
    let id = open
        .desk
        .edit("Add", &[Command::AddMedia { media }])
        .expect("add")
        .made
        .media[0];
    open.media.new_files(&[id]);
    let asking = open.media.clone();
    std::thread::spawn(move || {
        asking.wait_for_words(
            id,
            Ticks::ZERO,
            Ticks::from_seconds(3.0),
            Duration::from_secs(60),
        )
    });
    let until = Instant::now() + Duration::from_secs(60);
    while !open
        .media
        .statuses()
        .iter()
        .any(|s| s.id == id && matches!(s.words, editor_messages::WordsStatus::Failed { .. }))
    {
        assert!(Instant::now() < until, "Whisper never failed");
        std::thread::sleep(Duration::from_millis(50));
    }
    let answer = door::run_script(&lab.claude, &format!(r#"return words("m{}", 0, 3)"#, id.0));
    assert!(
        answer.failed()
            && answer.text.contains("words_failed")
            && answer.text.contains("speech model is missing"),
        "{}",
        answer.text
    );
    assert!(
        !answer.text.contains("run the same script again") && !answer.text.contains("a minute"),
        "{}",
        answer.text
    );
    let folder = empty.to_string_lossy().to_string();
    assert!(
        !answer.text.contains(&folder)
            && !answer.text.contains("turbo.bin.")
            && !answer.text.contains("C:\\")
            && !answer.text.contains("C:/"),
        "{}",
        answer.text
    );
    let project = door::run_script(&lab.claude, "return project()");
    assert!(
        project.text.contains("words: FAILED") && !project.text.contains(&folder),
        "{}",
        project.text
    );
    let outline = door::run_script(&lab.claude, &format!(r#"return outline("m{}")"#, id.0));
    assert!(
        outline.text.contains("could not be written down"),
        "{}",
        outline.text
    );
    let _ = std::fs::remove_dir_all(&empty);
}

#[test]
fn a_new_visit_moves_since_and_it_is_saved() {
    let lab = lab("visit");
    let who = |session: &str| Who::mcp("Claude Code").in_visit(Some(session.to_string()));
    let since = || editor_engine::Assistant::status(lab.claude.as_ref()).connections[0].since;
    let ask = |who: &Who, now: u64| {
        let claude = lab.claude.clone();
        claude.admit_at(who, Duration::from_millis(1), now).ok();
    };
    // The first call writes the connection down; allow it.
    ask(&who("one"), 1000);
    editor_engine::Assistant::order(
        lab.claude.as_ref(),
        AssistantOrder::Allow {
            connection: who("one").id,
        },
    );
    assert_eq!(since(), 1000);
    ask(&who("one"), 1100);
    assert_eq!(since(), 1000, "the same session: the same visit");
    ask(&who("two"), 5000);
    assert_eq!(
        since(),
        5000,
        "a session not seen before starts a new visit"
    );
    assert!(
        std::fs::read_to_string(lab.claude.folder.join("connections.json"))
            .expect("file")
            .contains("5000")
    );
    // The bridge has no session: after 30 minutes of quiet.
    let bridge = Who::bridge(Arc::new(Pretend::default()));
    ask(&bridge, 10_000);
    let bridge_since = || {
        editor_engine::Assistant::status(lab.claude.as_ref())
            .connections
            .iter()
            .find(|c| c.id == "bridge")
            .map(|c| c.since)
    };
    assert_eq!(bridge_since(), Some(10_000));
    ask(&bridge, 10_000 + 29 * 60);
    assert_eq!(bridge_since(), Some(10_000));
    ask(&bridge, 10_000 + 29 * 60 + 31 * 60);
    assert_eq!(bridge_since(), Some(10_000 + 60 * 60));
}

#[test]
fn the_video_limit_message_has_no_path() {
    let lab = lab("nopath");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    crate::lock(&lab.claude.settings).videos_per_hour = 1;
    *crate::lock(&lab.claude.exports) = vec![editor_desk::seconds_now()];
    let answer = run(
        &lab,
        r#"const t = timeline("V"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); t.export({name:"V"}); return 1"#,
    );
    assert!(
        answer.failed()
            && answer.text.contains("video_limit")
            && !answer.text.contains("settings.json")
            && !answer
                .text
                .contains(&lab.home.to_string_lossy().to_string()),
        "{}",
        answer.text
    );
}

/// REHEARSAL, not a test. Opens the long stream with the demo's words (the same ones `seed_words` puts in),
/// serves MCP on port 4342 and waits until a file named `stop` appears in its home, so that a Claude can work
/// on it over MCP. Run: cargo test -p editor-claude --lib rehearsal_server -- --ignored --nocapture
#[test]
#[ignore = "rehearsal: serves the long stream over MCP until the file `stop` appears"]
fn rehearsal_server() {
    use editor_media::ears::Ears;
    use editor_media::words::{Heard, correct_at_delay, span_of};
    let words_file =
        std::env::var("REHEARSAL_WORDS").expect("REHEARSAL_WORDS: the json with the words");
    let lab = lab("rehearsal");
    library(&lab);
    let open = lab.engine.open();
    let media = open
        .media
        .probe(long_video().as_path())
        .expect("probe");
    let length = media.kind.length().expect("length").seconds();
    let id = open
        .desk
        .edit("Add", &[Command::AddMedia { media }])
        .expect("add")
        .made
        .media[0];
    open.media.new_files(&[id]);
    let dir = open.media.cache_folder(id).expect("cache folder");
    let began = Instant::now();
    while !(dir.join("audio16k.s16").exists() && dir.join("loud.bin").exists()) {
        assert!(
            began.elapsed() < Duration::from_secs(30 * 60),
            "the sound pass took too long"
        );
        std::thread::sleep(Duration::from_millis(500));
    }
    println!("sound pass: {:.0} s", began.elapsed().as_secs_f64());
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(words_file).expect("read")).expect("json");
    let heard: Vec<Heard> = json["words"]
        .as_array()
        .expect("words")
        .iter()
        .filter_map(|w| {
            Some(Heard {
                start: w["start"].as_f64()?,
                end: w["end"].as_f64()?,
                text: w["text"].as_str()?.to_string(),
            })
        })
        .collect();
    let loudness = std::fs::read(dir.join("loud.bin")).expect("loud.bin");
    let ears = Ears::new(loudness.clone());
    let words = correct_at_delay(&heard, &ears, 0.0, length, 0.0);
    let part = HeardPart {
        span: span_of(0.0, length),
        words,
        quiet: ears.quiet_spans(0.0, length),
        finished: true,
    };
    open.desk.heard(id, part, Some(loudness));
    open.desk.wait_until_saved();
    std::fs::create_dir_all(lab.home.join("claude")).expect("folder");
    std::fs::write(
        lab.home.join("claude").join("connections.json"),
        r#"[{"id":"mcp:rehearsal","name":"rehearsal","since":1,"allowed":true}]"#,
    )
    .expect("allow");
    let claude = start_with(
        &lab.engine,
        Options {
            home: Some(lab.home.clone()),
            port: Some(4342),
            no_server: false,
        },
    )
    .expect("start");
    println!(
        "READY {} home={} m{}",
        claude.address(),
        lab.home.display(),
        id.0
    );
    while !lab.home.join("stop").exists() {
        std::thread::sleep(Duration::from_millis(500));
    }
}

// ---- What the testers sent back ----

/// What the script returned, without the notes the door adds around it.
fn returned(answer: &door::Answer) -> String {
    answer
        .text
        .lines()
        .filter(|l| {
            !l.starts_with("The person changed")
                && !l.starts_with("step s")
                && !l.starts_with("The person sees this")
                && !l.starts_with("The app window is closed")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A video whose words, silences and loudness are exactly as given, for the cases the made-up talk cannot make.
pub fn video_with(
    lab: &Lab,
    name: &str,
    length: f64,
    words: &[(f64, f64, &str)],
    quiet: &[(f64, f64)],
    loudness: Option<Vec<u8>>,
) -> MediaId {
    let id = video(lab, name, length, &[]);
    let words: Vec<Word> = words
        .iter()
        .map(|(a, b, text)| Word {
            start: Ticks::from_seconds(*a),
            end: Ticks::from_seconds(*b),
            text: text.to_string(),
            unsure: false,
        })
        .collect();
    let quiet: Vec<Span> = quiet
        .iter()
        .map(|(a, b)| Span {
            from: Ticks::from_seconds(*a),
            to: Ticks::from_seconds(*b),
        })
        .collect();
    let desk = lab.engine.open().desk;
    desk.forget_speech(id);
    desk.heard(
        id,
        HeardPart {
            span: Span {
                from: Ticks::ZERO,
                to: Ticks::from_seconds(length),
            },
            words,
            quiet,
            finished: true,
        },
        loudness,
    );
    id
}

/// Whisper stretched "purposes" over the pause after it, and the silence was not heard as silence.
const STRETCHED: &[(f64, f64, &str)] = &[
    (100.0, 100.25, "No,"),
    (100.3, 100.55, "it's"),
    (100.6, 100.9, "only"),
    (100.95, 101.2, "for"),
    (101.25, 101.9, "decorative"),
    (101.95, 105.9, "purposes."),
    (104.9, 105.15, "Stop"),
    (105.2, 105.7, "avoiding"),
    (105.75, 106.1, "the"),
    (106.15, 106.9, "question."),
];

fn stretched_loudness() -> Vec<u8> {
    let mut loud = vec![3u8; 20_000];
    for (a, b) in [(100.0, 102.4), (104.9, 107.0)] {
        for bin in loud
            .iter_mut()
            .take((b * 100.0) as usize)
            .skip((a * 100.0) as usize)
        {
            *bin = 60;
        }
    }
    loud
}

#[test]
fn the_last_moment_stops_after_its_last_word_and_not_in_the_next_sentence() {
    let lab = lab("stretched");
    video_with(
        &lab,
        "Stream.mp4",
        200.0,
        STRETCHED,
        &[],
        Some(stretched_loudness()),
    );
    let answer = run(
        &lab,
        r#"const t = timeline("E"); t.add("m1", {from:"it's only for decorative", to:"only for decorative purposes", pauses:"gentle"}); return t.check()"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let project = lab.engine.open().desk.now().project;
    let t = &project.timelines[0];
    let end = t.main.last().expect("a clip").end(t.rate).seconds();
    assert!(
        end < 103.5,
        "the clip ends at {end} s, in the next sentence"
    );
    assert!(
        end > 102.3,
        "the clip ends at {end} s, before the word is said"
    );
    assert!(
        !answer.text.contains("Stop"),
        "the next sentence is heard: {}",
        answer.text
    );
}

#[test]
fn a_video_that_ends_in_the_next_sentence_is_warned_about() {
    let lab = lab("ending");
    video_with(
        &lab,
        "Stream.mp4",
        200.0,
        STRETCHED,
        &[],
        Some(stretched_loudness()),
    );
    let answer = run(
        &lab,
        r#"const t = timeline("E"); const a = t.add("m1", {from:"it's only for decorative", to:"only for decorative purposes"}); t.trim(a.clips[0], {end: 105.4}); return t.check().warnings"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("the video ends") && answer.text.contains("t.trim"),
        "{}",
        answer.text
    );
}

#[test]
fn claude_takes_back_its_own_last_step_but_not_the_persons() {
    let lab = lab("undo");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let desk = lab.engine.open().desk;
    assert!(!run(&lab, r#"const t = timeline("U"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); t.text("Hi",{at:1,for:2})"#).failed());
    assert!(!desk.now().project.timelines[0].main.is_empty());
    // Not in a script that also changes things.
    let mixed = run(&lab, r#"timeline("U").text("x",{at:1,for:2}); undo()"#);
    assert!(mixed.failed(), "{}", mixed.text);
    let undone = run(&lab, "undo()");
    assert!(!undone.failed(), "{}", undone.text);
    assert!(undone.text.contains("Took back"), "{}", undone.text);
    assert!(
        desk.now()
            .project
            .timelines
            .iter()
            .all(|t| t.main.is_empty()),
        "the clip is gone"
    );
    let history = run(&lab, "return history()");
    assert!(history.text.contains("(undone)"), "{}", history.text);
    // The person's step is theirs.
    let before = desk.history().now;
    desk.edit(
        "Rename",
        &[Command::RenameTimeline {
            timeline: desk.now().project.timelines[0].id,
            name: "Mine".into(),
        }],
    )
    .expect("rename");
    let refused = run(&lab, "undo()");
    assert!(refused.text.contains("person's"), "{}", refused.text);
    assert!(desk.history().now > before, "the person's step stays");
    assert_eq!(desk.now().project.timelines[0].name, "Mine");
}

#[test]
fn a_removed_clip_comes_back_with_restore() {
    let lab = lab("restore-clip");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("R"); const a = t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); t.remove(a.clips[0]); return a.clips[0]"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let clip = returned(&answer).trim().to_string();
    assert_eq!(
        returned(&run(&lab, "return timeline('R').check().pieces")).trim(),
        "0"
    );
    assert!(!run(&lab, &format!("restore(\"{clip}\")")).failed());
    assert_eq!(
        returned(&run(&lab, "return timeline('R').check().pieces")).trim(),
        "1"
    );
}

#[test]
fn a_long_moment_ended_by_words_is_warned_about() {
    let lab = lab("far-end");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("C"); return t.add("m1", {from:"so the alarm goes off", to:"it was a trap", near:"1:40"}).warn"#,
    );
    assert!(
        answer
            .text
            .contains("\"it was a trap\" is first said after the start at 8:2"),
        "{}",
        answer.text
    );
}

#[test]
fn warnings_are_always_a_list_and_the_check_is_short() {
    let lab = lab("shape-of-check");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let clean = run(
        &lab,
        r#"const t = timeline("C"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); const w = t.check().warnings; return Array.isArray(w) + " " + w.length"#,
    );
    assert_eq!(returned(&clean).trim(), "true 0", "{}", clean.text);
    // A long moment shows the start and the end of the piece, and everything on request.
    let script = |opts: &str| {
        format!(
            r#"const t = timeline("C"); t.add("m1", {{from:"so the alarm goes off", to:"it was a trap", near:"1:40"}}); return t.check({opts}).heard"#
        )
    };
    let short = run(&lab, &script("")).text;
    let full = run(&lab, &script("{full:true}")).text;
    assert!(short.contains("..."), "{short}");
    assert!(full.len() > short.len() && !full.contains("..."), "{full}");
}

#[test]
fn reframe_says_at_once_when_joins_are_still_the_same_and_when_the_zoom_adds_up() {
    let lab = lab("reframe-says");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("F");
const a = t.add("m1", {from:"so the alarm goes off", to:"so the alarm goes off"});
const b = t.add("m1", {from:"and we are fine", to:"and we are fine"});
const c = t.add("m1", {from:"pull up pull up", to:"pull up pull up"});
const jumps = t.check().warnings;
const some = t.reframe([a.clips[0], c.clips[0]], {scale:1.25, alternate:true});
const all = t.reframe(undefined, {scale:1.25});
const z = t.zoom({at:"pull up", which:1, amount:1.5});
return {jumps, some, all, z};"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    // Both clips of a jump cut are named, c1 as well as c2.
    let jumps = answer.text.split("some:").next().unwrap_or("");
    assert!(jumps.contains("3 places"), "{}", answer.text);
    // Naming only some leaves a join, and the answer says to name all.
    assert!(
        answer.text.contains("still have the same framing"),
        "{}",
        answer.text
    );
    // 1.5x on top of a clip at 1.25x is 1.9x, said when the zoom is made.
    assert!(answer.text.contains("1.9x"), "{}", answer.text);
}

#[test]
fn the_streams_own_captions_are_warned_about_when_the_picture_is_zoomed() {
    let lab = lab("burnt");
    let id = video(&lab, "Stream.mp4", 600.0, PLANTS);
    lab.engine.open().desk.learn(
        id,
        editor_core::Facts {
            words_on_picture: Some(true),
            ..Default::default()
        },
    );
    let answer = run(
        &lab,
        r#"const t = timeline("B"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); t.reframe(undefined, {scale:1.25}); return t.check().warnings"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("captions") && answer.text.contains("t.cover"),
        "{}",
        answer.text
    );
    // Covered for the whole edit, the warning is gone.
    let answer = run(
        &lab,
        r#"const t = timeline("B"); t.cover({at:0, for:600, box:[0,0.72,1,1]}); return t.check().warnings"#,
    );
    assert!(!answer.text.contains("own captions"), "{}", answer.text);
}

#[test]
fn search_understands_shorter_and_history() {
    assert!(crate::help::search("make it shorter").contains("shorten_pauses"));
    assert!(crate::help::search("history").contains("undo()"));
}

#[test]
fn sounds_without_a_question_lists_the_whole_library_and_the_project_hides_it() {
    let lab = lab("library-list");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    library(&lab);
    assert!(
        run(&lab, "return sounds('')")
            .text
            .contains("record_scratch")
    );
    let answer = run(
        &lab,
        r#"const t = timeline("S"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); t.sound("record_scratch", {at:"alarm"}); return project()"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        !answer.text.contains("record_scratch"),
        "the app's own sound is not one of the person's files: {}",
        answer.text
    );
    assert!(answer.text.contains("Stream.mp4"), "{}", answer.text);
}

#[test]
fn numbers_no_video_has_are_refused() {
    let lab = lab("numbers");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    for script in [
        r#"const t = timeline("O"); t.text("x", {at:0, for:1e15})"#,
        r#"const t = timeline("O"); const a = t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); t.speed(a.clips[0], NaN)"#,
        r#"const t = timeline("O"); t.zoom({at:1, until:2, amount:NaN})"#,
    ] {
        let answer = run(&lab, script);
        assert!(answer.failed(), "{script}: {}", answer.text);
    }
    // Nothing was made: not even the edit.
    assert_eq!(lab.engine.open().desk.now().project.timelines.len(), 1);
}

#[test]
fn an_edit_of_a_day_is_not_exported() {
    let lab = lab("day-long");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("Long"); const a = t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); t.freeze(a.clips[0], 100.6, {for:90000}); t.export({name:"Long"})"#,
    );
    assert!(answer.failed(), "{}", answer.text);
    assert!(answer.text.contains("hours long"), "{}", answer.text);
    assert!(
        lab.engine
            .open()
            .desk
            .now()
            .project
            .timelines
            .iter()
            .all(|t| t.name != "Long"),
        "nothing was changed"
    );
}

#[test]
fn one_script_cannot_make_thousands_of_edits_or_changes() {
    let lab = lab("caps");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(&lab, "for (let i = 0; i < 3000; i++) timeline('T' + i);");
    assert!(answer.failed(), "{}", answer.text);
    assert_eq!(lab.engine.open().desk.now().project.timelines.len(), 1);
    let answer = run(
        &lab,
        r#"const t = timeline("Many"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); for (let i = 0; i < 2100; i++) t.text("x", {at:1, for:2});"#,
    );
    assert!(answer.failed(), "{}", answer.text);
    assert!(answer.text.contains("at most"), "{}", answer.text);
}

#[test]
fn a_call_that_is_not_a_function_says_what_to_do() {
    let lab = lab("not-a-function");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("N"); return t.items().split("\n")"#,
    );
    assert!(answer.failed());
    assert!(answer.text.contains("give lists"), "{}", answer.text);
}

// ---- The bug round after the testers ----

/// The sound goes on across the cut, and the words look fine: only the sound can tell.
#[test]
fn a_cut_in_the_middle_of_sound_is_warned_about_even_when_the_words_look_fine() {
    let lab = lab("sound-edges");
    let words = [
        (100.0, 100.3, "We"),
        (100.35, 100.6, "just"),
        (100.65, 100.9, "lost"),
        (100.95, 101.3, "our"),
        (101.35, 102.5, "captain."),
    ];
    // Loud from 95 s to 110 s, with no pause anywhere near.
    let mut loud = vec![3u8; 20_000];
    for bin in loud.iter_mut().take(11_000).skip(9_500) {
        *bin = 60;
    }
    video_with(&lab, "Stream.mp4", 200.0, &words, &[], Some(loud));
    let answer = run(
        &lab,
        r#"const t = timeline("S"); const a = t.add("m1", {from:100.0, to:102.5}); return {a: a.warn, w: t.check().warnings}"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("sound is going on") && answer.text.contains("in the middle of sound"),
        "{}",
        answer.text
    );
    // The fade the warning asks for clears it.
    let answer = run(
        &lab,
        r#"const t = timeline("S"); const c = JSON.stringify(t.clips()).match(/c\d+/)[0]; t.fade(c, {in: 0.15, out: 0.3}); return t.check().warnings"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        !answer.text.contains("in the middle of sound"),
        "{}",
        answer.text
    );
}

#[test]
fn a_cut_in_a_pause_is_not_warned_about() {
    let lab = lab("sound-edges-quiet");
    let words = [(100.0, 100.3, "We"), (100.35, 101.5, "lost.")];
    let mut loud = vec![3u8; 20_000];
    for bin in loud.iter_mut().take(10_160).skip(10_000) {
        *bin = 60;
    }
    video_with(&lab, "Stream.mp4", 200.0, &words, &[], Some(loud));
    let answer = run(
        &lab,
        r#"const t = timeline("S"); t.add("m1", {from:"we", to:"lost"}); return t.check().warnings"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(!answer.text.contains("middle of sound"), "{}", answer.text);
}

/// Game sound or music under a whole stream: a pause is not silent, but it is still a pause.
#[test]
fn a_cut_in_a_pause_over_steady_background_sound_is_not_warned_about() {
    let lab = lab("sound-edges-background");
    let words = [(100.0, 100.3, "We"), (100.35, 101.5, "lost.")];
    let mut loud = vec![45u8; 20_000];
    for bin in loud.iter_mut().take(10_160).skip(10_000) {
        *bin = 70;
    }
    video_with(&lab, "Stream.mp4", 200.0, &words, &[], Some(loud));
    let answer = run(
        &lab,
        r#"const t = timeline("S"); t.add("m1", {from:"we", to:"lost"}); return t.check().warnings"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(!answer.text.contains("middle of sound"), "{}", answer.text);
}

#[test]
fn speeds_the_editor_does_not_have_are_refused() {
    let lab = lab("speeds");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    for speed in ["0", "1e-7", "-3", "5", "500"] {
        let script = format!(
            r#"const t = timeline("P"); const a = t.add("m1", {{from:"so the alarm goes off", to:"we are fine"}}); t.speed(a.clips[0], {speed})"#
        );
        let answer = run(&lab, &script);
        assert!(answer.failed(), "speed {speed}: {}", answer.text);
        assert!(answer.text.contains("t.speed"), "{}", answer.text);
    }
    // Real speeds still work, as a factor and as a percent.
    for speed in ["0.5", "2", "150"] {
        let script = format!(
            r#"const t = timeline("P"); const a = t.add("m1", {{from:"so the alarm goes off", to:"we are fine"}}); t.speed(a.clips[0], {speed})"#
        );
        let answer = run(&lab, &script);
        assert!(!answer.failed(), "speed {speed}: {}", answer.text);
    }
}

#[test]
fn words_on_screen_have_a_length_and_a_size_limit() {
    let lab = lab("text-limits");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    for body in [
        r#"t.text("word ".repeat(200000), {at:0, for:2})"#,
        r#"t.text("Hi", {at:0, for:2, size:9000})"#,
        r#"t.text("Hi", {at:0, for:2, size:0})"#,
    ] {
        let script = format!(
            r#"const t = timeline("X"); t.add("m1", {{from:"so the alarm goes off", to:"we are fine"}}); {body}"#
        );
        let answer = run(&lab, &script);
        assert!(answer.failed(), "{body}: {}", answer.text);
        assert!(answer.text.len() < 1000, "{}", answer.text.len());
    }
}

#[test]
fn a_cover_that_runs_past_the_end_stops_with_the_video() {
    let lab = lab("cover-end");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("C"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); t.cover({at:0, for:200, box:[0,0.78,1,1]}); return t.check()"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("stops with the video"),
        "{}",
        answer.text
    );
    let project = lab.engine.open().desk.now().project;
    let layout = editor_core::lay_out(&project.timelines[0]);
    assert_eq!(layout.length, layout.main_length, "the edit did not grow");
}

#[test]
fn something_that_still_runs_past_the_end_is_warned_about_by_check() {
    let lab = lab("late-item");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    // The text starts in the second piece, which is then trimmed to end before the text does.
    let answer = run(
        &lab,
        r#"const t = timeline("L");
t.add("m1", {from:"so the alarm goes off", to:"we are fine"});
const b = t.add("m1", {from:"pull up pull up", to:"pull up pull up"});
t.text("Hi", {at:"pull up", which:1, for:2});
t.trim(b.clips[0], {end: 300.5});
return t.check().warnings"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("longer than its video"),
        "{}",
        answer.text
    );
}

#[test]
fn a_clip_of_a_missing_file_is_warned_about_and_look_says_it_plainly() {
    let lab = lab("missing-file");
    let id = video(&lab, "Stream.mp4", 600.0, PLANTS);
    let path = lab
        .home
        .join("nowhere")
        .join("secret-folder")
        .join("Stream.mp4");
    std::fs::remove_file(&path).expect("remove");
    let answer = run(
        &lab,
        r#"const t = timeline("M"); const a = t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); return {a: a.warn, w: t.check().warnings}"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(answer.text.contains("MISSING"), "{}", answer.text);
    assert!(!answer.text.contains("secret-folder"), "{}", answer.text);
    let looked = run(&lab, &format!("look('m{}', [1])", id.0));
    assert!(looked.failed(), "{}", looked.text);
    assert!(looked.text.contains("MISSING"), "{}", looked.text);
    assert!(!looked.text.contains("secret-folder"), "{}", looked.text);
}

#[test]
fn captions_take_their_look_and_can_be_switched_off() {
    let lab = lab("captions-look");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("K"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); return t.captions({on:true, look:"bold", words:4})"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    // Nothing covers the stream's own captions: Claude is told.
    assert!(answer.text.contains("t.cover"), "{}", answer.text);
    let style = lab.engine.open().desk.now().project.timelines[0]
        .captions
        .clone();
    assert_eq!(style.look, editor_core::CaptionLook::Bold);
    assert_eq!(style.words, 4);
    let answer = run(&lab, r#"timeline("K").captions({on:false})"#);
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        !lab.engine.open().desk.now().project.timelines[0]
            .captions
            .on
    );
}

#[test]
fn shortened_pauses_do_not_bring_back_the_same_framing_warning() {
    let lab = lab("pauses-framing");
    // Twelve sentences of 3 s, 6 s apart, and a pause of about 3 s after each.
    let words: Vec<(f64, f64, String)> = (0..12)
        .flat_map(|i| {
            let a = 100.0 + i as f64 * 6.0;
            vec![
                (a, a + 1.4, format!("one{i}")),
                (a + 1.5, a + 3.0, format!("two{i}.")),
            ]
        })
        .collect();
    let list: Vec<(f64, f64, &str)> = words.iter().map(|(a, b, s)| (*a, *b, s.as_str())).collect();
    let quiet: Vec<(f64, f64)> = (0..12)
        .map(|i| (100.0 + i as f64 * 6.0 + 3.05, 100.0 + i as f64 * 6.0 + 6.0))
        .collect();
    video_with(&lab, "Stream.mp4", 200.0, &list, &quiet, None);
    let answer = run(
        &lab,
        r#"const t = timeline("R");
t.add("m1", {from:100, to:133});
t.add("m1", {from:136, to:169});
t.reframe(undefined, {scale:1.25, alternate:true});
const made = t.shorten_pauses(undefined, "medium");
return {made, w: t.check().warnings.filter(w => w.includes("same framing"))}"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(answer.text.contains("Shortened"), "{}", answer.text);
    assert!(
        !answer.text.contains("Two pieces of the same shot"),
        "{}",
        answer.text
    );
}

#[test]
fn claude_cannot_save_more_than_the_changes_of_an_hour() {
    let lab = lab("hour-cap");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    *crate::lock(&lab.claude.changes) = vec![(editor_desk::seconds_now(), 5990)];
    let step = lab.engine.open().desk.now().step;
    let answer = run(
        &lab,
        r#"const t = timeline("F"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); for (let i = 0; i < 20; i++) t.text("w" + i, {at:1, for:2});"#,
    );
    assert!(answer.failed(), "{}", answer.text);
    assert!(answer.text.contains("last hour"), "{}", answer.text);
    assert_eq!(lab.engine.open().desk.now().step, step, "nothing was saved");
    // An hour later it works again.
    *crate::lock(&lab.claude.changes) = vec![(editor_desk::seconds_now() - 3700, 5990)];
    let answer = run(
        &lab,
        r#"const t = timeline("F"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"}); t.text("w", {at:1, for:2});"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
}

#[test]
fn a_long_failure_is_short_when_claude_reads_it() {
    let long = "Can't draw the words: ".to_string() + &"word ".repeat(100_000);
    assert!(crate::host::short(&long).chars().count() <= 303);
    assert_eq!(crate::host::short("fine"), "fine");
}
