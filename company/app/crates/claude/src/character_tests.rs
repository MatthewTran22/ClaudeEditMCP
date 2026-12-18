//! Slice C2 of CREATIVE.md: characters, props and animation as Claude uses them. The words are made up,
//! as in `tests.rs`. Nothing is drawn here (that is the player's); what is checked is the project, what
//! `t.items()` says, and the layers core works out from it.

use std::sync::Arc;

use editor_core::layers::layers_at;
use editor_core::{Expression, Eyes, Figure, Item, MoveKind, PartTag, Timeline, What, lay_out};

use crate::tests::{Lab, lab, run, video};

const PLANTS: &[(f64, &str)] = &[
    (102.0, "Why is it deleting everything?"),
    (112.0, "And it's all gone."),
    (120.0, "No way."),
];

fn ok(answer: &crate::door::Answer) -> &str {
    assert!(!answer.failed(), "{}", answer.text);
    &answer.text
}

fn edit(lab: &Lab, name: &str) -> Arc<Timeline> {
    lab.engine
        .open()
        .desk
        .now()
        .project
        .timelines
        .iter()
        .find(|t| t.name == name)
        .cloned()
        .expect("the edit")
}

fn figures(lab: &Lab) -> Vec<Figure> {
    lab.engine.open().desk.now().project.figures.clone()
}

/// A recording and an edit with its first 30 seconds of it.
fn made(lab: &Lab, name: &str) {
    video(lab, "Stream.mp4", 600.0, PLANTS);
    ok(&run(
        lab,
        &format!(r#"timeline("{name}").add("m1", {{from: 100, to: 130, exact: true}})"#),
    ));
}

fn characters_of(t: &Timeline) -> Vec<&Item> {
    t.items
        .iter()
        .filter(|i| matches!(i.what, What::Character { .. }))
        .collect()
}

// ---- character() and characters() ----

#[test]
fn a_character_is_made_once_listed_and_changed_by_its_name() {
    let lab = lab("c2-make");
    made(&lab, "C");
    let answer = run(
        &lab,
        r##"const n = character({name: "Nervy", like: "blob", colour: "#f28c28", outline: "#1a1a1a"}); return n.id + "|" + n.made"##,
    );
    assert!(
        ok(&answer).contains("f") && answer.text.contains("|new"),
        "{}",
        answer.text
    );
    let f = figures(&lab);
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].name, "Nervy");
    assert_eq!(f[0].parts[0].fill.as_deref(), Some("#f28c28"));
    // The same name again changes it, everywhere.
    let answer = run(
        &lab,
        r##"return character({name: "nervy", like: "blob", colour: "#00aa00", eyes: "round"}).made"##,
    );
    assert!(ok(&answer).contains("changed"), "{}", answer.text);
    let f = figures(&lab);
    assert_eq!(f.len(), 1, "no second one");
    assert_eq!(f[0].parts[0].fill.as_deref(), Some("#00aa00"));
    assert_eq!(f[0].face.as_ref().map(|x| x.eyes), Some(Eyes::Round));
    let answer = run(&lab, "return characters()");
    let text = ok(&answer);
    assert!(
        text.contains("Nervy") && text.contains("used 0 times"),
        "{text}"
    );
    for built_in in ["blob", "bot", "bean", "block"] {
        assert!(text.contains(built_in), "{text}");
    }
}

#[test]
fn a_character_is_composed_from_shapes_in_a_few_lines() {
    let lab = lab("c2-parts");
    made(&lab, "C");
    let answer = run(
        &lab,
        r##"return character({name: "Boltz", like: "bot", colour: "#3fbf6a", eyes: "visor",
  parts: [["line", 0, -1, 0, -1.4, "#222222", "head"], ["ellipse", 0, -1.45, 0.2, 0.2, "#ff4040", "head"],
          ["rect", 0.8, 0.3, 0.3, 0.3, "#999999", "arm_right", 0.05], ["poly", [[0,1.4],[0.2,1.7],[-0.2,1.7]], "#ffcc00", "leg_left"]]}).parts"##,
    );
    let built_in = Figure::built_in("bot", Some("#3fbf6a"))
        .unwrap()
        .parts
        .len();
    assert!(
        ok(&answer).contains(&(built_in + 4).to_string()),
        "{}",
        answer.text
    );
    let f = &figures(&lab)[0];
    assert!(
        f.parts
            .iter()
            .any(|p| p.tag == PartTag::ArmRight && p.fill.as_deref() == Some("#999999"))
    );
    // Alone, with no starting character: only its parts.
    let answer = run(
        &lab,
        r##"return character({name: "Bit", parts: [["rect", 0, 0, 1, 1, "#ffffff", "body"]]}).parts"##,
    );
    assert!(ok(&answer).contains('1'), "{}", answer.text);
}

#[test]
fn what_is_wrong_in_a_character_is_said_and_nothing_is_made() {
    let lab = lab("c2-bad");
    made(&lab, "C");
    for (call, says) in [
        (r##"{name: "A"}"##, "needs like"),
        (r##"{like: "blob"}"##, "give it a name"),
        (
            r##"{name: "A", like: "dragon"}"##,
            "blob, bot, bean or block",
        ),
        (
            r##"{name: "A", like: "blob", colour: "orange"}"##,
            "is not a colour",
        ),
        (
            r##"{name: "A", like: "blob", eyes: "laser"}"##,
            "dots, round, square or visor",
        ),
        (
            r##"{name: "A", like: "blob", parts: [["cube", 0, 0]]}"##,
            "ellipse, rect, line or poly",
        ),
        (
            r##"{name: "A", like: "blob", parts: [["ellipse", 0, 0, 1, 1, "#ffffff", "tail"]]}"##,
            "part tag",
        ),
        (
            r##"{name: "A", like: "blob", parts: [["poly", [[0,0],[1,1]], "#ffffff"]]}"##,
            "at least 3 points",
        ),
        (
            r##"{name: "A", like: "blob", parts: [["ellipse", 0, 0, 99, 1, "#ffffff"]]}"##,
            "within -4 to 4",
        ),
    ] {
        let answer = run(&lab, &format!("return character({call})"));
        assert!(
            answer.failed() && answer.text.contains(says),
            "{call}: {}",
            answer.text
        );
    }
    assert!(figures(&lab).is_empty());
}

#[test]
fn a_picture_the_person_brought_becomes_a_character_and_nothing_is_refused() {
    let lab = lab("c2-picture");
    made(&lab, "C");
    // Any file the person brought in works; a second video stands for a logo.
    let logo = video(&lab, "Logo.mp4", 30.0, &[]).0;
    let answer = run(
        &lab,
        &format!(r##"return character({{name: "Logo", picture: "m{logo}", eyes: "round"}}).id"##),
    );
    ok(&answer);
    assert_eq!(figures(&lab)[0].picture.map(|m| m.0), Some(logo));
    // Or at once, by the file.
    let answer = run(
        &lab,
        &format!(
            r##"return timeline("C").character({{who: "m{logo}", at: 5, for: 3, face: "scared", moves: ["shake", "sweat"]}})"##
        ),
    );
    ok(&answer);
    assert_eq!(characters_of(&edit(&lab, "C")).len(), 1);
}

// ---- t.character ----

#[test]
fn a_character_is_put_on_the_picture_with_face_moves_and_words() {
    let lab = lab("c2-put");
    made(&lab, "C");
    let answer = run(
        &lab,
        r##"character({name: "Nervy", like: "blob", colour: "#f28c28"});
const t = timeline("C");
return t.character({who: "Nervy", at: "why is it deleting everything", until: "it's all gone", x: 0.8, y: 0.75, size: 0.25,
  face: "scared", moves: ["shake", "sweat"], strength: 1.5, faces: [["it's all gone", "dead"]],
  says: {text: "not the database...", at: "deleting everything", for: 2, kind: "think"}, enter: "pop", leave: "pop", flip: true})"##,
    );
    let text = ok(&answer);
    assert!(text.contains("who: f") && text.contains("Nervy"), "{text}");
    let t = edit(&lab, "C");
    let item = characters_of(&t)[0];
    let What::Character {
        place,
        flip,
        face,
        faces,
        moves,
        say,
        enter,
        ..
    } = &item.what
    else {
        unreachable!()
    };
    assert!((place.x - 0.8).abs() < 1e-6 && (place.width - 0.25).abs() < 1e-6);
    assert!(*flip);
    assert_eq!(*face, Expression::Scared);
    assert_eq!(faces.len(), 1);
    assert_eq!(faces[0].1, Expression::Dead);
    assert_eq!(
        moves.iter().map(|m| m.kind).collect::<Vec<_>>(),
        vec![MoveKind::Shake, MoveKind::Sweat]
    );
    assert!(moves.iter().all(|m| (m.strength - 1.5).abs() < 1e-6));
    assert_eq!(
        say.as_ref().map(|b| b.text.as_str()),
        Some("not the database...")
    );
    assert_eq!(enter.kind, editor_core::MotionKind::Pop);
    // On the Overlay lane, and in plain words in the list.
    assert_eq!(item.lane, editor_core::LaneKind::Overlay);
    let items = run(&lab, r#"return timeline("C").items()"#);
    let line = ok(&items);
    assert!(
        line.contains("character Nervy (f")
            && line.contains("face scared (changes to dead), moves shake+sweat")
            && line.contains("says \"not the database...\""),
        "{line}"
    );
}

#[test]
fn a_starting_character_can_be_used_by_name_at_once_and_a_wrong_name_says_what_exists() {
    let lab = lab("c2-who");
    made(&lab, "C");
    ok(&run(
        &lab,
        r#"return timeline("C").character({who: "bot", at: 3, for: 4})"#,
    ));
    assert_eq!(figures(&lab).len(), 1, "made when first used");
    assert_eq!(figures(&lab)[0].name, "bot");
    let answer = run(
        &lab,
        r#"return timeline("C").character({who: "Ghost", at: 3, for: 4})"#,
    );
    assert!(
        answer.failed() && answer.text.contains("characters() lists them"),
        "{}",
        answer.text
    );
    let answer = run(&lab, r#"return timeline("C").character({at: 3, for: 4})"#);
    assert!(
        answer.failed() && answer.text.contains("who is the name or id"),
        "{}",
        answer.text
    );
    for (extra, says) in [
        (r#"face: "grumpy""#, "calm, happy, laugh"),
        (r#"moves: ["fly"]"#, "shake, bob, waddle"),
        (
            r#"says: {text: "x", kind: "whisper"}"#,
            "talk, think or shout",
        ),
        (r#"faces: [["0:05"]]"#, "from that moment on"),
        (r#"walk: {from: [0, 0]}"#, "walk:"),
        (
            r#"walk: {from: [0, 0], to: [1, 1]}, path: [[0, 0, 0]]"#,
            "path or walk, not both",
        ),
    ] {
        let answer = run(
            &lab,
            &format!(r#"return timeline("C").character({{who: "bot", at: 3, for: 4, {extra}}})"#),
        );
        assert!(
            answer.failed() && answer.text.contains(says),
            "{extra}: {}",
            answer.text
        );
    }
}

#[test]
fn a_walk_crosses_the_frame_in_the_time_it_lasts_and_waddles() {
    let lab = lab("c2-walk");
    made(&lab, "C");
    ok(&run(
        &lab,
        r#"return timeline("C").character({who: "block", at: 4, for: 6, size: 0.2, walk: {from: [-0.2, 0.8], to: [1.2, 0.8]}})"#,
    ));
    let t = edit(&lab, "C");
    let What::Character { path, moves, .. } = &characters_of(&t)[0].what else {
        unreachable!()
    };
    assert_eq!(path.len(), 2);
    assert!((path[0].x + 0.2).abs() < 1e-6 && (path[1].x - 1.2).abs() < 1e-6);
    assert_eq!(path[1].at.seconds(t.rate), 6.0, "it arrives as it goes");
    assert!(moves.iter().any(|m| m.kind == MoveKind::Waddle));
    let items = run(&lab, r#"return timeline("C").items()"#);
    assert!(
        ok(&items).contains("walks -0.20,0.80 to 1.20,0.80"),
        "{}",
        items.text
    );
    // Core draws it: at the start it is outside on the left, at the end outside on the right.
    let layout = lay_out(&t);
    let project = lab.engine.open().desk.now().project.clone();
    let at = |s: f64| editor_core::Frames::from_seconds(s, t.rate);
    let x_of = |s: f64| {
        layers_at(&project, &t, &layout, &[], at(s))
            .into_iter()
            .find(|l| format!("{:?}", l.paint).contains("Figure"))
            .map(|l| l.x)
    };
    let (start, end) = (
        x_of(4.0).expect("drawn at the start"),
        x_of(9.9).expect("drawn near the end"),
    );
    assert!(start < 0.0 && end > 1.0, "{start} {end}");
}

#[test]
fn a_path_of_keys_is_kept_in_order() {
    let lab = lab("c2-path");
    made(&lab, "C");
    ok(&run(
        &lab,
        r#"return timeline("C").character({who: "bean", at: 2, for: 6, path: [{at: 4, x: 0.7, y: 0.5}, [0, 0.1, 0.9, 0.3, 5]]})"#,
    ));
    let t = edit(&lab, "C");
    let What::Character { path, .. } = &characters_of(&t)[0].what else {
        unreachable!()
    };
    assert_eq!(path.len(), 2);
    assert!(path[0].at < path[1].at);
    assert!((path[0].turn - 5.0).abs() < 1e-6 && (path[0].size - 0.3).abs() < 1e-6);
}

// ---- props ----

#[test]
fn a_prop_stands_beside_a_character_in_the_same_cell() {
    let lab = lab("c2-prop");
    made(&lab, "C");
    let answer = run(
        &lab,
        r##"const t = timeline("C");
const s = t.split({at: 2, until: 20, layout: "left_right", right: {colour: "#1d1b2e"}});
const c = t.character({who: "blob", at: 3, for: 6, in: s.cells[1]});
const p = t.prop({kind: "sweat", at: 4, for: 2, on: c.item});
return [s.id, c.item, p.item].join("|")"##,
    );
    ok(&answer);
    let t = edit(&lab, "C");
    let prop = t
        .items
        .iter()
        .find(|i| matches!(i.what, What::Prop { .. }))
        .expect("a prop");
    let character = characters_of(&t)[0];
    assert_eq!(prop.inside, character.inside, "the same cell");
    assert!(prop.inside.is_some());
    let (What::Prop { place: pp, .. }, What::Character { place: cp, .. }) =
        (&prop.what, &character.what)
    else {
        unreachable!()
    };
    assert!(
        pp.x > cp.x && pp.y < cp.y,
        "up and to the side: {pp:?} {cp:?}"
    );
    let items = run(&lab, r#"return timeline("C").items()"#);
    assert!(ok(&items).contains("prop sweat at"), "{}", items.text);
    for (call, says) in [
        (r#"{kind: "banana", at: 3}"#, "sweat, tear, exclaim"),
        (
            r#"{kind: "sweat", at: 3, on: "i999"}"#,
            "there is no such thing",
        ),
    ] {
        let answer = run(&lab, &format!(r#"return timeline("C").prop({call})"#));
        assert!(
            answer.failed() && answer.text.contains(says),
            "{call}: {}",
            answer.text
        );
    }
}

// ---- t.animate ----

#[test]
fn animate_gives_moves_and_a_face_to_a_placed_character_a_prop_and_a_picture_the_person_brought() {
    let lab = lab("c2-animate");
    made(&lab, "C");
    let logo = video(&lab, "Logo.mp4", 30.0, &[]).0;
    let answer = run(
        &lab,
        &format!(
            r##"const t = timeline("C");
const c = t.character({{who: "blob", at: 3, for: 6}});
const p = t.place("m{logo}", {{at: 3, for: 6, x: 0.3, y: 0.4, width: 0.3}});
const r = t.prop({{kind: "star", at: 3, for: 3}});
t.animate(c.item, {{moves: ["bounce"], face: "happy", x: 0.5, flip: true}});
t.animate(p.item, {{moves: ["shake", "sweat"], face: "scared", eyes: "round"}});
t.animate(r.item, {{moves: ["spin"]}});
return [c.item, p.item, r.item].join("|")"##
        ),
    );
    ok(&answer);
    let t = edit(&lab, "C");
    let What::Character {
        face,
        moves,
        flip,
        place,
        ..
    } = &characters_of(&t)[0].what
    else {
        unreachable!()
    };
    assert_eq!((*face, *flip), (Expression::Happy, true));
    assert_eq!(moves[0].kind, MoveKind::Bounce);
    assert!((place.x - 0.5).abs() < 1e-6);
    let picture = t
        .items
        .iter()
        .find(|i| matches!(i.what, What::Picture { .. }))
        .expect("the picture");
    let What::Picture { moves, face, .. } = &picture.what else {
        unreachable!()
    };
    assert_eq!(
        moves.iter().map(|m| m.kind).collect::<Vec<_>>(),
        vec![MoveKind::Shake, MoveKind::Sweat]
    );
    let (f, e) = face.as_ref().expect("googly eyes on top");
    assert_eq!((f.eyes, *e), (Eyes::Round, Expression::Scared));
    let items = run(&lab, r#"return timeline("C").items()"#);
    let text = ok(&items);
    assert!(
        text.contains(&format!("picture m{logo}, moves shake+sweat, face scared")),
        "{text}"
    );
    // More moves are added; replace starts again.
    ok(&run(
        &lab,
        &format!(
            r#"const t = timeline("C"); t.animate("i{}", {{moves: ["spin"], replace: true}})"#,
            picture.id.0
        ),
    ));
    let t = edit(&lab, "C");
    let What::Picture { moves, .. } = &t
        .items
        .iter()
        .find(|i| matches!(i.what, What::Picture { .. }))
        .unwrap()
        .what
    else {
        unreachable!()
    };
    assert_eq!(moves.len(), 1);
    // A text cannot be animated, and the answer says so.
    let answer = run(
        &lab,
        r#"const t = timeline("C"); const x = t.text("hi", {at: 3, for: 2}); t.animate(x.item, {moves: ["shake"]})"#,
    );
    assert!(
        answer.failed() && answer.text.contains("not a character, picture or prop"),
        "{}",
        answer.text
    );
}

// ---- removing ----

#[test]
fn a_character_in_use_is_not_removed_unless_its_uses_go_too_and_undo_brings_it_back() {
    let lab = lab("c2-remove");
    made(&lab, "C");
    ok(&run(
        &lab,
        r#"const n = character({name: "Nervy", like: "blob"}); timeline("C").character({who: "Nervy", at: 3, for: 4})"#,
    ));
    let id = figures(&lab)[0].id.0;
    let answer = run(&lab, &format!(r#"return remove_character("f{id}")"#));
    assert!(
        answer.failed() && answer.text.contains("used 1 times"),
        "{}",
        answer.text
    );
    ok(&run(
        &lab,
        &format!(r#"return remove_character("f{id}", {{with_uses: true}})"#),
    ));
    assert!(figures(&lab).is_empty());
    assert!(characters_of(&edit(&lab, "C")).is_empty());
    ok(&run(&lab, "undo()"));
    assert_eq!(figures(&lab).len(), 1);
    assert_eq!(characters_of(&edit(&lab, "C")).len(), 1);
    // Taking one item away leaves the character in the project.
    let item = characters_of(&edit(&lab, "C"))[0].id.0;
    ok(&run(
        &lab,
        &format!(r#"return timeline("C").remove("i{item}")"#),
    ));
    assert_eq!(figures(&lab).len(), 1);
}

// ---- the founder's scene ----

/// The exact script of the founder's scene, as guide("creative") gives it.
const SCENE: &str = r##"const t = timeline("xQc Vibe Coding");
const nervy = character({name:"Nervy", like:"blob", colour:"#f28c28"});
const s = t.split({at:"why is it deleting everything", until:"it's all gone", layout:"left_right", left:{crop:[0,0,0.27,0.36]}, right:{colour:"#1d1b2e"}, enter:"slide", leave:"slide"});
t.character({who:"Nervy", at:"why is it deleting everything", until:"it's all gone", in:s.cells[1], face:"scared", moves:["shake","sweat"], faces:[["it's all gone","dead"]], says:{text:"not the database...", at:"deleting everything", for:2.5}, enter:"pop", leave:"pop"});
return t.check();"##;

#[test]
fn the_founders_scene_the_streamer_on_the_left_a_stressed_character_shaking_and_sweating_on_the_right()
 {
    let lab = lab("c2-scene");
    made(&lab, "xQc Vibe Coding");
    // The guide's script is the one that runs.
    let guide = run(&lab, r#"return guide("creative")"#);
    ok(&guide);
    for line in SCENE.lines() {
        assert!(
            guide.text.replace('\r', "").contains(line),
            "the guide lacks: {line}"
        );
    }
    let answer = run(&lab, SCENE);
    let text = ok(&answer);
    assert!(text.contains("warnings"), "{text}");
    let t = edit(&lab, "xQc Vibe Coding");
    // The project: a split with the cropped streamer and a colour cell, a character inside the right cell.
    let split = t
        .items
        .iter()
        .find(|i| matches!(i.what, What::Split { .. }))
        .expect("a split");
    let What::Split { cells, .. } = &split.what else {
        unreachable!()
    };
    assert!((cells[0].crop.right - 0.73).abs() < 1e-4);
    assert_eq!(
        cells[1].source,
        editor_core::CellSource::Colour("#1d1b2e".into())
    );
    let nervy = characters_of(&t)[0];
    assert_eq!(nervy.inside, Some((split.id, 1)));
    let What::Character {
        face,
        moves,
        faces,
        say,
        ..
    } = &nervy.what
    else {
        unreachable!()
    };
    assert_eq!(*face, Expression::Scared);
    assert_eq!(
        moves.iter().map(|m| m.kind).collect::<Vec<_>>(),
        vec![MoveKind::Shake, MoveKind::Sweat]
    );
    assert_eq!(faces[0].1, Expression::Dead);
    assert_eq!(
        say.as_ref().map(|b| b.text.as_str()),
        Some("not the database...")
    );
    // Core's layers in the middle of it: the streamer's cell, the dark panel, and the character on the right.
    let layout = lay_out(&t);
    let project = lab.engine.open().desk.now().project.clone();
    let frame = editor_core::Frames::from_seconds(8.0, t.rate);
    let layers = layers_at(&project, &t, &layout, &[], frame);
    assert!(
        layers.iter().filter(|l| l.window.is_some()).count() >= 2,
        "cells"
    );
    let figure = layers
        .iter()
        .find(|l| format!("{:?}", l.paint).contains("Figure"))
        .expect("the character is drawn");
    assert!(figure.x > 0.5, "on the right: {}", figure.x);
    // The list says it in plain words.
    let items = run(&lab, r#"return timeline("xQc Vibe Coding").items()"#);
    let list = ok(&items);
    assert!(
        list.contains("split screen left_right")
            && list.contains("character Nervy")
            && list.contains("moves shake+sweat")
            && list.contains("inside i"),
        "{list}"
    );
    // One undo takes the whole scene back.
    ok(&run(&lab, "undo()"));
    let t = edit(&lab, "xQc Vibe Coding");
    assert!(t.items.is_empty());
}

#[test]
fn a_cell_can_say_who_stands_in_it() {
    let lab = lab("c2-cell");
    made(&lab, "C");
    let answer = run(
        &lab,
        r##"return timeline("C").split({at: 2, until: 20, layout: "left_right", left: {crop: [0, 0, 0.27, 0.36]},
  right: {colour: "#1d1b2e", character: {who: "blob", face: "scared", moves: ["shake"]}}})"##,
    );
    assert!(ok(&answer).contains("characters"), "{}", answer.text);
    let t = edit(&lab, "C");
    let split = t
        .items
        .iter()
        .find(|i| matches!(i.what, What::Split { .. }))
        .unwrap()
        .id;
    assert_eq!(characters_of(&t)[0].inside, Some((split, 1)));
}

#[test]
fn search_finds_every_character_command_by_its_name_with_an_example() {
    for query in [
        "character",
        "t.character",
        "characters",
        "remove_character",
        "t.prop",
        "prop",
        "t.animate",
        "animate",
        "mascot",
    ] {
        let found = crate::help::search(query);
        assert!(found.contains("Example:"), "{query}: {found}");
    }
    assert!(crate::help::search("t.character").contains("t.character("));
    assert!(crate::help::search("character").contains("character("));
    assert!(crate::help::search("t.animate").contains("t.animate("));
}
