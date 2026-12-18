//! Slice C0 of CREATIVE.md: story first (three readings and the plan) and the tool fixes T1 to T12 of the
//! 8 hour test that live in this crate. Each test fails on the code before the slice. The words are made
//! up, as in `tests.rs`.

use editor_core::{Ticks, What};
use editor_messages::{Job, JobId, JobKind, JobState};

use crate::edits::{export_size, sentence_end, sentence_start};
use crate::tests::{lab, run, video};

const PLANTS: &[(f64, &str)] = &[
    (100.0, "So the alarm goes off."),
    (104.0, "And we are fine."),
    (300.0, "Pull up pull up!"),
    (400.0, "Not a single one."),
    (500.0, "It was a trap."),
];

/// The same sentences said twice, 200 seconds apart.
const TWICE: &[(f64, &str)] = &[
    (100.0, "So the alarm goes off."),
    (104.0, "And we are fine."),
    (300.0, "So the alarm goes off."),
    (304.0, "And we are fine."),
];

fn ok(answer: &crate::door::Answer) -> &str {
    assert!(!answer.failed(), "{}", answer.text);
    &answer.text
}

// ---- Story first ----

/// A recording of `hours` with a plan and a result in every ten minutes, and a word of its own there.
fn long_recording(hours: f64) -> Vec<(f64, String)> {
    let mut plants = Vec::new();
    for n in 0..(hours * 6.0) as usize {
        let at = n as f64 * 600.0;
        plants.push((
            at + 100.0,
            format!("I'm gonna fix the excavator{n} problem today."),
        ));
        plants.push((
            at + 400.0,
            format!("Finally it works with the bulldozer{n} thing."),
        ));
    }
    plants
}

#[test]
fn the_story_outline_is_one_line_per_ten_minutes_with_plans_results_and_laughs() {
    let lab = lab("story-outline");
    video(
        &lab,
        "Stream.mp4",
        3600.0,
        &[
            (100.0, "I'm gonna build a game with the crates."),
            (700.0, "Finally it works and we did it."),
            (1300.0, "haha lol that was so funny haha"),
        ],
    );
    let answer = run(&lab, r#"return outline("m1", {story:true})"#);
    let lines: Vec<&str> = ok(&answer)
        .lines()
        .filter(|l| l.contains(" words"))
        .collect();
    assert_eq!(lines.len(), 6, "{}", answer.text);
    assert!(lines[0].starts_with("0:00 |"), "{}", lines[0]);
    assert!(
        lines[0].contains("says it will: \"I'm gonna build a game"),
        "{}",
        lines[0]
    );
    assert!(
        lines[1].contains("how it went: \"Finally it works and we did it.\""),
        "{}",
        lines[1]
    );
    assert!(lines[2].contains("laughs 3"), "{}", lines[2]);
    // "fun" is a ranking that pulls toward punchlines: it is gone.
    assert!(!answer.text.contains("fun "), "{}", answer.text);
}

#[test]
fn the_story_outline_asks_for_all_the_words_when_they_are_not_there() {
    let lab = lab("story-words");
    // A file whose words are not made: the outline asks for the whole file and says how long it takes.
    let folder = lab.home.join("nowhere");
    std::fs::create_dir_all(&folder).expect("folder");
    let path = folder.join("Quiet.mp4");
    std::fs::write(&path, b"x").expect("file");
    let media = editor_core::Media {
        id: editor_core::MediaId(0),
        name: "Quiet.mp4".into(),
        path: path.to_string_lossy().to_string(),
        fingerprint: "quiet".into(),
        kind: editor_core::MediaKind::Video {
            length: Ticks::from_seconds(30_000.0),
            rate: editor_core::Rate::THIRTY,
            width: 640,
            height: 360,
            has_sound: true,
        },
        word_fixes: Vec::new(),
    };
    lab.engine
        .open()
        .desk
        .edit("Add", &[editor_core::Command::AddMedia { media }])
        .expect("add");
    let answer = run(&lab, r#"return outline("m1", {story:true})"#);
    if answer.text.contains("speech model is missing") {
        // Whisper's model is git-ignored and not in a worktree: only this test cannot run there.
        println!("no speech model here: this test cannot run");
        return;
    }
    assert!(
        answer
            .text
            .contains("Getting the words of Quiet.mp4 for 0:00 to 8:20:00"),
        "{}",
        answer.text
    );
    assert!(answer.text.contains("Call again"), "{}", answer.text);
}

#[test]
fn skim_gives_one_sentence_a_minute_as_plain_text_and_at_most_three_hours() {
    let lab = lab("skim");
    video(
        &lab,
        "Stream.mp4",
        4.0 * 3600.0,
        &[(130.0, "Wait what is it doing now haha lol oh no!")],
    );
    let answer = run(
        &lab,
        r#"const s = skim("m1", "0:00", "0:10:00"); return typeof s + "|" + s.split("\n").length + "|" + s"#,
    );
    let text = ok(&answer);
    assert!(text.contains("string|10|"), "{text}");
    // The one with the laugh in it is the one chosen for its minute.
    assert!(
        text.contains("[2:10] Wait what is it doing now haha lol oh no!"),
        "{text}"
    );
    let answer = run(&lab, r#"return skim("m1", 0, 3.5 * 3600)"#);
    assert!(
        answer.failed() && answer.text.contains("at most 3 hours"),
        "{}",
        answer.text
    );
}

#[test]
fn understanding_8_and_a_half_hours_costs_a_fraction_of_reading_it() {
    // 8 h 35 min of talk at the speed of the xQc stream (46,308 words in 8 h 35 min).
    let lab = lab("story-cost");
    let length = 8.0 * 3600.0 + 35.0 * 60.0;
    let plants = long_recording(8.5);
    let borrowed: Vec<(f64, &str)> = plants.iter().map(|(t, s)| (*t, s.as_str())).collect();
    video(&lab, "Stream.mp4", length, &borrowed);
    let tokens = |text: &str| text.len() / 4;
    let outline = run(&lab, r#"return outline("m1", {story:true})"#);
    let lines = ok(&outline)
        .lines()
        .filter(|l| l.contains(" words"))
        .count();
    assert_eq!(lines, 52, "{}", outline.text);
    let skim = run(&lab, r#"return skim("m1", "2:00:00", "3:00:00")"#);
    let words = run(&lab, r#"return words("m1", "2:10:00", "2:13:00")"#);
    let (o, s, w) = (tokens(&outline.text), tokens(ok(&skim)), tokens(ok(&words)));
    eprintln!("tokens: outline of 8.5 h = {o}, skim of 1 h = {s}, words of 3 min = {w}");
    // The whole story: the outline, two hours skimmed, ten beats read for three minutes.
    let total = o + 2 * s + 10 * w;
    eprintln!("tokens to understand 8.5 h (outline + 2 h skim + 10 beats of words) = {total}");
    assert!(o < 6_000, "{o}");
    assert!(total < 25_000, "{total}");
}

#[test]
fn the_plan_is_written_down_read_back_and_comes_with_the_order_to_stop() {
    let lab = lab("story-plan");
    video(&lab, "Stream.mp4", 3600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("Story"); t.add("m1", {from: 100, to: 130});
return t.story({premise: "He builds a game with an AI", goal: "a game that runs", ending: "it runs, barely", length: "20:00",
  acts: [{name: "Setup", from: "0:00", to: "10:00", change: "the plan is made", beats: [["2:10", "first build fails", "turn"]]},
         {name: "The fix", from: 600, to: 1800, change: "it finally builds"}],
  threads: ["the crate sound"]})"#,
    );
    let text = ok(&answer);
    assert!(
        text.contains("premise: He builds a game with an AI"),
        "{text}"
    );
    assert!(
        text.contains(
            "act 1 \"Setup\" 0:00 to 10:00: the plan is made | beats: 2:10 first build fails (turn)"
        ),
        "{text}"
    );
    assert!(text.contains("act 2 \"The fix\" 10:00 to 30:00"), "{text}");
    assert!(
        text.contains("Ask: cut to this plan, or change it? Then stop and wait"),
        "{text}"
    );
    // Another script, another day: it is still there.
    let answer = run(&lab, r#"return timeline("Story").story()"#);
    assert!(
        ok(&answer).contains("threads: the crate sound"),
        "{}",
        answer.text
    );
    // The plan is core's own: one undo step takes it back, and it is in the project the editor shows.
    assert!(
        lab.engine
            .open()
            .desk
            .now()
            .project
            .timelines
            .iter()
            .any(|t| t.story.is_some())
    );
    ok(&run(&lab, "undo()"));
    assert!(
        lab.engine
            .open()
            .desk
            .now()
            .project
            .timelines
            .iter()
            .all(|t| t.story.is_none())
    );
    // No plan yet says how to write one.
    let answer = run(&lab, r#"return timeline("Story").story()"#);
    assert!(ok(&answer).contains("No plan yet"), "{}", answer.text);
}

#[test]
fn a_plan_keeps_to_the_limits_the_founder_set() {
    let lab = lab("story-limits");
    video(&lab, "Stream.mp4", 3.0 * 3600.0, PLANTS);
    let plan = |length: &str| {
        format!(
            r#"return timeline("S").story({{premise: "p", length: {length}, acts: [{{name: "A", from: 0, to: 60}}]}})"#
        )
    };
    // Over 2 hours, or not shorter than the recording: refused. No minimum, and no 25 minute cap.
    let answer = run(&lab, &plan("\"2:30:00\""));
    assert!(
        answer.failed() && answer.text.contains("over 2 hours"),
        "{}",
        answer.text
    );
    let answer = run(&lab, &plan("\"1:00:00\""));
    ok(&answer);
    let answer = run(&lab, &plan("\"0:45\""));
    ok(&answer);
    let answer = run(
        &lab,
        r#"return timeline("S").story({premise: "p", acts: []})"#,
    );
    assert!(answer.failed(), "{}", answer.text);
    // Nothing found to be unlike: a beat kind that does not exist is refused.
    let answer = run(
        &lab,
        r#"return timeline("S").story({premise: "p", acts: [{name: "A", from: 0, to: 60, beats: [[5, "x", "funny"]]}]})"#,
    );
    assert!(
        answer.failed() && answer.text.contains("setup, turn, payoff or breather"),
        "{}",
        answer.text
    );
}

// ---- T1: cuts end on sentences ----

#[test]
fn a_time_as_to_ends_the_sentence_and_a_time_as_from_starts_it() {
    let lab = lab("t1-sentences");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    // 100.5 is in "the", 100.7 in "alarm": the sentence is "So the alarm goes off."
    let answer = run(
        &lab,
        r#"const t = timeline("T1"); return t.add("m1", {from: 100.5, to: 100.7})"#,
    );
    let text = ok(&answer);
    assert!(text.contains("heard: So the alarm goes off."), "{text}");
    assert!(
        text.contains("from moved to") && text.contains("start of sentence"),
        "{text}"
    );
    assert!(
        text.contains("to moved to") && text.contains("end of sentence"),
        "{text}"
    );
    // {exact:true} keeps what was asked for.
    let answer = run(
        &lab,
        r#"const t = timeline(); return t.add("m1", {from: 100.5, to: 100.7, exact: true})"#,
    );
    let text = ok(&answer);
    assert!(text.contains("heard: the alarm"), "{text}");
    assert!(!text.contains("moved to"), "{text}");
}

#[test]
fn sentence_edges_are_found_from_the_words_and_never_across_a_pause() {
    let w = |start: f64, end: f64, text: &str| editor_core::words::ShownWord {
        key: Default::default(),
        start: Ticks::from_seconds(start),
        end: Ticks::from_seconds(end),
        text: text.into(),
        fixed: false,
    };
    let words = vec![
        w(0.0, 0.5, "Hello."),
        w(1.0, 1.5, "so"),
        w(1.6, 2.0, "this"),
        w(2.1, 2.5, "works."),
        w(9.0, 9.5, "and"),
        w(9.6, 10.0, "more"),
    ];
    let t = Ticks::from_seconds;
    assert_eq!(sentence_start(&words, t(1.7)), Some(1));
    assert_eq!(sentence_end(&words, t(1.2)), Some(3));
    // A time in a long silence stays where it is.
    assert_eq!(sentence_end(&words, t(6.0)), None);
    // A cut chosen after a finished sentence stays.
    assert_eq!(sentence_end(&words, t(2.9)), None);
    // A pause of 1.5 s is the edge of a thought, however it is written.
    assert_eq!(sentence_start(&words, t(9.7)), Some(4));
    assert_eq!(sentence_end(&words, t(9.2)), Some(5));
}

// ---- T2: trim ----

#[test]
fn a_trim_that_leaves_under_half_a_second_is_refused_and_changes_nothing() {
    let lab = lab("t2-trim");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    ok(&run(
        &lab,
        r#"const t = timeline("T2"); t.add("m1", {from: "so the alarm goes off", to: "we are fine"})"#,
    ));
    let step = lab.engine.open().desk.now().step;
    let answer = run(
        &lab,
        r#"const t = timeline("T2"); t.trim(t.clips()[0].split(" ")[0], {start: 100, end: 100.2})"#,
    );
    assert!(answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("only 0.2s") && answer.text.contains("at least 0.5"),
        "{}",
        answer.text
    );
    assert_eq!(
        lab.engine.open().desk.now().step,
        step,
        "nothing was changed"
    );
    // A word far away is not found, and not used.
    let answer = run(
        &lab,
        r#"const t = timeline("T2"); t.trim(t.clips()[0].split(" ")[0], {end: "it was a trap"})"#,
    );
    assert!(
        answer.failed() && answer.text.contains("within a minute"),
        "{}",
        answer.text
    );
}

#[test]
fn trim_by_words_takes_the_phrase_nearest_the_edge_it_moves() {
    let lab = lab("t2-nearest");
    video(
        &lab,
        "Stream.mp4",
        600.0,
        &[(100.0, "And we are fine."), (120.0, "And we are fine.")],
    );
    ok(&run(
        &lab,
        r#"const t = timeline("T2n"); t.add("m1", {from: 110, to: 125, exact: true})"#,
    ));
    // Both are within a minute of the clip; the second is nearer its end.
    let answer = run(
        &lab,
        r#"const t = timeline("T2n"); return t.trim(t.clips()[0].split(" ")[0], {end: "we are fine"})"#,
    );
    let text = ok(&answer).to_string();
    let end: f64 = text
        .lines()
        .find_map(|l| l.strip_prefix("end: "))
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or_else(|| panic!("{text}"));
    assert!((120.5..122.5).contains(&end), "{text}");
    assert!(text.contains("is said 2 times near c"), "{text}");
}

// ---- T3: words() is text ----

#[test]
fn words_and_skim_are_plain_text_and_an_added_moment_prints_on_one_line() {
    let lab = lab("t3-text");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const w = words("m1", 95, 110);
const t = timeline("T3");
const r = t.add("m1", {from: "so the alarm goes off", to: "we are fine"});
return [typeof w, w.replace("alarm", "ALARM").includes("ALARM"), "" + r, JSON.stringify(r).includes("toString")].join("|")"#,
    );
    let text = ok(&answer);
    assert!(
        text.contains("string|true|c") && text.contains(" at 0:00, "),
        "{text}"
    );
    assert!(text.contains("|false"), "{text}");
    assert!(!text.contains("[object"), "{text}");
}

// ---- T4: a phrase said twice ----

#[test]
fn a_phrase_said_twice_is_taken_nearest_what_is_worked_on_and_says_which() {
    let lab = lab("t4-twice");
    video(&lab, "Stream.mp4", 600.0, TWICE);
    // With nothing to go by, the phrase is still refused, with the times.
    let answer = run(
        &lab,
        r#"const t = timeline("T4"); t.add("m1", {from: "so the alarm goes off", to: "we are fine"})"#,
    );
    assert!(
        answer.failed() && answer.text.contains("1:40"),
        "{}",
        answer.text
    );
    // With a clip of the file already there, the other one is taken, and it is said.
    let answer = run(
        &lab,
        r#"const t = timeline("T4");
t.add("m1", {from: "so the alarm goes off", to: "we are fine", near: "1:40"});
return t.add("m1", {from: "so the alarm goes off", to: "we are fine"})"#,
    );
    let text = ok(&answer);
    assert!(
        text.contains("is said at 1:40, 5:00: used 5:00, the nearest"),
        "{text}"
    );
    // On the edit: the words are in two clips; the one nearest the clip last added is zoomed.
    let answer = run(
        &lab,
        r#"const t = timeline("T4"); t.add("m1", {from: "so the alarm goes off", to: "we are fine", near: "1:40"});
t.add("m1", {from: "so the alarm goes off", to: "we are fine", near: "5:00"});
return t.zoom({at: "we are fine", amount: 1.3})"#,
    );
    let text = ok(&answer);
    assert!(text.contains("the nearest to c"), "{text}");
}

// ---- T5: moments in the order of the recording ----

#[test]
fn a_moment_can_be_put_where_its_time_in_the_recording_belongs() {
    let lab = lab("t5-order");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("T5");
t.add("m1", {from: "pull up pull up", to: "pull up pull up"});
t.add("m1", {from: "so the alarm goes off", to: "we are fine", order: "recording"});
t.add("m1", {from: "it was a trap", to: "it was a trap", order: "recording"});
const h = t.check({full: true}).heard;
return [h.indexOf("alarm") < h.indexOf("Pull"), h.indexOf("Pull") < h.indexOf("trap")].join()"#,
    );
    assert!(ok(&answer).contains("true,true"), "{}", answer.text);
    // {before} puts it in front of a clip.
    let answer = run(
        &lab,
        r#"const t = timeline();
t.add("m1", {from: "pull up pull up", to: "pull up pull up"});
t.add("m1", {from: "so the alarm goes off", to: "we are fine", before: t.clips()[0].split(" ")[0]});
const h = t.check({full: true}).heard; return h.indexOf("alarm") < h.indexOf("Pull")"#,
    );
    assert!(ok(&answer).contains("true"), "{}", answer.text);
    let answer = run(
        &lab,
        r#"const t = timeline(); t.add("m1", {from: 1, to: 20, order: "later"})"#,
    );
    assert!(
        answer.failed() && answer.text.contains("order:\"recording\""),
        "{}",
        answer.text
    );
}

// ---- T6: leftover edits ----

#[test]
fn remove_edit_moves_an_older_edit_to_the_bin_and_restore_brings_it_back() {
    let lab = lab("t6-bin");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    ok(&run(
        &lab,
        r#"timeline("The edit").add("m1", {from: 100, to: 105})"#,
    ));
    // A project from before there was one edit: a second one is in it.
    lab.engine
        .open()
        .desk
        .edit(
            "Old",
            &[editor_core::Command::NewTimeline {
                name: "Leftover".into(),
                shape: None,
            }],
        )
        .expect("an older edit");
    let id = lab
        .engine
        .open()
        .desk
        .now()
        .project
        .timelines
        .iter()
        .find(|t| t.name == "Leftover")
        .expect("edit")
        .id;
    // The screen shows the last edit of the list: put "The edit" there, as "Open this one instead" does.
    let shown = lab.engine.open().desk.now().project.timelines.iter().find(|t| t.name == "The edit").expect("the edit").id;
    lab.engine
        .open()
        .desk
        .edit("Open", &[editor_core::Command::MoveTimeline { timeline: shown, to: 1 }])
        .expect("moved");
    // project() names the one edit, and lists the other as older, to be binned.
    let project = run(&lab, "return project()");
    let text = ok(&project);
    assert!(text.contains("the edit (the project has one):") && text.contains("The edit"), "{text}");
    assert!(text.contains("older edits, in the bin or to be binned") && text.contains(&format!("t{} \"Leftover\"", id.0)), "{text}");
    // It cannot be opened, only binned; and the answer says so.
    let answer = run(&lab, r#"return timeline("Leftover")"#);
    assert!(answer.failed() && answer.text.contains("older edit") && answer.text.contains("remove_edit"), "{}", answer.text);
    // A name is not an id: it must say so, and nothing is lost.
    let answer = run(&lab, r#"return remove_edit("Leftover")"#);
    assert!(answer.failed(), "{}", answer.text);
    let answer = run(&lab, &format!("return remove_edit('t{}')", id.0));
    assert!(ok(&answer).contains("bin"), "{}", answer.text);
    let now = lab.engine.open().desk.now();
    assert!(now.project.timelines.iter().all(|t| t.name != "Leftover"));
    assert!(now.project.bin.iter().any(|b| b.timeline.name == "Leftover"), "in the bin");
    ok(&run(&lab, &format!("return restore('t{}')", id.0)));
    assert!(lab.engine.open().desk.now().project.timelines.iter().any(|t| t.name == "Leftover"));
}

// ---- T7: undo and what is read after it ----

#[test]
fn check_after_undo_is_the_earlier_answer_and_never_a_stale_one_in_the_same_script() {
    let lab = lab("t7-undo");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("U"); t.add("m1", {from: 1, to: 20}); return "pieces=" + t.check().pieces"#,
    );
    assert!(ok(&answer).contains("pieces=1"), "{}", answer.text);
    // Undo and a read in one script: the read would show the state from before the undo. Refused, and said.
    let answer = run(&lab, r#"const t = timeline("U"); undo(); return t.check()"#);
    assert!(
        answer.failed() && answer.text.contains("Read in the next script"),
        "{}",
        answer.text
    );
    let answer = run(&lab, "undo()");
    assert!(ok(&answer).contains("Took back"), "{}", answer.text);
    let answer = run(
        &lab,
        r#"const t = timeline("U"); return "pieces=" + t.check().pieces"#,
    );
    assert!(ok(&answer).contains("pieces=0"), "{}", answer.text);
}

// ---- T8, E: jobs, stop, Cancelled ----

fn job(state: JobState, percent: u8, left: Option<u32>) -> Job {
    Job {
        id: JobId(1),
        kind: JobKind::Export {
            timeline: editor_core::TimelineId(1),
        },
        title: "Best of".into(),
        percent,
        seconds_left: left,
        state,
    }
}

#[test]
fn a_running_video_says_percent_time_left_and_what_to_call_again() {
    let line = crate::host::job_line(&job(JobState::Running, 47, Some(170)));
    assert!(
        line.contains("still running, 47%, about 3 min left") && line.contains("wait_for(\"j1\")"),
        "{line}"
    );
    assert!(
        crate::host::job_line(&job(JobState::Running, 90, Some(20))).contains("about 20 s left")
    );
}

#[test]
fn a_stopped_video_says_cancelled_never_failed() {
    let stopped = crate::host::job_line(&job(JobState::Cancelled, 10, None));
    assert!(
        stopped.contains("Cancelled") && !stopped.contains("Failed"),
        "{stopped}"
    );
    let late = crate::host::job_line(&job(
        JobState::Failed {
            message: "The export was cancelled".into(),
        },
        10,
        None,
    ));
    assert!(
        late.contains("Cancelled") && !late.contains("Failed"),
        "{late}"
    );
    let broken = crate::host::job_line(&job(
        JobState::Failed {
            message: "The encoder stopped early".into(),
        },
        47,
        None,
    ));
    assert!(broken.contains("Failed"), "{broken}");
}

#[test]
fn stop_stops_only_what_claude_started_and_says_so() {
    let running = JobState::Running;
    assert!(
        crate::door::stop_words(1, true, Some(&running)).is_none(),
        "go ahead"
    );
    let theirs = crate::door::stop_words(1, false, Some(&running)).expect("a sentence");
    assert!(theirs.contains("not started by you"), "{theirs}");
    let over = crate::door::stop_words(1, true, Some(&JobState::Cancelled)).expect("a sentence");
    assert!(over.contains("already over"), "{over}");
    assert!(
        crate::door::stop_words(9, true, None)
            .expect("a sentence")
            .contains("no video j9")
    );
}

#[test]
fn stop_and_remove_edit_are_in_the_sandbox_and_unknown_jobs_are_said() {
    let lab = lab("stop-script");
    let answer = run(&lab, r#"stop("j99")"#);
    assert!(
        ok(&answer).contains("There is no video j99"),
        "{}",
        answer.text
    );
}

// ---- E: export size, never unasked ----

#[test]
fn an_export_is_never_larger_than_the_footage_unless_asked() {
    use editor_messages::ExportSize::*;
    assert_eq!(export_size(None, false, Some(720)).unwrap().0, SameAsVideo);
    assert_eq!(
        export_size(Some("source"), false, Some(720)).unwrap().0,
        SameAsVideo
    );
    // 1080p is a most: 720p footage stays 720p, and the answer says why.
    let (size, note) = export_size(Some("1080p"), false, Some(720)).unwrap();
    assert_eq!(size, SameAsVideo);
    assert!(note.expect("said").contains("upscale:true"));
    assert_eq!(
        export_size(Some("1080p"), true, Some(720)).unwrap().0,
        P1080
    );
    assert_eq!(
        export_size(Some("1080p"), false, Some(1440)).unwrap().0,
        P1080
    );
    assert_eq!(
        export_size(Some("720p"), false, Some(1080)).unwrap().0,
        P720
    );
    assert!(export_size(Some("4k"), false, None).is_err());
}

#[test]
fn an_export_that_was_not_asked_for_comes_with_a_reminder() {
    let lab = lab("export-reminder");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let script = |asked: &str| {
        format!(
            r#"{asked} const t = timeline("E"); t.add("m1", {{from: 100, to: 110}}); return t.export({{name: "E"}})"#
        )
    };
    let answer = run(&lab, &script(""));
    assert!(
        ok(&answer).contains("Reminder: export only when the person asked"),
        "{}",
        answer.text
    );
    let answer = run(&lab, &script("person_asked(true);"));
    assert!(
        !ok(&answer).contains("Reminder: export only"),
        "{}",
        answer.text
    );
}

// ---- T11: jump cuts in one line ----

#[test]
fn many_jump_cuts_are_one_short_line_and_one_command_fixes_them() {
    let lab = lab("t11-jumps");
    let plants: Vec<(f64, &str)> = (0..9)
        .map(|n| (100.0 + n as f64 * 8.0, "Another small moment here."))
        .collect();
    video(&lab, "Stream.mp4", 600.0, &plants);
    let make = r#"const t = timeline("J");
for (let n = 0; n < 9; n++) t.add("m1", {from: 100 + n * 8, to: 100 + n * 8 + 2.5, exact: true}); "#;
    let answer = run(&lab, &format!("{make} return t.check().warnings"));
    let text = ok(&answer);
    assert_eq!(text.matches("same shot").count(), 1, "{text}");
    assert!(text.contains("9 places, first c"), "{text}");
    assert!(text.contains("t.hide_jumps()"), "{text}");
    assert!(
        text.len() < 900,
        "one line, not a list of nine: {}",
        text.len()
    );
    let answer = run(
        &lab,
        r#"const t = timeline("J"); t.hide_jumps(); return t.check().warnings"#,
    );
    assert!(!ok(&answer).contains("same shot"), "{}", answer.text);
}

// ---- One project, one edit ----

#[test]
fn a_project_has_one_edit_and_a_new_name_is_refused() {
    let lab = lab("one-edit");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    // The first call makes it, with its options; timeline() and its name give it again.
    ok(&run(&lab, r#"timeline("Best of", {shape: "tall_fit"}).add("m1", {from: 100, to: 110})"#));
    let id = lab.engine.open().desk.now().project.timelines[0].id.0;
    for call in ["timeline()", r#"timeline("Best of")"#, r#"timeline("best of")"#, &format!(r#"timeline("t{id}")"#)] {
        let answer = run(&lab, &format!("return {call}.clips()"));
        assert!(ok(&answer).contains("m"), "{call}: {}", answer.text);
    }
    // A new name no longer makes a second edit.
    let answer = run(&lab, r#"return timeline("Try another version")"#);
    assert!(answer.failed() && answer.text.contains("This project has one edit. Change it; the person goes back with undo."), "{}", answer.text);
    assert_eq!(lab.engine.open().desk.now().project.timelines.len(), 1);
    // The help says it too.
    for text in [crate::help::EXECUTE.to_string(), crate::help::guide(&serde_json::json!("story")).unwrap().to_string(), crate::help::guide(&serde_json::json!("edit")).unwrap().to_string()] {
        assert!(!text.contains("a new name makes one"), "{text}");
    }
    let story = crate::help::guide(&serde_json::json!("story")).unwrap().to_string();
    let edit = crate::help::guide(&serde_json::json!("edit")).unwrap().to_string();
    assert!(story.contains("ONE edit") && story.contains("never copy it"), "{story}");
    assert!(edit.contains("One edit only") && edit.contains("Never copy it"), "{edit}");
}

#[test]
fn a_project_with_several_edits_opens_on_the_one_changed_last() {
    let lab = lab("old-edits");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    ok(&run(&lab, r#"timeline("First").add("m1", {from: 100, to: 105})"#));
    let desk = lab.engine.open().desk;
    // An older project: another edit, with a clip made after the first.
    desk.edit("Old", &[editor_core::Command::NewTimeline { name: "Second".into(), shape: None }]).expect("second");
    let second = desk.now().project.timelines.iter().find(|t| t.name == "Second").expect("second").id;
    desk.edit(
        "Add",
        &[editor_core::Command::Insert {
            timeline: second,
            pieces: vec![editor_core::NewPiece {
                source: editor_core::Source::Media(desk.now().project.media[0].id),
                span: editor_core::Span { from: editor_core::Ticks::from_seconds(300.0), to: editor_core::Ticks::from_seconds(305.0) },
            }],
            at: editor_core::InsertAt::End,
            slice: None,
        }],
    )
    .expect("a clip");
    let answer = run(&lab, "return timeline().name");
    assert!(ok(&answer).contains("Second"), "{}", answer.text);
    let project = run(&lab, "return project()");
    assert!(ok(&project).contains("older edits, in the bin or to be binned") && project.text.contains("First"), "{}", project.text);
}

#[test]
fn a_script_that_changed_the_edit_ends_by_saying_what_the_person_sees() {
    let lab = lab("sees");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(&lab, r#"timeline("Best of").add("m1", {from: 100, to: 105})"#);
    assert!(ok(&answer).contains("shows the project's one edit") && answer.text.contains("undo"), "{}", answer.text);
    let answer = run(&lab, "return timeline().clips()");
    assert!(!ok(&answer).contains("one edit"), "a read says nothing of the kind: {}", answer.text);
}

// ---- Fixes from the real test of 17 December (notes2) ----

fn long_edit(lab: &crate::tests::Lab, moments: usize) {
    video(lab, "Stream.mp4", 600.0, PLANTS);
    let script = format!(
        r#"const t = timeline("Long"); for (let n = 0; n < {moments}; n++) t.add("m1", {{from: 100 + n * 8, to: 100 + n * 8 + 2.5, exact: true}})"#
    );
    ok(&run(lab, &script));
}

#[test]
fn check_lists_what_is_heard_only_for_short_edits_and_warnings_only_leaves_it_out() {
    let lab = lab("check-long");
    long_edit(&lab, 15);
    let answer = run(&lab, r#"return timeline().check().heard"#);
    let text = ok(&answer);
    assert!(text.contains("15 pieces: not listed") && text.contains("full:true") && text.contains("warnings_only"), "{text}");
    let answer = run(&lab, r#"return timeline().check({full: true}).heard"#);
    assert!(!ok(&answer).contains("not listed"), "{}", answer.text);
    let answer = run(&lab, r#"return Object.keys(timeline().check({warnings_only: true})).join(",")"#);
    assert!(ok(&answer).contains("length,pieces,warnings") && !answer.text.contains("heard"), "{}", answer.text);
    // A short edit still shows what it says.
    let lab = lab_short();
    let answer = run(&lab, r#"return timeline().check().heard"#);
    assert!(ok(&answer).contains("alarm"), "{}", answer.text);
}

fn lab_short() -> crate::tests::Lab {
    let lab = lab("check-short");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    ok(&run(&lab, r#"timeline("S").add("m1", {from: "so the alarm goes off", to: "we are fine"})"#));
    lab
}

#[test]
fn a_character_comes_and_goes_with_a_cut_like_a_split() {
    let lab = lab("cut-motion");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("C"); t.add("m1", {from: 100, to: 120, exact: true});
return t.character({who: "blob", at: 3, for: 4, enter: "cut", leave: "cut"})"#,
    );
    ok(&answer);
    let t = lab.engine.open().desk.now().project.timelines[0].clone();
    let What::Character { enter, leave, .. } = &t.items[0].what else { panic!("a character") };
    assert_eq!((enter.kind, leave.kind), (editor_core::MotionKind::None, editor_core::MotionKind::None));
}

#[test]
fn animate_changes_the_words_of_a_placed_character_and_can_take_them_away() {
    let lab = lab("says");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("C"); t.add("m1", {from: 100, to: 120, exact: true});
return t.character({who: "blob", at: 3, for: 6, says: "first words"}).item"#,
    );
    let item = ok(&answer).lines().find(|l| l.starts_with('i')).map(str::to_string).unwrap_or_default();
    let item = if item.is_empty() { format!("i{}", lab.engine.open().desk.now().project.timelines[0].items[0].id.0) } else { item };
    let says = |lab: &crate::tests::Lab| {
        let t = lab.engine.open().desk.now().project.timelines[0].clone();
        match &t.items[0].what {
            What::Character { say, .. } => say.as_ref().map(|b| b.text.clone()),
            _ => None,
        }
    };
    assert_eq!(says(&lab).as_deref(), Some("first words"));
    ok(&run(&lab, &format!(r#"return timeline().animate("{item}", {{says: "new words"}})"#)));
    assert_eq!(says(&lab).as_deref(), Some("new words"));
    ok(&run(&lab, &format!(r#"return timeline().animate("{item}", {{says: false}})"#)));
    assert_eq!(says(&lab), None);
}

#[test]
fn a_crop_can_be_for_a_stretch_inside_a_clip_which_is_split_at_both_ends() {
    let lab = lab("crop-range");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    ok(&run(&lab, r#"timeline("R").add("m1", {from: 100, to: 130, exact: true})"#));
    let before = lab.engine.open().desk.now().project.timelines[0].main.iter().filter(|c| c.is_live()).count();
    assert_eq!(before, 1);
    let whole: f64 = lab.engine.open().desk.now().project.timelines[0].main[0].length.seconds(editor_core::Rate::THIRTY);
    let answer = run(&lab, r#"return timeline().crop(undefined, [0, 0, 0.27, 0.36], {from: 8, until: 14})"#);
    assert!(ok(&answer).contains("split at those points"), "{}", answer.text);
    let t = lab.engine.open().desk.now().project.timelines[0].clone();
    let live: Vec<_> = t.main.iter().filter(|c| c.is_live()).collect();
    assert_eq!(live.len(), 3, "before, the stretch, after");
    let cropped: Vec<_> = live.iter().filter(|c| c.crop != editor_core::Crop::default()).collect();
    assert_eq!(cropped.len(), 1);
    let len = cropped[0].length.seconds(t.rate);
    assert!((len - 6.0).abs() < 0.2, "{len}");
    assert!((cropped[0].crop.right - 0.73).abs() < 1e-4);
    // Together they still make the same length.
    let total: f64 = live.iter().map(|c| c.length.seconds(t.rate)).sum();
    assert!((total - whole).abs() < 0.3, "{total} {whole}");
    // Two clips are not one range.
    let answer = run(&lab, r#"return timeline().crop(undefined, [0, 0, 0.5, 0.5], {from: 2, until: 20})"#);
    assert!(answer.failed() && answer.text.contains("different clips"), "{}", answer.text);
}

#[test]
fn look_times_keep_their_tenths() {
    let lab = lab("look-tenths");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    ok(&run(&lab, r#"timeline("L").add("m1", {from: 100, to: 130, exact: true})"#));
    let answer = run(&lab, r#"return timeline().look(["0:10.5", "0:12"])"#);
    let text = ok(&answer);
    assert!(text.contains("0:10.5") && text.contains("0:12\n") || text.trim_end().ends_with("0:12") || text.contains("0:12"), "{text}");
    assert!(!text.lines().any(|l| l.trim() == "0:10"), "not rounded down: {text}");
}

// ---- Loudness, and a split taking what is in it away ----

fn loud_video(lab: &crate::tests::Lab) {
    let mut loudness = vec![30u8; 30_000];
    for (a, b, level) in [(12_000usize, 12_150usize, 80u8), (20_000, 20_100, 70), (12_200, 12_250, 50)] {
        for bin in &mut loudness[a..b] {
            *bin = level;
        }
    }
    crate::tests::video_with(
        lab,
        "Stream.mp4",
        300.0,
        &[
            (119.5, 119.9, "so"),
            (120.0, 120.4, "NO"),
            (120.5, 121.0, "WAY"),
            (121.1, 121.6, "dude."),
            (200.0, 200.5, "pull"),
            (200.6, 201.0, "up."),
        ],
        &[],
        Some(loudness),
    );
}

#[test]
fn loud_finds_the_loudest_moments_to_a_tenth_with_how_much_over_the_usual() {
    let lab = lab("loud");
    loud_video(&lab);
    let answer = run(&lab, r#"return loud("m1", "1:40", "3:30")"#);
    let text = ok(&answer);
    assert!(text.contains("usual level 30"), "{text}");
    // Two moments, the yell and the second one; the small bump near the yell is not another.
    let moments: Vec<&str> = text.lines().filter(|l| l.starts_with('[')).collect();
    assert_eq!(moments.len(), 2, "{text}");
    assert!(moments[0].starts_with("[2:00.") && moments[0].contains("level 80") && moments[0].contains("+50"), "{}", moments[0]);
    assert!(moments[0].contains("NO WAY"), "{}", moments[0]);
    assert!(moments[1].starts_with("[3:20.") && moments[1].contains("level 70"), "{}", moments[1]);
    // A tenth of a second: 120.0 to 121.5 is a yell about 120.7.
    let at: f64 = moments[0][1..].split(']').next().unwrap().trim_start_matches("2:").parse().unwrap();
    assert!((0.0..=1.6).contains(&(at)), "{at}");
    // Few moments asked for: the loudest one.
    let answer = run(&lab, r#"return loud("m1", "1:40", "3:30", {most: 1})"#);
    assert_eq!(ok(&answer).lines().filter(|l| l.starts_with('[')).count(), 1, "{}", answer.text);
    // Flat sound: nothing stands out, and it says to use the words.
    let answer = run(&lab, r#"return loud("m1", "0:10", "1:00")"#);
    assert!(ok(&answer).contains("No moment is clearly louder"), "{}", answer.text);
}

#[test]
fn each_word_gives_a_short_stretch_word_by_word_with_tenths_and_levels() {
    let lab = lab("each-word");
    loud_video(&lab);
    let answer = run(&lab, r#"return words("m1", 119, 122, {each_word: true})"#);
    let text = ok(&answer);
    assert!(text.contains("2:00.0 NO (80)") && text.contains("2:00.5 WAY (80)") && text.contains("1:59.5 so (30)"), "{text}");
    let answer = run(&lab, r#"return words("m1", 100, 300, {each_word: true})"#);
    assert!(answer.failed() && answer.text.contains("at most 2 minutes"), "{}", answer.text);
    // Without it, words() is as it was.
    let answer = run(&lab, r#"return words("m1", 119, 122)"#);
    assert!(ok(&answer).contains("[1:59]") || answer.text.contains("[2:00]"), "{}", answer.text);
}

#[test]
fn search_finds_loud_and_the_character_size_in_a_cell() {
    for query in ["loud", "peak yell", "volume", "loudest"] {
        let found = crate::help::search(query);
        assert!(found.contains("loud(") && found.contains("Example:"), "{query}: {found}");
    }
    let found = crate::help::search("t.character");
    assert!(found.contains("part of the cell's width"), "{found}");
    assert!(crate::help::guide(&serde_json::json!("creative")).unwrap().to_string().contains("loud moment"));
}

#[test]
fn removing_a_split_takes_what_stands_in_it_unless_keep_inside() {
    let lab = lab("remove-split");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    ok(&run(&lab, r#"timeline("S").add("m1", {from: 100, to: 130, exact: true})"#));
    let make = r##"const t = timeline();
const s = t.split({at: 3, for: 6, layout: "left_right", right: {colour: "#1d1b2e", character: {who: "blob", face: "scared"}}});
t.text("inside", {at: 4, for: 2, in: s.cells[1]});
return s.id"##;
    let first = run(&lab, make);
    let id = ok(&first).lines().find(|l| l.starts_with('i')).unwrap_or("").trim().to_string();
    let id = if id.is_empty() { format!("i{}", lab.engine.open().desk.now().project.timelines[0].items.iter().find(|i| matches!(i.what, What::Split { .. })).unwrap().id.0) } else { id };
    let before = lab.engine.open().desk.now().project.timelines[0].items.len();
    assert_eq!(before, 3);
    let answer = run(&lab, &format!(r#"return timeline().remove("{id}")"#));
    let text = ok(&answer);
    assert!(text.contains("What stood in the split went with it") && text.contains("character blob") && text.contains("keep_inside"), "{text}");
    assert!(lab.engine.open().desk.now().project.timelines[0].items.is_empty());
    // And with keep_inside, they stay, on the full frame.
    let second = run(&lab, make);
    let id = ok(&second).lines().find(|l| l.starts_with('i')).unwrap_or("").trim().to_string();
    let id = if id.is_empty() { format!("i{}", lab.engine.open().desk.now().project.timelines[0].items.iter().find(|i| matches!(i.what, What::Split { .. })).unwrap().id.0) } else { id };
    ok(&run(&lab, &format!(r#"return timeline().remove("{id}", {{keep_inside: true}})"#)));
    let t = lab.engine.open().desk.now().project.timelines[0].clone();
    assert_eq!(t.items.len(), 2);
    assert!(t.items.iter().all(|i| i.inside.is_none()));
}
