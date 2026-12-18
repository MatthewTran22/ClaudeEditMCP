//! Claude's functions for animation (core's keyframes): `t.animate` with a property, `t.push`,
//! `t.animations`, flinch, and the founder's push-out scene end to end on a fixture with word times.

use std::sync::Arc;

use editor_core::layers::layers_at;
use editor_core::{
    Anchor, AnimEase, Command, Frames, MoveKind, Property, Target, Ticks, Timeline, What, lay_out,
};

use crate::tests::{Lab, lab, run, video_with};

fn ok(answer: &crate::door::Answer) -> &str {
    assert!(!answer.failed(), "{}", answer.text);
    &answer.text
}

fn edit(lab: &Lab) -> Arc<Timeline> {
    lab.engine
        .open()
        .desk
        .now()
        .project
        .timelines
        .last()
        .cloned()
        .expect("the edit")
}

/// A 5 minute recording with the words of the founder's scene at known times.
fn recording(lab: &Lab, loudness: Option<Vec<u8>>) {
    let w = |a: f64, text: &'static str| (a, a + 0.25, text);
    video_with(
        lab,
        "Stream.mp4",
        300.0,
        &[
            w(100.0, "okay"),
            w(100.4, "watch"),
            w(100.8, "this"),
            w(104.0, "the"),
            w(104.3, "cars"),
            w(108.0, "the"),
            w(108.3, "Transformers"),
            w(112.0, "the"),
            w(112.3, "Robocops"),
            w(116.0, "I"),
            w(116.2, "haven't"),
            w(116.5, "seen"),
            w(116.8, "shit."),
            w(122.0, "that"),
            w(122.3, "is"),
            w(122.6, "all."),
        ],
        &[],
        loudness,
    );
}

/// The exact script of the founder's scene, as guide("creative") gives it.
const SCENE: &str = r##"const t = timeline();
const s = t.split({at:"okay watch this", until:"that is all", layout:"left_right", gap:0, left:{crop:[0,0,0.27,0.36]}, right:{colour:"#1d1b2e", character:{who:"bot", face:"scared", moves:["shake","sweat"]}}, enter:"cut", leave:"cut"});
t.push(s.id, {beats:[["cars",0.6],["Transformers",0.7],["Robocops",0.8],["I haven't seen shit",1.0]], ease:"resist", over:0.5, brace:s.characters[0]});
return t.animations(s.id);"##;

fn start_edit(lab: &Lab) {
    ok(&run(
        lab,
        r#"timeline("Scene").add("m1", {from: 99, to: 125, exact: true})"#,
    ));
}

/// The seconds on the edit of a moment of the recording.
fn on_edit(t: &Timeline, file_seconds: f64) -> f64 {
    file_seconds - t.main.iter().find(|c| c.is_live()).unwrap().start.seconds()
}

#[test]
fn the_founders_scene_end_to_end_the_keys_land_on_the_words_and_the_line_moves_as_core_says() {
    let lab = lab("anim-scene");
    recording(&lab, None);
    start_edit(&lab);
    // The guide has the script word for word.
    let guide = run(&lab, r#"return guide("creative")"#);
    ok(&guide);
    let guide_text = guide.text.replace('\r', "");
    for line in SCENE.lines() {
        assert!(guide_text.contains(line), "the guide lacks: {line}");
    }
    let answer = run(&lab, SCENE);
    let text = ok(&answer);
    assert!(
        text.contains("divide of i") && text.contains("resist") && text.contains("pushes i"),
        "{text}"
    );
    let t = edit(&lab);
    assert_eq!(t.animations.len(), 1);
    let a = &t.animations[0];
    assert_eq!(a.property, Property::Divide);
    assert_eq!(
        a.keys.len(),
        8,
        "a holding key and an arriving key for each beat"
    );
    // Each beat key is anchored to the word's own time; the arrival key is half a second later.
    let at = |k: usize| match a.keys[k].at {
        Anchor::Moment { at, .. } => at.seconds(),
        Anchor::Timeline(_) => panic!("anchored to the words"),
    };
    for (k, word) in [(0, 104.3), (2, 108.3), (4, 112.3), (6, 116.0)] {
        assert!(
            (at(k) - word).abs() < 0.01,
            "key {k}: {} is not {word}",
            at(k)
        );
        assert!((at(k + 1) - word - 0.5).abs() < 0.01, "arrival {k}");
    }
    let values: Vec<f32> = a.keys.iter().map(|k| k.value).collect();
    assert_eq!(values, vec![0.5, 0.6, 0.6, 0.7, 0.7, 0.8, 0.8, 1.0]);
    assert!(
        a.keys
            .iter()
            .skip(1)
            .step_by(2)
            .all(|k| k.ease == AnimEase::Resist)
    );
    assert_eq!(a.braces.len(), 1);
    // The braced thing is the robot standing in the right cell.
    let robot = t
        .items
        .iter()
        .find(|i| matches!(i.what, What::Character { .. }))
        .expect("the robot");
    assert_eq!(a.braces[0].item, robot.id);
    assert!((a.braces[0].angle).abs() < 1e-6);
    // Core's layers at the values its own tests give: 0.5 before, exactly 0.6 / 0.7 / 0.8 after each
    // push, and from the last one the right cell has no width and nothing of it is drawn.
    let project = lab.engine.open().desk.now().project.clone();
    let layout = lay_out(&t);
    let frame_at = |seconds: f64| Frames::from_seconds(seconds, t.rate);
    let right_x = |seconds: f64| -> Option<f32> {
        layers_at(&project, &t, &layout, &[], frame_at(seconds))
            .into_iter()
            .find(|l| format!("{:?}", l.paint).contains("Colour") && l.window.is_some())
            .and_then(|l| l.window.map(|w| w.x))
    };
    let (cars, trans, robo, shit) = (
        on_edit(&t, 104.3),
        on_edit(&t, 108.3),
        on_edit(&t, 112.3),
        on_edit(&t, 116.0),
    );
    assert!(
        (right_x(cars - 0.2).unwrap() - 0.5).abs() < 1e-3,
        "before the first push"
    );
    assert!(
        (right_x(cars + 0.6).unwrap() - 0.6).abs() < 1e-3,
        "after it"
    );
    assert!((right_x(trans + 0.6).unwrap() - 0.7).abs() < 1e-3);
    assert!((right_x(robo + 0.6).unwrap() - 0.8).abs() < 1e-3);
    assert!(
        right_x(shit + 0.6).is_none(),
        "squeezed out: nothing is drawn of the right cell"
    );
    // The strain is real: a little way into the first push the line has barely moved.
    let early = right_x(cars + 0.15).unwrap();
    assert!(early > 0.5 && early < 0.54, "{early}");
}

#[test]
fn push_says_the_times_it_used_and_a_beat_said_twice_is_the_loud_one_after_the_last() {
    let lab = lab("anim-twice");
    // "cars" is said at 102 (quiet) and 106 (loud), both inside the split; the second beat is later.
    let mut loudness = vec![20u8; 30_000];
    for bin in &mut loudness[10_600..10_700] {
        *bin = 90;
    }
    let w = |a: f64, text: &'static str| (a, a + 0.25, text);
    video_with(
        &lab,
        "Stream.mp4",
        300.0,
        &[
            w(100.0, "start"),
            w(102.0, "cars"),
            w(106.0, "cars"),
            w(110.0, "end"),
            w(115.0, "after"),
        ],
        &[],
        Some(loudness),
    );
    start_edit(&lab);
    let answer = run(
        &lab,
        r##"const t = timeline();
const s = t.split({at: "start", until: "after", layout: "left_right", enter: "cut", leave: "cut"});
return t.push(s.id, {beats: [["cars", 0.7], ["end", 1.0]], over: 0.4})"##,
    );
    let text = ok(&answer);
    assert!(
        text.contains("is said 2 times") && text.contains("where the sound is loudest"),
        "{text}"
    );
    let t = edit(&lab);
    let Anchor::Moment { at, .. } = t.animations[0].keys[0].at else {
        panic!("a moment")
    };
    assert!(
        (at.seconds() - 106.0).abs() < 0.01,
        "the loud one: {}",
        at.seconds()
    );
    // The times are said back.
    assert!(
        text.contains("cars at") && text.contains("end at"),
        "{text}"
    );
}

#[test]
fn animate_with_a_property_takes_keys_as_they_are_changes_by_calling_again_and_takes_away() {
    let lab = lab("anim-props");
    recording(&lab, None);
    start_edit(&lab);
    ok(&run(
        &lab,
        r##"const t = timeline(); t.text("Hello", {at: 3, for: 8}); t.split({at: 3, for: 8, layout: "left_right"})"##,
    ));
    let t = edit(&lab);
    let text_item = t
        .items
        .iter()
        .find(|i| matches!(i.what, What::Text { .. }))
        .unwrap()
        .id
        .0;
    let split = t
        .items
        .iter()
        .find(|i| matches!(i.what, What::Split { .. }))
        .unwrap()
        .id
        .0;
    let clip = t.main.iter().find(|c| c.is_live()).unwrap().id.0;
    // Plain keys, seconds on the edit.
    ok(&run(
        &lab,
        &format!(
            r##"return timeline().animate("i{text_item}", {{property: "opacity", keys: [[3, 0, "linear"], [4, 1, "soft"]]}})"##
        ),
    ));
    // A cell's width, a clip's crop, with a push.
    ok(&run(
        &lab,
        &format!(
            r##"return timeline().animate("i{split}", {{property: "cell1.width", keys: [[4, 0.2]], over: 0.5, from: 0.5, ease: "push"}})"##
        ),
    ));
    ok(&run(
        &lab,
        &format!(
            r##"return timeline().animate("c{clip}", {{property: "crop_left", keys: [[5, 0.2]], over: 1, from: 0}})"##
        ),
    ));
    let t = edit(&lab);
    assert_eq!(t.animations.len(), 3);
    assert!(
        t.animations
            .iter()
            .any(|a| a.target == Target::Clip(editor_core::ClipId(clip))
                && a.property == Property::Crop(editor_core::Side::Left))
    );
    assert!(
        t.animations
            .iter()
            .any(|a| a.property == Property::CellWidth(1))
    );
    // Calling again with the same property replaces it (and keeps one).
    ok(&run(
        &lab,
        &format!(
            r##"return timeline().animate("i{text_item}", {{property: "opacity", keys: [[3, 1], [6, 0.5]]}})"##
        ),
    ));
    let t = edit(&lab);
    assert_eq!(
        t.animations
            .iter()
            .filter(|a| a.property == Property::Opacity)
            .count(),
        1
    );
    assert_eq!(
        t.animations
            .iter()
            .find(|a| a.property == Property::Opacity)
            .unwrap()
            .keys
            .len(),
        2
    );
    // Listed in plain words, for one thing or all.
    let one = run(
        &lab,
        &format!(r##"return timeline().animations("i{text_item}")"##),
    );
    assert!(
        ok(&one).contains("opacity of i") && one.text.contains("0.500"),
        "{}",
        one.text
    );
    let all = run(&lab, "return timeline().animations()");
    assert_eq!(ok(&all).lines().count(), 3, "{}", all.text);
    // Taken away: by property, and by its id.
    ok(&run(
        &lab,
        &format!(
            r##"return timeline().animate("i{text_item}", {{property: "opacity", keys: false}})"##
        ),
    ));
    assert_eq!(edit(&lab).animations.len(), 2);
    let id = edit(&lab).animations[0].id.0;
    ok(&run(&lab, &format!(r#"return timeline().remove("a{id}")"#)));
    assert_eq!(edit(&lab).animations.len(), 1);
    ok(&run(&lab, "undo()"));
    assert_eq!(
        edit(&lab).animations.len(),
        2,
        "one undo step brings it back"
    );
}

#[test]
fn what_cannot_be_animated_or_is_unclear_is_said_in_words() {
    let lab = lab("anim-bad");
    recording(&lab, None);
    start_edit(&lab);
    ok(&run(
        &lab,
        r##"const t = timeline(); t.split({at: 3, for: 8, layout: "left_right"}); t.text("x", {at: 3, for: 2})"##,
    ));
    let t = edit(&lab);
    let split = t
        .items
        .iter()
        .find(|i| matches!(i.what, What::Split { .. }))
        .unwrap()
        .id
        .0;
    for (call, says) in [
        (
            format!(r#"t.animate("i{split}", {{property: "wobble", keys: [[3, 1]]}})"#),
            "is not known",
        ),
        (
            format!(r#"t.animate("i{split}", {{property: "opacity", keys: [[3, 1]]}})"#),
            "cannot",
        ),
        (
            format!(r#"t.animate("i{split}", {{property: "divide", keys: [[3, 0.6, "bouncy"]]}})"#),
            "hold, linear, soft, push, overshoot or resist",
        ),
        (
            format!(r#"t.animate("i{split}", {{property: "divide"}})"#),
            "keys are moments",
        ),
        (
            format!(
                r#"t.animate("i{split}", {{property: "cell1.width", keys: [[3, 0.2]], over: 0.4}})"#
            ),
            "from: the value before",
        ),
        (
            format!(
                r#"t.animate("i{split}", {{property: "divide", keys: [["never said anywhere", 0.6]]}})"#
            ),
            "is not said",
        ),
        (
            format!(r#"t.animate("i{split}", {{property: "divide", keys: false}})"#),
            "no such animation",
        ),
        (r#"t.push("i1", {})"#.to_string(), "each beat"),
    ] {
        let answer = run(&lab, &format!("const t = timeline(); {call}"));
        assert!(
            answer.failed() && answer.text.contains(says),
            "{call}: {}",
            answer.text
        );
    }
}

#[test]
fn flinch_knocks_a_character_at_each_time_and_away_says_which_way() {
    let lab = lab("anim-flinch");
    recording(&lab, None);
    start_edit(&lab);
    let answer = run(
        &lab,
        r##"const t = timeline();
const c = t.character({who: "bot", at: 2, for: 20});
t.animate(c.item, {moves: ["flinch"], at: ["cars", "Transformers"], away: "left", strength: 1.5});
return c.item"##,
    );
    ok(&answer);
    let t = edit(&lab);
    let What::Character { moves, .. } = &t.items[0].what else {
        panic!("a character")
    };
    let flinches: Vec<_> = moves
        .iter()
        .filter(|m| m.kind == MoveKind::Flinch)
        .collect();
    assert_eq!(flinches.len(), 2);
    assert!(
        flinches
            .iter()
            .all(|m| (m.angle - 180.0).abs() < 1e-6 && (m.strength - 1.5).abs() < 1e-6)
    );
    let Anchor::Moment { at, .. } = flinches[0].from else {
        panic!("a moment")
    };
    assert!((at.seconds() - 104.3).abs() < 0.01);
    // As an object in moves, and without times it says what is missing.
    ok(&run(
        &lab,
        r#"const t = timeline(); t.animate(t.items()[0].split(" ")[0], {moves: [{kind: "flinch", at: [8, 12], away: 90}]})"#,
    ));
    let answer = run(
        &lab,
        r#"const t = timeline(); const c = t.character({who: "bot", at: 2, for: 5, moves: ["flinch"]})"#,
    );
    assert!(
        answer.failed() && answer.text.contains("flinch needs times"),
        "{}",
        answer.text
    );
}

#[test]
fn both_shapes_of_animate_are_unambiguous_and_search_finds_them() {
    for query in [
        "t.animate",
        "t.push",
        "t.animations",
        "animation",
        "keyframes",
        "divide",
        "flinch",
    ] {
        let found = crate::help::search(query);
        assert!(found.contains("Example:"), "{query}: {found}");
    }
    let found = crate::help::search("t.animate");
    assert!(
        found.contains("property") && found.contains("flinch"),
        "{found}"
    );
    assert!(crate::help::search("t.push").contains("beats"), "t.push");
}

#[test]
fn the_edit_is_the_last_in_the_list_as_the_screen_shows_it_and_moving_one_to_the_end_changes_it() {
    let lab = lab("anim-last");
    recording(&lab, None);
    ok(&run(
        &lab,
        r#"timeline("First").add("m1", {from: 99, to: 105, exact: true})"#,
    ));
    let desk = lab.engine.open().desk;
    desk.edit(
        "Old",
        &[Command::NewTimeline {
            name: "Second".into(),
            shape: None,
        }],
    )
    .expect("second");
    // The last in the list, even though the first has the newest clips.
    let answer = run(&lab, "return timeline().name");
    assert!(ok(&answer).contains("Second"), "{}", answer.text);
    // "Open this one instead" on the screen moves it to the end: then it is the edit Claude gets.
    let first = desk
        .now()
        .project
        .timelines
        .iter()
        .find(|t| t.name == "First")
        .unwrap()
        .id;
    desk.edit(
        "Open",
        &[Command::MoveTimeline {
            timeline: first,
            to: 1,
        }],
    )
    .expect("moved");
    let answer = run(&lab, "return timeline().name");
    assert!(ok(&answer).contains("First"), "{}", answer.text);
    let project = run(&lab, "return project()");
    assert!(
        ok(&project).contains("older edits") && project.text.contains("Second"),
        "{}",
        project.text
    );
    let _ = Ticks::ZERO;
}
