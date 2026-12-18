//! Tests of what Claude can do with slices: the guide, the reading nudge, what project() says, and one
//! whole job through scripts. The words are made up, as in `tests.rs`.

use editor_core::{SliceId, SliceState};
use editor_messages::{AssistantOrder, AssistantState, Watching};

use crate::tests::{Lab, lab, run, video};
use crate::{Claude, Options};

const PLANTS: &[(f64, &str)] = &[
    (100.0, "So the alarm goes off."),
    (104.0, "And we are fine."),
    (300.0, "Pull up pull up!"),
    (400.0, "Not a single one."),
    (500.0, "It was a trap."),
];

/// The code blocks of a plan, in the order they are written there.
fn blocks_of(plan: &str) -> Vec<String> {
    plan.split("```")
        .skip(1)
        .step_by(2)
        .map(|b| b.trim_start_matches('\n').trim_end().to_string())
        .collect()
}

/// The edit guide: the one of SLICES.md with the changes REEL.md names, and since 17 December (CREATIVE.md,
/// section D) line 5 on creative fills, and a line 9: never export unasked.
fn edit_guide_of_the_plan() -> String {
    let edit = blocks_of(include_str!("../../../../SLICES.md")).remove(1);
    let lines: Vec<String> = edit
        .lines()
        .filter(|l| !l.starts_with("9. "))
        .map(|l| match l {
            l if l.starts_with("5. ") => "5. Effects: few in a slice, each for one reason. A slow push in builds up to a line. A snap zoom or a sound lands on the turn, after the words, never over them. A label only if the joke is lost without it. Creative fills (split, character, chat) go between beats, not over the punchline. Unsure? Leave it out.".to_string(),
            l if l.starts_with("6. ") => l.replace("t.show(slice)", "t.done(slice)"),
            l if l.starts_with("8. ") => l.replace(
                "They said good: t.good(slice), then the next one.",
                "They said good or go on: t.good(slice), then the next stretch.",
            ),
            l => l.to_string(),
        })
        .collect();
    format!("{}\n9. Never export unless the person asks for it in this chat.", lines.join("\n"))
}

fn slices(lab: &Lab) -> Vec<(SliceId, String, SliceState)> {
    let now = lab.engine.open().desk.now();
    now.project
        .timelines
        .iter()
        .find(|t| t.name == "Best of")
        .map(|t| {
            t.slices
                .iter()
                .map(|s| (s.id, s.name.clone(), s.state))
                .collect()
        })
        .unwrap_or_default()
}

fn state_of(lab: &Lab, id: SliceId) -> SliceState {
    slices(lab)
        .iter()
        .find(|s| s.0 == id)
        .map(|s| s.2)
        .expect("the slice")
}

#[test]
fn the_guides_are_the_words_of_the_plan() {
    let lab = lab("guides");
    let answer = run(&lab, r#"return [guide("story"), guide("edit"), guide("creative")]"#);
    assert!(!answer.failed(), "{}", answer.text);
    let text = answer.text.replace('\r', "");
    assert!(text.contains(edit_guide_of_the_plan().as_str()), "{text}");
    // The story first: three readings, the plan, stop and ask, export only when asked.
    for must in [
        "STORY FIRST",
        "outline(m, {story:true})",
        "skim(m, from, to)",
        "t.story({...})",
        "Then stop and wait",
        "never over 2 hours",
        "Export only when the person asks for it",
        "Never export unless the person asks for it in this chat.",
        "CREATIVE:",
        "the stream's real chat",
        "never make up chat lines",
        "every 30 seconds",
    ] {
        assert!(text.contains(must), "{must}: {text}");
    }
    // The founder's answers of 17 December: no fixed length, no refusing what the person brings.
    for never in ["a tenth", "25 minutes", "imitat", "never draw", "Made-up names"] {
        assert!(!text.contains(never), "{never}: {text}");
    }
    // An unknown topic says what exists.
    let answer = run(&lab, r#"return guide("cooking")"#);
    assert!(answer.failed() && answer.text.contains("guide(\"story\")"));
}

#[test]
fn the_descriptions_keep_their_limits() {
    let execute = crate::help::EXECUTE;
    assert!(execute.len() <= 10_000, "{} bytes", execute.len());
    // Four letters to a token is the usual guess.
    assert!(execute.len() / 4 <= 1_100, "{} tokens", execute.len() / 4);
    assert!(execute.contains("guide(\"story\")") && execute.contains("guide(\"edit\")"));
    for name in [
        "t.stretch",
        "t.done",
        "t.slices",
        "t.keep",
        "t.drop",
        "t.good",
        "t.open_again",
        "t.order",
        "t.show",
    ] {
        assert!(execute.contains(name), "{name}");
    }
    // `search` stays short, and can tell where the slice functions are.
    for query in ["slice", "good", "show watch", "order", "raw stretch done"] {
        assert!(crate::help::search(query).len() <= 1600, "{query}");
    }
}

#[test]
fn reading_with_words_is_saved_with_the_project() {
    let lab = lab("reads");
    video(&lab, "Stream.mp4", 3600.0, PLANTS);
    let answer = run(&lab, r#"return words("m1", 0, 600).length"#);
    assert!(!answer.failed(), "{}", answer.text);
    let answer = run(&lab, r#"return words("m1", 1800, 2400).length"#);
    assert!(!answer.failed(), "{}", answer.text);
    let saved = crate::store::read_reads(lab.engine.open().desk.folder());
    let stretches: Vec<(f64, f64)> = saved.values().next().cloned().expect("a file");
    assert_eq!(stretches, vec![(0.0, 600.0), (1800.0, 2400.0)]);
}

#[test]
fn stretches_that_touch_are_one() {
    let mut reads = crate::store::Reads::new();
    crate::store::add_read(&mut reads, 1, 0.0, 600.0);
    crate::store::add_read(&mut reads, 1, 600.5, 1200.0);
    crate::store::add_read(&mut reads, 1, 3000.0, 3100.0);
    assert_eq!(reads[&1], vec![(0.0, 1200.0), (3000.0, 3100.0)]);
    // What is left, leaving out gaps under a minute.
    let left = crate::store::not_read(&reads, 1, 3140.0);
    assert_eq!(left, vec![(1200.0, 3000.0)]);
}

#[test]
fn an_allowed_claude_can_be_removed_after_a_restart() {
    let lab = lab("restart");
    crate::store::write_connections(
        &lab.claude.folder,
        &[editor_messages::Connection {
            id: "mcp:Old friend".into(),
            name: "Old friend".into(),
            since: 1,
            allowed: true,
        }],
    );
    // The app starts again: nothing has run a script yet.
    let again = Claude::new(
        &lab.engine,
        &Options {
            home: Some(lab.home.clone()),
            port: None,
            no_server: true,
        },
    )
    .expect("claude");
    let status = editor_engine::Assistant::status(again.as_ref());
    assert_eq!(status.connections.len(), 1);
    // The window shows connections only when the state is not "not connected".
    assert_ne!(status.state, AssistantState::NotConnected);
    editor_engine::Assistant::order(
        again.as_ref(),
        AssistantOrder::Remove {
            connection: "mcp:Old friend".into(),
        },
    );
    assert!(
        editor_engine::Assistant::status(again.as_ref())
            .connections
            .is_empty()
    );
    assert!(crate::store::read_connections(&again.folder).is_empty());
}

/// The whole job as Claude does it, one script at a time: list, keep, edit one, show, good, a refused
/// change, open again, order, check, export.
#[test]
fn a_whole_job_through_scripts() {
    let lab = lab("job");
    video(&lab, "Stream.mp4", 3600.0, PLANTS);

    // 1. List the moments. Only 10 minutes were read, so the rest is pointed out.
    let answer = run(
        &lab,
        r#"words("m1", 0, 600);
const t = timeline("Best of");
return t.slices([
  {name: "the alarm", why: "she hears the alarm and shrugs: we are fine", m: "m1", from: "so the alarm goes off", to: "we are fine"},
  {name: "pull up", why: "the chant", m: "m1", from: "pull up pull up", to: "pull up pull up"},
  {name: "the trap", why: "it was a trap", m: "m1", from: "it was a trap", to: "it was a trap"},
]);"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("not read yet: 0:10:00 to 1:00:00"),
        "{}",
        answer.text
    );
    let all = slices(&lab);
    assert_eq!(all.len(), 3);
    assert!(all.iter().all(|s| s.2 == SliceState::Idea));
    let (alarm, chant, trap) = (all[0].0, all[1].0, all[2].0);
    let (alarm_id, chant_id, trap_id) = (
        format!("s{}", alarm.0),
        format!("s{}", chant.0),
        format!("s{}", trap.0),
    );

    // The list is one line each, with the count.
    let answer = run(&lab, r#"return timeline("Best of").slices()"#);
    assert!(
        answer.text.contains("0 of 3 good") && answer.text.contains("the alarm"),
        "{}",
        answer.text
    );

    // 2. The person keeps two and drops one.
    let answer = run(
        &lab,
        &format!(
            r#"const t = timeline("Best of"); t.keep(["{alarm_id}", "{chant_id}"]); return t.drop("{trap_id}")"#
        ),
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert_eq!(state_of(&lab, alarm), SliceState::Kept);
    assert_eq!(state_of(&lab, trap), SliceState::Dropped);
    let answer = run(&lab, "return project()");
    assert!(
        answer.text.contains("next:") && answer.text.contains("kept and not edited yet"),
        "{}",
        answer.text
    );

    // 3. Edit one. With no from and to, the slice's own place in the recording is used.
    let answer = run(
        &lab,
        &format!(
            r#"const t = timeline("Best of"); t.add("m1", {{slice: "{alarm_id}"}}); return t.check({{slice: "{alarm_id}"}})"#
        ),
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("alarm goes off"),
        "everything heard, in full: {}",
        answer.text
    );
    assert_eq!(state_of(&lab, alarm), SliceState::Draft);

    // 4. Show it. The page is told, and the person's press on Play is the only thing that plays.
    let answer = run(
        &lab,
        &format!(r#"return timeline("Best of").show("{alarm_id}")"#),
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("press Play") || answer.text.contains("could not be shown"),
        "{}",
        answer.text
    );
    // The person stops the player on a moment: project() says so.
    let t = lab
        .engine
        .open()
        .desk
        .now()
        .project
        .timelines
        .iter()
        .find(|t| t.name == "Best of")
        .unwrap()
        .id;
    lab.engine
        .answer(editor_messages::Request::Watching(Watching {
            timeline: t,
            slice: Some(alarm),
            at: editor_core::Frames(30),
            playing: false,
        }))
        .expect("watching");
    let answer = run(&lab, "return project()");
    assert!(
        answer.text.contains("watching: s")
            && answer.text.contains("the alarm")
            && answer.text.contains("stopped at 0:01"),
        "{}",
        answer.text
    );
    assert!(
        answer.text.contains("waiting for the person"),
        "{}",
        answer.text
    );

    // 5. The person says good.
    let answer = run(
        &lab,
        &format!(r#"return timeline("Best of").good("{alarm_id}")"#),
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert_eq!(state_of(&lab, alarm), SliceState::Good);

    // 6. Claude may not change a good slice, and is told how to open it again.
    let step = lab.engine.open().desk.now().step;
    let answer = run(
        &lab,
        &format!(
            r#"const t = timeline("Best of"); t.add("m1", {{slice: "{alarm_id}", from: "so the alarm goes off", to: "we are fine"}})"#
        ),
    );
    assert!(answer.failed(), "{}", answer.text);
    assert!(answer.text.contains("open_again"), "{}", answer.text);
    assert_eq!(lab.engine.open().desk.now().step, step, "nothing changed");

    // 7. The person asks for a change: open it again, change it, show it.
    let answer = run(
        &lab,
        &format!(
            r#"const t = timeline("Best of"); t.open_again("{alarm_id}"); return t.check({{slice: "{alarm_id}"}})"#
        ),
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert_eq!(state_of(&lab, alarm), SliceState::Draft);
    let answer = run(
        &lab,
        &format!(
            r#"const t = timeline("Best of"); t.good("{alarm_id}"); return t.show("{alarm_id}")"#
        ),
    );
    assert!(!answer.failed(), "{}", answer.text);

    // The second one, to the end.
    let answer = run(
        &lab,
        &format!(
            r#"const t = timeline("Best of"); t.add("m1", {{slice: "{chant_id}"}}); return t.good("{chant_id}")"#
        ),
    );
    assert!(!answer.failed(), "{}", answer.text);

    // 8. Order them, check the whole video, and export it.
    let answer = run(
        &lab,
        &format!(
            r#"const t = timeline("Best of"); t.order(["{chant_id}", "{alarm_id}"]); return t.check()"#
        ),
    );
    assert!(!answer.failed(), "{}", answer.text);
    let now = lab.engine.open().desk.now();
    let edit = now
        .project
        .timelines
        .iter()
        .find(|t| t.name == "Best of")
        .unwrap();
    let order: Vec<SliceId> = edit.slices.iter().map(|s| s.id).collect();
    assert_eq!(&order[..2], &[chant, alarm]);
    let first_clip = edit.main.iter().find(|c| c.is_live()).unwrap();
    assert_eq!(
        first_clip.slice,
        Some(chant),
        "the clips moved with their slice"
    );
    // Where the person stopped was a frame that is now in the other slice: it is not passed off as theirs.
    let answer = run(&lab, "return project()");
    assert!(
        answer.text.contains("the alarm") && answer.text.contains("where it stopped is not known"),
        "{}",
        answer.text
    );

    let answer = run(
        &lab,
        r#"const t = timeline("Best of"); return t.export({name: "Best of"})"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    // The test file is not a real video, so the job itself fails; it was started, and named.
    assert_eq!(answer.receipt.videos, 1, "{}", answer.text);
    assert!(answer.text.contains("\nj"), "{}", answer.text);
}

#[test]
fn a_slice_that_starts_mid_sentence_or_ends_on_a_stray_word_is_warned_about() {
    let lab = lab("edges");
    video(
        &lab,
        "Stream.mp4",
        600.0,
        &[(200.0, "She walked out of a stall again? Chat.")],
    );
    let answer = run(
        &lab,
        r#"const t = timeline("Edges"); t.add("m1", {from: "of a stall again", to: "chat"}); return t.check().warnings"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("starts in the middle of a sentence"),
        "{}",
        answer.text
    );
    assert!(answer.text.contains("stray \"Chat.\""), "{}", answer.text);
}

#[test]
fn a_warning_names_the_label_and_the_slice_not_only_an_id() {
    let lab = lab("names");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("Best of");
t.slices([{name: "the alarm", why: "x", m: "m1", from: "so the alarm goes off", to: "we are fine"}]);
return t"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let id = slices(&lab)[0].0;
    let answer = run(
        &lab,
        &format!(
            r#"const t = timeline("Best of"); t.add("m1", {{slice: "s{}"}}); t.text("Uh oh", {{at: 1, for: 0.5}}); return t.check().warnings"#,
            id.0
        ),
    );
    assert!(!answer.failed(), "{}", answer.text);
    assert!(answer.text.contains("\"Uh oh\""), "{}", answer.text);
    assert!(answer.text.contains("the alarm"), "{}", answer.text);
}

/// Makes "Best of" with one slice from PLANTS, given footage and marked good. Gives its id.
fn a_good_slice(lab: &Lab) -> SliceId {
    video(lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        lab,
        r#"const t = timeline("Best of");
t.slices([{name: "the alarm", why: "x", m: "m1", from: "so the alarm goes off", to: "we are fine"}]);
return t"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let id = slices(lab)[0].0;
    let answer = run(
        lab,
        &format!(
            r#"const t = timeline("Best of"); t.add("m1", {{slice: "s{0}"}}); return t.good("s{0}")"#,
            id.0
        ),
    );
    assert!(!answer.failed(), "{}", answer.text);
    id
}

#[test]
fn good_keeps_what_claude_did_so_its_marks_go() {
    let lab = lab("good keeps");
    a_good_slice(&lab);
    assert!(lab.engine.open().desk.review().is_empty());
}

fn main_of(lab: &Lab) -> Vec<editor_core::Clip> {
    let now = lab.engine.open().desk.now();
    now.project
        .timelines
        .iter()
        .find(|t| t.name == "Best of")
        .map(|t| t.main.clone())
        .unwrap_or_default()
}

#[test]
fn a_refused_change_to_a_good_slice_stays_undone_when_the_script_catches_it() {
    let lab = lab("caught");
    a_good_slice(&lab);
    let before = main_of(&lab);
    let clip = format!("c{}", before[0].id.0);
    let answer = run(
        &lab,
        &format!(
            r#"const t = timeline("Best of"); let r;
try {{ t.trim("{clip}", {{start: 1, end: 10}}) }} catch (e) {{ r = String(e).slice(0, 40) }}
try {{ t.remove("{clip}") }} catch (e) {{ r += String(e).slice(0, 40) }}
return r"#
        ),
    );
    assert!(answer.text.contains("slice_is_good"), "{}", answer.text);
    assert_eq!(main_of(&lab), before, "the good slice is as it was");
}

#[test]
fn reframing_every_clip_leaves_a_good_slice_alone_instead_of_failing() {
    let lab = lab("reframe-good");
    a_good_slice(&lab);
    let before = main_of(&lab);
    let answer = run(
        &lab,
        r#"const t = timeline("Best of"); t.add("m1", {from: "pull up pull up", to: "not a single one"}); return t.reframe(undefined, {scale: 1.25})"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let after = main_of(&lab);
    assert_eq!(after[0], before[0], "the good slice is as it was");
    assert!(after.len() > before.len(), "{}", answer.text);
}

#[test]
fn adding_a_slice_its_own_moment_again_is_refused_not_doubled() {
    let lab = lab("twice");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("Best of");
t.slices([{name: "the alarm", why: "x", m: "m1", from: "so the alarm goes off", to: "we are fine"}]);
return t"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let id = slices(&lab)[0].0;
    let add = format!(r#"timeline("Best of").add("m1", {{slice: "s{}"}})"#, id.0);
    assert!(!run(&lab, &add).failed());
    let before = main_of(&lab);
    let answer = run(&lab, &add);
    assert!(
        answer.text.contains("already has its footage"),
        "{}",
        answer.text
    );
    assert_eq!(main_of(&lab), before);
}

#[test]
fn a_fade_on_a_clip_that_was_cut_away_is_refused_with_the_one_that_plays() {
    let lab = lab("fade-cut");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("F"); const a = t.add("m1", {from: "so the alarm goes off", to: "we are fine"});
t.cut("so the alarm goes off");
return [a.clips[0], t.clips()]"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let is_id =
        |w: &&str| w.len() > 1 && w.starts_with('c') && w[1..].chars().all(|c| c.is_ascii_digit());
    let first = answer
        .text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .find(is_id)
        .expect("a clip id")
        .to_string();
    let answer = run(
        &lab,
        &format!(r#"return timeline("F").fade("{first}", {{out: 0.3}})"#),
    );
    assert!(answer.failed(), "{}", answer.text);
    assert!(
        answer.text.contains("was cut") && answer.text.contains("It plays as c"),
        "{}",
        answer.text
    );
}

#[test]
fn show_does_not_say_the_person_sees_it_while_the_window_is_closed() {
    use editor_messages::PreviewState;
    let open = crate::slices::after_show("s3", PreviewState::Ready, true);
    assert!(open.contains("in front of the person"), "{open}");
    let closed = crate::slices::after_show("s3", PreviewState::Ready, false);
    assert!(!closed.contains("in front of the person"), "{closed}");
    assert!(closed.contains("window is closed"), "{closed}");
    let making = crate::slices::after_show("s3", PreviewState::Making { percent: 30 }, false);
    assert!(making.contains("window is closed"), "{making}");
}

#[test]
fn answers_about_a_slice_without_footage_use_the_right_word() {
    let lab = lab("words-of-state");
    video(&lab, "Stream.mp4", 600.0, PLANTS);
    let answer = run(
        &lab,
        r#"const t = timeline("Best of");
t.slices([{name: "the alarm", why: "x", m: "m1", from: "so the alarm goes off", to: "we are fine"}]);
return t"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let id = format!("s{}", slices(&lab)[0].0.0);
    let answer = run(
        &lab,
        &format!(
            r#"const t = timeline("Best of"); const a = t.add("m1", {{slice: "{id}"}}); t.remove(a.clips); return t.drop("{id}")"#
        ),
    );
    assert!(!answer.failed(), "{}", answer.text);
    let answer = run(
        &lab,
        &format!(r#"return timeline("Best of").look({{slice: "{id}"}})"#),
    );
    assert!(answer.text.contains("is dropped"), "{}", answer.text);
    let answer = run(&lab, &format!(r#"return timeline("Best of").keep("{id}")"#));
    let now = state_of(&lab, slices(&lab)[0].0);
    let word = format!("is now {}", format!("{now:?}").to_lowercase());
    assert!(answer.text.contains(&word), "{now:?}: {}", answer.text);
}

#[test]
fn stopped_at_the_start_of_a_slice_gives_its_first_words_not_the_ones_cut_before_it() {
    let lab = lab("first-words");
    let words = [
        (99.0, 99.4, "Blow."),
        (100.0, 100.3, "Are"),
        (100.35, 100.5, "you"),
        (100.55, 100.8, "guys"),
        (100.85, 101.3, "blowing?"),
    ];
    crate::tests::video_with(&lab, "Stream.mp4", 600.0, &words, &[(99.4, 100.0)], None);
    let answer = run(
        &lab,
        r#"const t = timeline("Best of");
t.slices([{name: "losing the plot", why: "x", m: "m1", from: 99.9, to: 101.5}]);
return t.add("m1", {slice: JSON.stringify(t.slices()).match(/s\d+/)[0], from: 99.9, to: 101.5})"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let id = slices(&lab)[0].0;
    let now = lab.engine.open().desk.now();
    let t = now
        .project
        .timelines
        .iter()
        .find(|t| t.name == "Best of")
        .unwrap()
        .id;
    lab.engine
        .answer(editor_messages::Request::Watching(Watching {
            timeline: t,
            slice: Some(id),
            at: editor_core::Frames(0),
            playing: false,
        }))
        .expect("watching");
    let answer = run(&lab, "return project()");
    assert!(
        answer.text.contains("on the words \"Are you guys"),
        "{}",
        answer.text
    );
}

#[test]
fn trim_by_words_ends_right_after_them() {
    let lab = lab("trim-words");
    let words = [
        (100.0, 100.4, "Pretty"),
        (100.45, 100.8, "good"),
        (100.85, 101.3, "though."),
        (101.6, 101.8, "We"),
        (101.85, 102.0, "are"),
        (102.05, 102.6, "flying."),
    ];
    crate::tests::video_with(&lab, "Stream.mp4", 600.0, &words, &[(101.3, 101.6)], None);
    let answer = run(
        &lab,
        r#"const t = timeline("T"); const a = t.add("m1", {from: 99.9, to: 102.8}); return t.trim(a.clips[0], {end: "though."})"#,
    );
    assert!(!answer.failed(), "{}", answer.text);
    let end: f64 = answer
        .text
        .split("end: ")
        .nth(1)
        .and_then(|s| s.lines().next())
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("{}", answer.text));
    assert!((101.3..101.6).contains(&end), "{}", answer.text);
}
