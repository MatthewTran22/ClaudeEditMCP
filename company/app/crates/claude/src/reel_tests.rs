//! Raw footage through Claude: stretches, `t.done`, and what project() says. The words are made up, as in
//! `tests.rs`. A job of three stretches with a change in between, and a good one that stays locked.

use editor_core::{Command, MediaId, RawPart, SliceState, Span, Ticks, TimelineId};

use crate::tests::{Lab, lab, run, video};

const PLANTS: &[(f64, &str)] = &[
    (100.0, "So the alarm goes off."),
    (104.0, "And we are fine."),
    (700.0, "Pull up pull up!"),
    (1300.0, "It was a trap."),
];

fn minutes(m: f64) -> Ticks {
    Ticks::from_seconds(m * 60.0)
}

/// An edit called "Reel" whose raw footage is the whole recording, as the app makes it on import.
pub(crate) fn raw_reel(name: &str) -> (Lab, MediaId, TimelineId) {
    let lab = lab(name);
    let media = video(&lab, "Stream.mp4", 3600.0, PLANTS);
    assert!(!run(&lab, r#"timeline("Reel")"#).failed());
    let desk = lab.engine.open().desk;
    let timeline = desk.now().project.timelines[0].id;
    desk.edit(
        "Raw",
        &[Command::AddRaw {
            timeline,
            part: RawPart {
                media,
                span: Span {
                    from: Ticks::ZERO,
                    to: minutes(60.0),
                },
            },
        }],
    )
    .expect("raw");
    (lab, media, timeline)
}

fn the_edit(lab: &Lab) -> editor_core::Timeline {
    let now = lab.engine.open().desk.now();
    (**now.project.timelines.first().expect("an edit")).clone()
}

/// The id of the stretch with this name, as a script writes it: ids are numbered across the project.
fn id(lab: &Lab, name: &str) -> String {
    let t = the_edit(lab);
    let s = t.slices.iter().find(|s| s.name == name).expect(name);
    format!("s{}", s.id.0)
}

fn state_of(lab: &Lab, name: &str) -> SliceState {
    let t = the_edit(lab);
    t.slices.iter().find(|s| s.name == name).expect(name).state
}

fn ok(lab: &Lab, script: &str) -> String {
    let answer = run(lab, script);
    assert!(!answer.failed(), "{}", answer.text);
    answer.text
}

#[test]
fn three_stretches_with_a_change_in_between_and_a_good_one_stays_locked() {
    let (lab, _, _) = raw_reel("three-stretches");

    // The start: project() says where the reel and the raw footage are, and what to do.
    let text = ok(&lab, "return project()");
    assert!(
        text.contains("reel: empty | raw: 0:00 to 1:00:00 not edited yet"),
        "{text}"
    );
    assert!(text.contains("next: t.stretch({minutes:30})"), "{text}");

    // Stretch one. It is a kept slice named by its times, and the raw footage has not moved.
    let text = ok(&lab, r#"return timeline("Reel").stretch({to: "10:00"})"#);
    let one = id(&lab, "0:00 to 10:00");
    assert!(text.contains(&one), "{text}");
    assert_eq!(state_of(&lab, "0:00 to 10:00"), SliceState::Kept);
    assert_eq!(the_edit(&lab).raw[0].span.from, Ticks::ZERO);
    assert!(text.contains("not read yet"), "nothing was read: {text}");
    // Another one cannot start before it is finished, and the whole stretch is not put in as it is.
    let answer = run(&lab, r#"timeline("Reel").stretch({minutes: 10})"#);
    assert!(
        answer.failed() && answer.text.contains("t.done"),
        "{}",
        answer.text
    );
    let answer = run(
        &lab,
        &format!(r#"timeline("Reel").add("m1", {{slice: "{one}"}})"#),
    );
    assert!(
        answer.failed() && answer.text.contains("words()"),
        "{}",
        answer.text
    );
    assert!(the_edit(&lab).main.is_empty());
    let text = ok(&lab, "return project()");
    assert!(
        text.contains(&format!("next: {one}")) && text.contains("t.done"),
        "{text}"
    );

    // Read it, keep one moment, finish it.
    let text = ok(
        &lab,
        &format!(
            r#"words("m1", 0, 600);
const t = timeline("Reel");
t.add("m1", {{from: "so the alarm goes off", to: "we are fine", slice: "{one}"}});
return t.done("{one}")"#
        ),
    );
    assert!(
        text.contains("raw: 10:00 to 1:00:00 not edited yet"),
        "{text}"
    );
    assert!(!text.contains("not read yet"), "it was read: {text}");
    assert!(text.contains("The reel"), "the app is told: {text}");
    assert_eq!(the_edit(&lab).raw[0].span.from, minutes(10.0));
    assert_eq!(state_of(&lab, "0:00 to 10:00"), SliceState::Draft);
    let text = ok(&lab, "return project()");
    assert!(
        text.contains("| raw: 10:00 to 1:00:00 not edited yet")
            && text.contains("from 0:00 to 10:00"),
        "{text}"
    );
    assert!(text.contains("waits for the person"), "{text}");
    // A second `done` changes nothing.
    let step = lab.engine.open().desk.now().step;
    let text = ok(&lab, &format!(r#"return timeline("Reel").done("{one}")"#));
    assert!(text.contains("done already"), "{text}");
    assert_eq!(lab.engine.open().desk.now().step, step);

    // The person says good. The second stretch, the same way.
    ok(&lab, &format!(r#"return timeline("Reel").good("{one}")"#));
    let text = ok(&lab, r#"return timeline("Reel").stretch({minutes: 10})"#);
    assert!(text.contains("10:00 to 20:00"), "{text}");
    let two = id(&lab, "10:00 to 20:00");
    ok(
        &lab,
        &format!(
            r#"words("m1", 600, 1200);
const t = timeline("Reel");
t.add("m1", {{from: "pull up pull up", to: "pull up pull up", slice: "{two}"}});
return t.done("{two}")"#
        ),
    );
    assert_eq!(the_edit(&lab).raw[0].span.from, minutes(20.0));

    // A change in between: the first is good, so Claude may not touch it and is told how to open it.
    let step = lab.engine.open().desk.now().step;
    let first = the_edit(&lab).main[0].id.0;
    let answer = run(&lab, &format!(r#"timeline("Reel").remove("c{first}")"#));
    assert!(
        answer.failed() && answer.text.contains("open_again"),
        "{}",
        answer.text
    );
    assert_eq!(lab.engine.open().desk.now().step, step, "nothing changed");
    // The person asks for the change: open it, change it, say it is good again. Raw stays where it is.
    ok(
        &lab,
        &format!(
            r#"const t = timeline("Reel"); t.open_again("{one}"); t.trim("c{first}", {{end: "we are fine."}}); return t.good("{one}")"#
        ),
    );
    assert_eq!(state_of(&lab, "0:00 to 10:00"), SliceState::Good);
    assert_eq!(the_edit(&lab).raw[0].span.from, minutes(20.0));

    // The third stretch is dull: nothing is kept, and Claude is told to say so.
    ok(&lab, &format!(r#"return timeline("Reel").good("{two}")"#));
    ok(&lab, r#"return timeline("Reel").stretch({minutes: 10})"#);
    let three = id(&lab, "20:00 to 30:00");
    let text = ok(
        &lab,
        &format!(r#"words("m1", 1200, 1800); return timeline("Reel").done("{three}")"#),
    );
    assert!(text.contains("Nothing was kept"), "{text}");
    assert_eq!(the_edit(&lab).raw[0].span.from, minutes(30.0));
    let text = ok(&lab, "return project()");
    assert!(
        text.contains("from 0:00 to 30:00 | raw: 30:00 to 1:00:00"),
        "{text}"
    );

    // Each script is one undo step: undo brings the raw footage back to where it was.
    ok(&lab, "return undo()");
    assert_eq!(the_edit(&lab).raw[0].span.from, minutes(20.0));
}

#[test]
fn a_stretch_needs_raw_footage_and_a_place_inside_it() {
    let lab = lab("stretch-refused");
    video(&lab, "Stream.mp4", 3600.0, PLANTS);
    // An edit with no raw footage.
    let answer = run(&lab, r#"timeline("Plain").stretch({minutes: 30})"#);
    assert!(
        answer.failed() && answer.text.contains("no raw footage"),
        "{}",
        answer.text
    );
    let text = ok(&lab, "return project()");
    assert!(!text.contains("reel:"), "{text}");

    let (lab, _, _) = raw_reel("stretch-places");
    for (script, says) in [
        (r#"t.stretch({})"#, "t.stretch({minutes:30})"),
        (r#"t.stretch({minutes: -3})"#, "above 0"),
        (r#"t.stretch({to: "0:00"})"#, "not after"),
    ] {
        let answer = run(&lab, &format!(r#"const t = timeline("Reel"); {script}"#));
        assert!(
            answer.failed() && answer.text.contains(says),
            "{script}: {}",
            answer.text
        );
    }
    // Past the end of the recording is cut to its end.
    let text = ok(&lab, r#"return timeline("Reel").stretch({minutes: 500})"#);
    assert!(text.contains("0:00 to 1:00:00"), "{text}");
    assert!(the_edit(&lab).main.is_empty());
}

#[test]
fn a_stretch_cannot_be_finished_out_of_order_and_a_dropped_one_not_at_all() {
    let (lab, _, _) = raw_reel("done-order");
    // A moment further on, listed as an idea in the old way.
    ok(
        &lab,
        r#"return timeline("Reel").slices([{name: "the trap", why: "w", m: "m1", from: "it was a trap", to: "it was a trap"}])"#,
    );
    let trap = id(&lab, "the trap");
    let answer = run(&lab, &format!(r#"timeline("Reel").done("{trap}")"#));
    assert!(
        answer.failed() && answer.text.contains("starts at"),
        "{}",
        answer.text
    );
    assert_eq!(the_edit(&lab).raw[0].span.from, Ticks::ZERO);

    ok(&lab, r#"return timeline("Reel").stretch({minutes: 10})"#);
    let one = id(&lab, "0:00 to 10:00");
    ok(&lab, &format!(r#"return timeline("Reel").drop("{one}")"#));
    let answer = run(&lab, &format!(r#"timeline("Reel").done("{one}")"#));
    assert!(
        answer.failed() && answer.text.contains("dropped"),
        "{}",
        answer.text
    );
    // The old functions go on working beside it.
    let text = ok(&lab, r#"return timeline("Reel").slices()"#);
    assert!(
        text.contains("the trap") && text.contains("0:00 to 10:00"),
        "{text}"
    );
}
