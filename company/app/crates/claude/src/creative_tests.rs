//! Slice C1 of CREATIVE.md: crop and split screen as Claude uses them. The words are made up, as in
//! `tests.rs`; no picture is drawn (that is the player's), so what is checked is the project and the
//! layers core works out from it.

use std::sync::Arc;

use editor_core::layers::layers_at;
use editor_core::{CellSource, Crop, ItemId, SplitLayout, Timeline, What, lay_out};

use crate::tests::{Lab, lab, run, video};

const PLANTS: &[(f64, &str)] = &[
    (100.0, "So the alarm goes off."),
    (104.0, "And we are fine."),
    (300.0, "Pull up pull up!"),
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

/// A recording of 10 minutes with a 30 second moment in an edit called `name`.
fn made(lab: &Lab, name: &str) {
    video(lab, "Stream.mp4", 600.0, PLANTS);
    ok(&run(
        lab,
        &format!(r##"timeline("{name}").add("m1", {{from: 100, to: 130, exact: true}})"##),
    ));
}

fn splits(t: &Timeline) -> Vec<(ItemId, &What)> {
    t.items
        .iter()
        .filter(|i| matches!(i.what, What::Split { .. }))
        .map(|i| (i.id, &i.what))
        .collect()
}

// ---- t.crop ----

#[test]
fn crop_shows_a_part_of_the_video_and_reset_takes_it_away() {
    let lab = lab("c1-crop");
    made(&lab, "Crop");
    let answer = run(
        &lab,
        r##"const t = timeline("Crop"); return t.crop(undefined, [0, 0, 0.27, 0.36])"##,
    );
    assert!(
        ok(&answer).contains("cropped to [0, 0, 0.27, 0.36]"),
        "{}",
        answer.text
    );
    let t = edit(&lab, "Crop");
    let c = t.main.iter().find(|c| c.is_live()).expect("a clip");
    assert!(
        (c.crop.right - 0.73).abs() < 1e-4 && (c.crop.bottom - 0.64).abs() < 1e-4,
        "{:?}",
        c.crop
    );
    // The picture is the cropped part, in its own shape, with nothing stretched.
    let id = c.id.0;
    let answer = run(&lab, &format!(r##"return timeline("Crop").crop("c{id}")"##));
    assert!(ok(&answer).contains("taken away"), "{}", answer.text);
    assert_eq!(
        edit(&lab, "Crop")
            .main
            .iter()
            .find(|c| c.is_live())
            .unwrap()
            .crop,
        Crop::default()
    );
}

#[test]
fn a_crop_outside_the_frame_or_too_small_is_refused_in_plain_words() {
    let lab = lab("c1-crop-bad");
    made(&lab, "Crop");
    for bad in [
        "[0, 0, 1.5, 1]",
        "[0.5, 0, 0.2, 1]",
        "[0, 0, 0.01, 0.01]",
        "[0, 0, 1]",
        "\"face\"",
    ] {
        let answer = run(
            &lab,
            &format!(r##"return timeline("Crop").crop(undefined, {bad})"##),
        );
        assert!(
            answer.failed() && answer.text.contains("[left, top, right, bottom]")
                || answer.text.contains("too small"),
            "{bad}: {}",
            answer.text
        );
    }
    // Undo is one step: the crop is gone with it.
    ok(&run(
        &lab,
        r##"return timeline("Crop").crop(undefined, [0, 0, 0.5, 0.5])"##,
    ));
    ok(&run(&lab, "undo()"));
    assert_eq!(
        edit(&lab, "Crop")
            .main
            .iter()
            .find(|c| c.is_live())
            .unwrap()
            .crop,
        Crop::default()
    );
}

// ---- t.split ----

#[test]
fn the_founders_scene_the_streamer_cropped_on_the_left_a_colour_cell_on_the_right() {
    let lab = lab("c1-scene");
    made(&lab, "Vibe");
    let answer = run(
        &lab,
        r##"const t = timeline("Vibe");
const s = t.split({at: 5, until: 15, layout: "left_right", gap: 0.01,
  left: {crop: [0, 0, 0.27, 0.36]}, right: {colour: "#1d1b2e"}, enter: "slide", leave: "slide"});
return [s.id, s.cells.join(","), t.check({}).warnings.length].join("|")"##,
    );
    let text = ok(&answer);
    let split = splits(&edit(&lab, "Vibe"))
        .first()
        .map(|s| s.0)
        .expect("a split");
    assert!(
        text.contains(&format!("i{}|i{}.0,i{}.1|", split.0, split.0, split.0)),
        "{text}"
    );
    let t = edit(&lab, "Vibe");
    let What::Split {
        layout,
        cells,
        enter,
        leave,
        gap,
        ..
    } = &splits(&t)[0].1
    else {
        unreachable!()
    };
    assert_eq!(*layout, SplitLayout::LeftRight);
    assert_eq!(
        (*enter, *leave),
        (editor_core::SplitMove::Slide, editor_core::SplitMove::Slide)
    );
    assert!((gap - 0.01).abs() < 1e-6);
    assert_eq!(cells[0].source, CellSource::Main);
    assert!(
        (cells[0].crop.right - 0.73).abs() < 1e-4 && (cells[0].crop.bottom - 0.64).abs() < 1e-4
    );
    assert_eq!(cells[1].source, CellSource::Colour("#1d1b2e".into()));
    // Core draws it: the main picture and the colour panel, each in its own window, between the ways in and out.
    let layout_ = lay_out(&t);
    let frame = editor_core::Frames::from_seconds(10.0, t.rate);
    let layers = layers_at(
        &lab.engine.open().desk.now().project,
        &t,
        &layout_,
        &[],
        frame,
    );
    let windows: Vec<_> = layers.iter().filter(|l| l.window.is_some()).collect();
    assert!(windows.len() >= 2, "{} layers", layers.len());
    assert!(
        windows
            .iter()
            .any(|l| format!("{:?}", l.paint).contains("Colour")),
        "a colour cell"
    );
    // The list says what it is.
    let answer = run(&lab, r##"return timeline("Vibe").items()"##);
    let items = ok(&answer);
    assert!(
        items.contains("split screen left_right")
            && items.contains("left=video crop [0, 0, 0.27, 0.36]")
            && items.contains("right=colour #1d1b2e"),
        "{items}"
    );
}

#[test]
fn every_layout_has_the_cells_core_gives_it() {
    let lab = lab("c1-layouts");
    made(&lab, "L");
    let tid = |n: &str| n.to_string();
    let _ = tid;
    let script = |layout: &str, extra: &str| {
        format!(
            r##"const t = timeline("L"); return t.split({{at: 2, for: 5, layout: "{layout}", {extra}}}).cells.length"##
        )
    };
    for (layout, extra, n) in [
        ("left_right", "", "2"),
        ("top_bottom", "", "2"),
        ("thirds", "", "3"),
        (
            "pip",
            r##"small: {crop: [0, 0, 0.27, 0.36]}, corner: "top_right""##,
            "2",
        ),
        ("face_big", "top: {crop: [0, 0, 0.27, 0.36]}", "2"),
    ] {
        let answer = run(&lab, &script(layout, extra));
        assert!(ok(&answer).contains(n), "{layout}: {}", answer.text);
    }
    let t = edit(&lab, "L");
    let all: Vec<&What> = splits(&t).into_iter().map(|s| s.1).collect();
    assert_eq!(all.len(), 5);
    // pip: the game full, the face cam small in the corner core says; slide is not its default, grow is.
    let What::Split {
        layout,
        cells,
        enter,
        ..
    } = all[3]
    else {
        unreachable!()
    };
    assert!(matches!(
        layout,
        SplitLayout::PictureInPicture {
            corner: editor_core::Corner::TopRight
        }
    ));
    assert_eq!(cells[0].box_, editor_core::Rect::FULL);
    assert_eq!(
        cells[1].box_,
        SplitLayout::PictureInPicture {
            corner: editor_core::Corner::TopRight
        }
        .boxes(0.0)[1]
    );
    assert_eq!(*enter, editor_core::SplitMove::Grow);
    // face_big: the face cam on top, cropped, the whole game below.
    let What::Split { layout, cells, .. } = all[4] else {
        unreachable!()
    };
    assert_eq!(*layout, SplitLayout::TopBottom);
    assert_eq!(cells[0].source, CellSource::Main);
    assert!((cells[0].crop.right - 0.73).abs() < 1e-4);
    assert_eq!(
        (cells[1].source.clone(), cells[1].crop),
        (CellSource::Main, Crop::default())
    );
    assert_eq!(cells[0].box_, SplitLayout::TopBottom.boxes(0.01)[0]);
}

#[test]
fn a_cell_can_show_another_file_and_free_cells_have_boxes() {
    let lab = lab("c1-media");
    made(&lab, "M");
    let other = video(&lab, "Other.mp4", 60.0, &[]).0;
    let answer = run(
        &lab,
        &format!(
            r##"const t = timeline("M");
t.split({{at: 2, for: 5, layout: "left_right", right: {{media: "m{other}", crop: [0, 0, 0.5, 0.5], from: 4}}}});
return t.split({{at: 10, for: 5, layout: "free", cells: [{{box: [0, 0, 0.6, 1]}}, {{box: [0.6, 0, 1, 0.5], colour: "#202020", round: 0.05}}]}}).cells.length"##
        ),
    );
    assert!(ok(&answer).contains('2'), "{}", answer.text);
    let t = edit(&lab, "M");
    let all = splits(&t);
    let What::Split { cells, .. } = all[0].1 else {
        unreachable!()
    };
    assert!(matches!(cells[1].source, CellSource::Media { from, .. } if from.seconds() == 4.0));
    let What::Split { layout, cells, .. } = all[1].1 else {
        unreachable!()
    };
    assert_eq!(*layout, SplitLayout::Free);
    assert!((cells[1].round - 0.05).abs() < 1e-6);
}

#[test]
fn what_cannot_be_made_yet_or_is_wrong_is_refused_in_words() {
    let lab = lab("c1-refused");
    made(&lab, "R");
    for (call, says) in [
        (r##"right: {character: "Nervy"}"##, "There is no character"),
        (r##"right: {chat: ["LMAO"]}"##, "not built yet"),
        (r##"right: {colour: "red"}"##, "is not a colour"),
        (r##"right: {media: "m9"}"##, "there is no file"),
        (
            r##"left: {crop: [0, 0, 2, 1]}"##,
            "[left, top, right, bottom]",
        ),
        (r##"enter: "spin""##, "cut, slide, fade or grow"),
        (
            r##"layout: "star""##,
            "left_right, top_bottom, pip, thirds, face_big or free",
        ),
        (r##"layout: "face_big""##, "face_big needs top:{crop"),
        (r##"layout: "free""##, "needs cells"),
    ] {
        let answer = run(
            &lab,
            &format!(r##"const t = timeline("R"); t.split({{at: 2, for: 5, {call}}})"##),
        );
        assert!(
            answer.failed() && answer.text.contains(says),
            "{call}: {}",
            answer.text
        );
    }
    assert!(splits(&edit(&lab, "R")).is_empty(), "nothing was changed");
}

// ---- things inside a cell ----

#[test]
fn a_text_and_an_imported_picture_stand_inside_a_cell_and_go_free_when_the_split_goes() {
    let lab = lab("c1-inside");
    made(&lab, "In");
    // Any file the person brought in works: here a second video stands for a picture.
    let logo = video(&lab, "Logo.mp4", 30.0, &[]).0;
    let answer = run(
        &lab,
        &format!(
            r##"const t = timeline("In");
const s = t.split({{at: 2, until: 20, layout: "left_right", right: {{colour: "#1d1b2e"}}}});
const p = t.place("m{logo}", {{at: 3, for: 5, x: 0.5, y: 0.6, width: 0.8, in: s.cells[1]}});
const x = t.text("not the database...", {{at: 4, for: 3, y: 0.2, in: s.cells[1]}});
return [s.id, p.item, x.item].join("|")"##
        ),
    );
    let text = ok(&answer).to_string();
    let t = edit(&lab, "In");
    let inside: Vec<_> = t.items.iter().filter(|i| i.inside.is_some()).collect();
    assert_eq!(inside.len(), 2, "{text}");
    let split = splits(&t)[0].0;
    assert!(inside.iter().all(|i| i.inside == Some((split, 1))));
    let items = run(&lab, r##"return timeline("In").items()"##);
    assert_eq!(
        items
            .text
            .matches(&format!("inside i{}.1", split.0))
            .count(),
        2,
        "{}",
        items.text
    );
    // A cell that is not there is said.
    let answer = run(
        &lab,
        &format!(
            r##"timeline("In").text("x", {{at: 4, for: 2, in: "i{}.5"}})"##,
            split.0
        ),
    );
    assert!(
        answer.failed() && answer.text.contains("has 2 cells"),
        "{}",
        answer.text
    );
    // With keep_inside the split goes and they stay on the full frame (by default they go with it).
    let answer = run(
        &lab,
        &format!(r##"return timeline("In").remove("i{}", {{keep_inside: true}})"##, split.0),
    );
    ok(&answer);
    let t = edit(&lab, "In");
    assert!(splits(&t).is_empty());
    assert!(t.items.iter().all(|i| i.inside.is_none()), "freed");
    assert_eq!(t.items.len(), 2, "the things are still there");
}

#[test]
fn a_split_is_changed_by_its_id_and_the_clip_split_still_works() {
    let lab = lab("c1-change");
    made(&lab, "Ch");
    let answer = run(
        &lab,
        r##"const t = timeline("Ch");
const s = t.split({at: 2, for: 8, layout: "left_right"});
t.split(s.id, {right: {colour: "#000000"}, left: {crop: [0, 0, 0.5, 0.5]}, enter: "fade", gap: 0.02, enter_for: 1});
return s.id"##,
    );
    ok(&answer);
    let t = edit(&lab, "Ch");
    let What::Split {
        cells,
        enter,
        gap,
        length_in,
        ..
    } = splits(&t)[0].1
    else {
        unreachable!()
    };
    assert_eq!(cells[1].source, CellSource::Colour("#000000".into()));
    assert!((cells[0].crop.right - 0.5).abs() < 1e-4);
    assert_eq!(*enter, editor_core::SplitMove::Fade);
    assert!((gap - 0.02).abs() < 1e-6);
    assert_eq!(length_in.seconds(t.rate), 1.0);
    // A thing that is not a split is said; so is a layout change.
    let answer = run(
        &lab,
        r##"const t = timeline("Ch"); t.zoom({at: 3, for: 1}); t.split(t.items()[1].split(" ")[0], {gap: 0})"##,
    );
    assert!(answer.failed(), "{}", answer.text);
    // t.split(clip, time) is the old one.
    let clip = t.main.iter().find(|c| c.is_live()).unwrap().id.0;
    let answer = run(
        &lab,
        &format!(r##"return timeline("Ch").split("c{clip}", 110)"##),
    );
    assert!(ok(&answer).contains('c'), "{}", answer.text);
}

#[test]
fn what_the_person_set_by_hand_in_a_split_is_left_alone() {
    let lab = lab("c1-hand");
    made(&lab, "H");
    let answer = run(
        &lab,
        r##"return timeline("H").split({at: 2, for: 8, right: {colour: "#111111"}}).id"##,
    );
    let id = ok(&answer)
        .lines()
        .find(|l| l.starts_with('i'))
        .unwrap_or("")
        .trim()
        .to_string();
    let id = if id.is_empty() {
        format!("i{}", splits(&edit(&lab, "H"))[0].0.0)
    } else {
        id
    };
    // The person recolours the panel in the window.
    let desk = lab.engine.open().desk;
    let mut item = edit(&lab, "H")
        .items
        .iter()
        .find(|i| i.id.0.to_string() == id.trim_start_matches('i'))
        .cloned()
        .expect("item");
    if let What::Split { cells, .. } = &mut item.what {
        cells[1].source = CellSource::Colour("#abcdef".into());
    }
    item.by_hand.push(editor_core::Part::Look);
    desk.edit("Hand", &[editor_core::Command::ChangeItem { item }])
        .expect("by the person");
    let answer = run(
        &lab,
        &format!(r##"return timeline("H").split("{id}", {{right: {{colour: "#000000"}}}})"##),
    );
    let t = edit(&lab, "H");
    let What::Split { cells, .. } = splits(&t)[0].1 else {
        unreachable!()
    };
    assert_eq!(
        cells[1].source,
        CellSource::Colour("#abcdef".into()),
        "{}",
        answer.text
    );
}

// ---- look with a grid ----

// ---- search finds them ----

#[test]
fn search_finds_crop_and_split_screen_with_an_example() {
    for query in [
        "crop",
        "t.crop",
        "split screen",
        "t.split",
        "face cam",
        "picture in picture",
        "look",
    ] {
        let found = crate::help::search(query);
        assert!(found.contains("Example:"), "{query}: {found}");
    }
    assert!(crate::help::search("t.split").contains("left_right"));
    assert!(crate::help::search("crop").contains("t.crop("));
}

// ---- Small joins: the grid is drawn, words for t.look, ids in remove_edit, good slices ----

#[test]
fn look_with_grid_draws_the_grid_and_the_old_note_is_gone() {
    let lab = lab("c1-grid-real");
    let Some(v) = crate::tools_tests::make(&lab, "stream.mp4", 12) else {
        return;
    };
    let script = |opts: &str| {
        format!(
            r##"const t = timeline("G"); t.add("m{}", {{from: 1, to: 10}}); return look(t, ["0:03"]{opts})"##,
            v.0
        )
    };
    let plain = run(&lab, &script(""));
    let grid = run(&lab, &script(", {grid: true}"));
    assert_eq!(plain.pictures.len(), 1, "{}", plain.text);
    assert_eq!(grid.pictures.len(), 1, "{}", grid.text);
    assert_ne!(
        plain.pictures[0], grid.pictures[0],
        "the grid is drawn on the picture"
    );
    assert!(
        !grid.text.contains("grid:") && !grid.text.contains("not drawn"),
        "{}",
        grid.text
    );
    // And t.look takes it too.
    let again = run(
        &lab,
        r##"const t = timeline("G"); return t.look(["0:03"], {grid: true})"##,
    );
    assert!(!again.failed(), "{}", again.text);
}

#[test]
fn t_look_takes_words_said_on_the_edit_as_well_as_times() {
    let lab = lab("c1-look-words");
    made(&lab, "W");
    let answer = run(&lab, r##"return timeline("W").look("the alarm goes")"##);
    let text = ok(&answer);
    // The alarm is said 10 seconds into this edit.
    assert!(text.contains("0:10"), "{text}");
    let answer = run(
        &lab,
        r##"return timeline("W").look(["0:20", "we are fine"])"##,
    );
    assert!(
        ok(&answer).contains("0:20") && answer.text.contains("0:14"),
        "{}",
        answer.text
    );
    // Words that are not said still get a plain sentence, not "is not a time".
    let answer = run(&lab, r##"return timeline("W").look("never said at all")"##);
    assert!(
        answer.failed() && answer.text.contains("is not said in this edit"),
        "{}",
        answer.text
    );
}

#[test]
fn remove_edit_names_the_real_id_to_restore() {
    let lab = lab("c1-remove-edit");
    made(&lab, "Gone");
    let id = edit(&lab, "Gone").id.0;
    let answer = run(&lab, &format!(r##"return remove_edit("t{id}")"##));
    let text = ok(&answer);
    assert!(text.contains(&format!("restore(\"t{id}\")")), "{text}");
    if id != 2 {
        assert!(!text.contains("restore(\"t2\")"), "{text}");
    }
}

/// "Best of" with one slice from the footage, given its moment and marked good.
fn a_good_slice(lab: &Lab) {
    video(lab, "Stream.mp4", 600.0, PLANTS);
    ok(&run(
        lab,
        r##"const t = timeline("Best of");
t.slices([{name: "the alarm", why: "x", m: "m1", from: "so the alarm goes off", to: "we are fine"}]);
return t"##,
    ));
    let t = edit(lab, "Best of");
    let id = t.slices[0].id.0;
    ok(&run(
        lab,
        &format!(
            r##"const t = timeline("Best of"); t.add("m1", {{slice: "s{id}"}}); return t.good("s{id}")"##
        ),
    ));
}

#[test]
fn a_split_a_crop_and_a_character_on_a_good_slice_say_to_open_it_again() {
    let lab = lab("c1-good");
    a_good_slice(&lab);
    let id = edit(&lab, "Best of").slices[0].id.0;
    let again = format!("t.open_again(\"s{id}\")");
    // Something on a good slice: refused, and the way out is named.
    let clip = edit(&lab, "Best of").main[0].id.0;
    let crop = format!(r##"t.crop("c{clip}", [0, 0, 0.5, 0.5])"##);
    for call in [
        r##"t.split({at: 1, for: 2, layout: "left_right"})"##,
        r##"t.character({who: "blob", at: 1, for: 2})"##,
        crop.as_str(),
    ] {
        let answer = run(&lab, &format!(r##"const t = timeline("Best of"); {call}"##));
        let text = answer.text.replace('\\', "");
        assert!(
            answer.failed() && text.contains("open_again") && text.contains(&format!("s{id}")),
            "{call}: {text}"
        );
        let _ = &again;
    }
    // Everything at once: the good slice is left alone, and the answer says so.
    let before = edit(&lab, "Best of").main.clone();
    let answer = run(
        &lab,
        r##"const t = timeline("Best of"); t.add("m1", {from: "pull up pull up", to: "pull up pull up"}); return t.crop(undefined, [0, 0, 0.5, 0.5])"##,
    );
    let text = ok(&answer);
    assert!(
        text.contains("because they are good") && text.contains("open_again"),
        "{text}"
    );
    assert_eq!(edit(&lab, "Best of").main[0], before[0]);
}
