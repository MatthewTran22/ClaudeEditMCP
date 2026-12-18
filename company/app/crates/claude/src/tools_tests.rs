//! The four things the founder found when Claude used the real app on a real project (17 December).
//! Each test is named in company/FIELD_NOTES.md.

use editor_core::{Command, MediaId, Span, Ticks};
use editor_media::Tools;

use crate::door;
use crate::reel_tests::raw_reel;
use crate::tests::{Lab, lab, run, video};

/// A folder name that must never reach Claude.
const FOLDER: &str = "sunrise-folder-xyz";

/// A real video of `seconds` seconds without sound, or a one-picture jpg, made by ffmpeg.
pub(crate) fn make(lab: &Lab, file: &str, seconds: u32) -> Option<MediaId> {
    let tools = Tools::find();
    let folder = lab.home.join(FOLDER).join("pasted");
    std::fs::create_dir_all(&folder).expect("folder");
    let path = folder.join(file);
    let mut ffmpeg = tools.ffmpeg();
    if file.ends_with(".jpg") {
        ffmpeg.args([
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=200x120",
            "-frames:v",
            "1",
        ]);
    } else {
        ffmpeg.args([
            "-f",
            "lavfi",
            "-i",
            &format!("testsrc=s=320x180:r=30:d={seconds}"),
            "-pix_fmt",
            "yuv420p",
        ]);
    }
    if !ffmpeg.arg(&path).status().is_ok_and(|s| s.success()) {
        println!("ffmpeg is not here: this test cannot run");
        return None;
    }
    let open = lab.engine.open();
    let media = open.media.probe(&path).expect("probe");
    let id = open
        .desk
        .edit("Add", &[Command::AddMedia { media }])
        .expect("add")
        .made
        .media[0];
    Some(id)
}

fn path_of(lab: &Lab, id: MediaId) -> std::path::PathBuf {
    let now = lab.engine.open().desk.now();
    now.project.media(id).expect("media").path.clone().into()
}

fn say(answer: &door::Answer) -> String {
    answer.text.clone()
}

// ---- 1. Looking at the finished edit with a file missing ----

#[test]
fn looking_at_the_edit_works_when_an_overlay_picture_is_missing() {
    let lab = lab("look-missing-picture");
    let Some(video) = make(&lab, "stream.mp4", 12) else {
        return;
    };
    let Some(picture) = make(&lab, "lake-sunrise.jpg", 1) else {
        return;
    };
    let answer = run(
        &lab,
        &format!(
            r#"const t = timeline("Look");
t.add("m{v}", {{from:1, to:10}});
t.place("m{p}", {{at:1, for:5, x:0.8, y:0.25, width:0.3}});
return t.items()"#,
            v = video.0,
            p = picture.0
        ),
    );
    assert!(!answer.failed(), "{}", say(&answer));
    let item = lab.engine.open().desk.now().project.timelines[0].items[0].id;
    std::fs::remove_file(path_of(&lab, picture)).expect("remove the picture");

    // A time as a word, as a list, and as {at}: all give a picture, with the missing thing named.
    for call in [
        "t.look('0:03')",
        "t.look({at:'0:03'})",
        "t.look(['0:03', '0:08'])",
        "look(t, ['0:03'])",
        "look('t1', 3)",
    ] {
        let answer = run(&lab, &format!("const t = timeline('Look'); return {call}"));
        assert!(!answer.failed(), "{call}: {}", say(&answer));
        assert_eq!(answer.pictures.len(), 1, "{call}: {}", say(&answer));
        assert!(answer.pictures[0].len() > 1000, "{call}: a real picture");
        let text = say(&answer);
        assert!(
            text.contains(&format!("i{} (lake-sunrise.jpg)", item.0)),
            "{call}: {text}"
        );
        assert!(
            text.contains("find it again in the editor"),
            "{call}: {text}"
        );
        for raw in ["Error opening", "No such file", "in#0", FOLDER, "pasted"] {
            assert!(!text.contains(raw), "{call}: {raw} in {text}");
        }
    }
}

#[test]
fn looking_at_a_time_gives_that_time_with_the_zoom_drawn() {
    let lab = lab("look-times");
    let Some(video) = make(&lab, "stream.mp4", 12) else {
        return;
    };
    let ask = |script: &str| {
        let answer = run(
            &lab,
            &format!(
                r#"const t = timeline("Look"); t.add("m{}", {{from:1, to:10}}); {script}"#,
                video.0
            ),
        );
        assert!(!answer.failed(), "{}", say(&answer));
        answer
    };
    let first = ask("return t.look(['0:03', '0:08'])");
    // The answer names the times that were asked for, not the fixed start, middle and end.
    assert!(
        first.text.contains("0:03") && first.text.contains("0:08"),
        "{}",
        first.text
    );
    assert!(
        !first.text.contains("start") && !first.text.contains("middle"),
        "{}",
        first.text
    );
    // A zoom from 2 s to 6 s changes the picture inside it and leaves the one after it alone.
    run(
        &lab,
        r#"timeline("Look").zoom({at:2, for:4, amount:2, aim:[0.2,0.2], arrive:0})"#,
    );
    let items = run(&lab, "return timeline('Look').items()");
    assert!(
        items.text.contains("zoom 2.00x aim 0.20,0.20"),
        "{}",
        items.text
    );
    let second = ask("return t.look(['0:03', '0:08'])");
    assert_ne!(
        first.pictures[0], second.pictures[0],
        "the zoom shows in the picture"
    );
    let one = ask("return t.look('0:08')");
    let after = ask("return t.look(['0:08'])");
    assert_eq!(one.pictures[0], after.pictures[0]);
    // A time past the end is said plainly.
    let late = run(&lab, "return timeline('Look').look('5:00')");
    assert!(
        late.failed() && late.text.contains("past its end"),
        "{}",
        late.text
    );
}

// ---- 2. No folder and no program text, from any command ----

#[test]
fn no_folder_and_no_program_text_reaches_claude() {
    // The file is there, but ffmpeg cannot read it: its own message names the whole path.
    let lab = lab("no-paths");
    let id = video(&lab, "Stream.mp4", 60.0, &[]);
    let answer = run(&lab, &format!("return look('m{}', [3])", id.0));
    let text = say(&answer);
    for raw in [
        "secret-folder",
        "nowhere",
        "in#0",
        "Error opening",
        "No such file",
        "Invalid data",
    ] {
        assert!(!text.contains(raw), "{raw} in {text}");
    }
    assert!(text.contains("could not read"), "{text}");
    // A missing file, and a folder with a name that must stay private.
    let Some(picture) = make(&lab, "lake-sunrise.jpg", 1) else {
        return;
    };
    std::fs::remove_file(path_of(&lab, picture)).expect("remove");
    for script in [
        format!("return look('m{}', [0])", picture.0),
        format!("return words('m{}', 0, 3)", picture.0),
        format!("return outline('m{}')", picture.0),
        format!(
            "const t = timeline('P'); t.add('m1', {{from:1, to:30}}); t.place('m{}', {{at:1, for:2}}); return t.look('0:03')",
            picture.0
        ),
        format!(
            "try {{ return look('m{}', [0]) }} catch (e) {{ return 'caught: ' + e.message }}",
            picture.0
        ),
    ] {
        let answer = run(&lab, &script);
        let text = say(&answer);
        for raw in [FOLDER, "pasted", "in#0", "Error opening", "No such file"] {
            assert!(!text.contains(raw), "{script}: {raw} in {text}");
        }
    }
}

// ---- 3. Every command can be found by its own name ----

/// In the sandbox, but not for Claude to look up.
/// `console` is `log` under another name; `performance` is the JavaScript engine's own (its clock is switched off).
const INTERNAL: &[&str] = &["console", "performance"];
/// The parts of `t` that are not commands.
const NOT_COMMANDS: &[&str] = &["id", "name", "toString"];

#[test]
fn every_command_of_the_sandbox_is_found_by_its_name() {
    let lab = lab("every-command");
    let answer = run(
        &lab,
        r#"const t = timeline("K");
return "COMMANDS " + JSON.stringify({globals: Object.keys(globalThis), edit: Object.keys(t)})"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let line = answer
        .text
        .lines()
        .find(|l| l.starts_with("COMMANDS "))
        .expect("the list");
    let list: serde_json::Value = serde_json::from_str(&line["COMMANDS ".len()..]).expect("json");
    let names = |key: &str| -> Vec<String> {
        list[key]
            .as_array()
            .expect("a list")
            .iter()
            .map(|v| v.as_str().expect("text").to_string())
            .collect()
    };
    let (globals, edit) = (names("globals"), names("edit"));
    // The engine's own clock is off, like Date.
    let clock = run(
        &lab,
        "try { performance.now(); return 'a clock' } catch (e) { return 'no clock' }",
    );
    assert!(clock.text.contains("no clock"), "{}", clock.text);
    // The list is the real one: a few that must be there, so an empty answer cannot pass.
    assert!(
        globals.len() > 15 && globals.contains(&"look".to_string()),
        "{globals:?}"
    );
    assert!(
        edit.len() > 30 && edit.contains(&"zoom".to_string()),
        "{edit:?}"
    );
    let mut missing = Vec::new();
    for name in globals.iter().filter(|n| !INTERNAL.contains(&n.as_str())) {
        let found = crate::help::search(name);
        if !found.contains(&format!("{name}(")) || !found.contains("Example:") {
            missing.push(name.clone());
        }
    }
    for name in edit.iter().filter(|n| !NOT_COMMANDS.contains(&n.as_str())) {
        let found = crate::help::search(name);
        let said = crate::help::search(&format!("t.{name}"));
        for text in [found, said] {
            if !text.contains(&format!("t.{name}(")) || !text.contains("Example:") {
                missing.push(format!("t.{name}"));
            }
        }
    }
    assert!(missing.is_empty(), "search does not know: {missing:?}");
    // And the other way round: nothing in the help list that the sandbox does not have.
    for c in crate::commands::COMMANDS {
        let real = match c.at {
            crate::commands::Where::Global => &globals,
            crate::commands::Where::Edit => &edit,
        };
        assert!(
            real.iter().any(|n| n == c.name),
            "{} is not a command",
            c.full_name()
        );
    }
}

// ---- 4. How to open an edit ----

#[test]
fn how_to_open_an_edit_is_in_the_description_project_search_and_the_error() {
    // The description of execute.
    assert!(crate::help::EXECUTE.contains("const t = timeline(\"t1\")"));
    // project() shows it after the list of edits.
    let lab = lab("open-an-edit");
    video(&lab, "Stream.mp4", 60.0, &[]);
    run(&lab, r#"timeline("Reel")"#);
    let text = run(&lab, "return project()").text;
    let edits = text.find("edits:").expect("edits");
    let open = text.find("const t = timeline(\"t").expect("how to open one");
    assert!(open > edits, "{text}");
    // Search finds it by the words a person would try.
    for query in [
        "edit",
        "open",
        "timeline",
        "open an edit",
        "how do I open an edit",
    ] {
        let found = crate::help::search(query);
        assert!(
            found.contains("timeline(\"t1\")") || found.contains("timeline(\"Name\")"),
            "{query}: {found}"
        );
    }
    // The first guess that failed, `edit('t1')`, names the real command.
    let answer = run(&lab, "const t = edit('t1'); return t.clips()");
    assert!(answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("edit is not defined") && answer.text.contains("timeline(\"t1\")"),
        "{}",
        answer.text
    );
    // A command of an edit used on its own points at t.
    let answer = run(&lab, "return zoom({at:1})");
    assert!(answer.text.contains("t.zoom"), "{}", answer.text);
}

// ---- Small things found on the way ----

#[test]
fn a_zoom_in_the_list_of_things_shows_its_aim() {
    let lab = lab("zoom-aim");
    video(
        &lab,
        "Stream.mp4",
        600.0,
        &[
            (100.0, "So the alarm goes off."),
            (104.0, "And we are fine."),
        ],
    );
    let answer = run(
        &lab,
        r#"const t = timeline("Z"); t.add("m1", {from:"so the alarm goes off", to:"we are fine"});
t.zoom({at:1, for:2, amount:1.25, aim:[0.3, 0.6]}); return t.items()"#,
    );
    assert!(
        answer.text.contains("zoom 1.25x aim 0.30,0.60"),
        "{}",
        answer.text
    );
}

#[test]
fn raw_footage_the_person_deleted_is_described_in_project_and_history() {
    let (lab, media, timeline) = raw_reel("person-removes-raw");
    let ok = |script: &str| {
        let answer = run(&lab, script);
        assert!(!answer.failed(), "{}", answer.text);
        answer.text
    };
    ok(r#"timeline("Reel").stretch({to: "10:00"})"#);
    let slice = format!(
        "s{}",
        lab.engine.open().desk.now().project.timelines[0].slices[0]
            .id
            .0
    );
    ok(&format!(
        r#"words("m1", 0, 600);
const t = timeline("Reel");
t.add("m1", {{from: "so the alarm goes off", to: "we are fine", slice: "{slice}"}});
return t.done("{slice}")"#
    ));
    let desk = lab.engine.open().desk;
    let span = |from: f64, to: f64| Span {
        from: Ticks::from_seconds(from * 60.0),
        to: Ticks::from_seconds(to * 60.0),
    };
    // The person deletes the middle of the raw footage in the editor.
    desk.edit(
        "Delete raw footage",
        &[Command::RemoveRaw {
            timeline,
            media,
            span: span(20.0, 30.0),
        }],
    )
    .expect("remove");
    let text = ok("return project()");
    assert!(
        text.contains("10:00 to 20:00") && text.contains("30:00 to 1:00:00 not edited yet"),
        "{text}"
    );
    let history = ok("return history()");
    assert!(
        history.contains("Person") && history.contains("Delete raw footage"),
        "{history}"
    );
    // Then all the rest: the reel stays, and project() says there is nothing left, not nothing at all.
    desk.edit(
        "Delete raw footage",
        &[
            Command::RemoveRaw {
                timeline,
                media,
                span: span(10.0, 20.0),
            },
            Command::RemoveRaw {
                timeline,
                media,
                span: span(30.0, 60.0),
            },
        ],
    )
    .expect("remove the rest");
    let text = ok("return project()");
    assert!(text.contains("raw: none left"), "{text}");
    assert!(text.contains("reel: "), "{text}");
}
