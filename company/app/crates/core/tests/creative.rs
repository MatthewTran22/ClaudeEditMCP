//! The creative plan (company/CREATIVE.md), slices K0 and K1: new types and commands, projects that were
//! saved before them, and the numbers of crop and split screen. "The cropped part fills its box."

mod common;

use common::*;
use editor_core::apply::By;
use editor_core::change::{compare, play, reversed};
use editor_core::check::{WarningKind, check};
use editor_core::layers::{Layer, LayerKey, Paint, layer_under, layers_at, layers_at_in};
use editor_core::*;

const R: f32 = 16.0 / 9.0;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

/// Every change can be undone and done again, and gives the same project.
fn undoes(before: &Project, after: &Project) {
    let changes = compare(before, after);
    assert!(!changes.is_empty(), "nothing changed");
    // The counter of names belongs to the step, not to the changes.
    let mut back = after.clone();
    play(&mut back, &reversed(&changes));
    back.next_id = before.next_id;
    assert_eq!(&back, before, "undo");
    let mut forward = before.clone();
    play(&mut forward, &changes);
    forward.next_id = after.next_id;
    assert_eq!(&forward, after, "redo");
}

fn show(project: &Project, library: &Library, frame: i64) -> Vec<Layer> {
    let t = &project.timelines[0];
    let layout = lay_out(t);
    layers_at_in(project, Some(library), t, &layout, &[], Frames(frame))
}

fn put(
    project: &mut Project,
    library: &Library,
    lane: LaneKind,
    what: What,
    from: i64,
    length: i64,
    inside: Option<(ItemId, u8)>,
) -> Result<ItemId, Refused> {
    let item = Item {
        id: ItemId(0),
        lane,
        row: 0,
        start: Anchor::Timeline(Frames(from)),
        end: End::After(Frames(length)),
        what,
        by_hand: vec![],
        inside,
    };
    apply(
        project,
        library,
        By::PERSON,
        &Command::AddItem {
            timeline: TimelineId(1),
            item,
        },
    )
    .map(|made| made.items[0])
}

fn split(cells: Vec<Cell>, enter: SplitMove, leave: SplitMove, fade: i64) -> What {
    What::Split {
        layout: SplitLayout::LeftRight,
        cells,
        gap: 0.02,
        background: "#101010".into(),
        enter,
        leave,
        length_in: Frames(fade),
        length_out: Frames(fade),
    }
}

fn face_cam() -> Crop {
    Crop {
        left: 0.0,
        top: 0.0,
        right: 0.73,
        bottom: 0.64,
    }
}

fn left_right() -> Vec<Cell> {
    let mut cells = SplitLayout::LeftRight.starting_cells(0.02);
    cells[0].crop = face_cam();
    cells
}

fn character(project: &mut Project, library: &Library) -> FigureId {
    let figure = Figure::built_in("blob", None).unwrap();
    run(project, library, By::CLAUDE, Command::AddFigure { figure });
    project.figures.last().unwrap().id
}

fn place_at(x: f32, y: f32, width: f32) -> Place {
    Place {
        x,
        y,
        width,
        ..Place::default()
    }
}

fn character_what(figure: FigureId) -> What {
    What::Character {
        figure,
        place: place_at(0.5, 0.6, 0.5),
        flip: false,
        face: Expression::Scared,
        faces: vec![],
        moves: vec![],
        path: vec![],
        say: None,
        enter: Motion::default(),
        leave: Motion::default(),
    }
}

/// A picture is as wide as it is tall on screen: width * ratio / height is the aspect of what it shows.
fn no_stretch(l: &Layer, aspect: f32) {
    assert!(
        close(l.width * R / l.height, aspect),
        "stretched: {} x {} for aspect {aspect}",
        l.width,
        l.height
    );
}

fn the(layers: &[Layer], key: LayerKey) -> &Layer {
    layers
        .iter()
        .find(|l| l.key == key)
        .unwrap_or_else(|| panic!("no layer {key:?}"))
}

fn plain_picture(media: MediaId, place: Place, crop: Crop) -> What {
    What::Picture {
        media,
        from: Ticks::ZERO,
        place,
        crop,
        volume: 0,
        enter: Motion::default(),
        leave: Motion::default(),
        moves: vec![],
        path: vec![],
        face: None,
    }
}

// ---- Old projects still open ----

fn everything_project() -> Project {
    let (mut project, media) = with_stream(60.0, 1080);
    let library = Library::default();
    let clip = project.timelines[0].main[0].id;
    let anchor = Anchor::Moment {
        clip,
        at: seconds(2.0),
    };
    let crop = Crop {
        left: 0.1,
        ..Crop::default()
    };
    let things = [
        (
            LaneKind::Text,
            What::Text {
                text: "Wait for it".into(),
                look: TextLook::default(),
                place: Place::default(),
                enter: Motion::default(),
                leave: Motion::default(),
            },
        ),
        (
            LaneKind::Overlay,
            plain_picture(media, Place::default(), crop),
        ),
        (
            LaneKind::Effects,
            What::Zoom {
                amount: 1.4,
                x: 0.5,
                y: 0.5,
                arrive: Frames(10),
                leave: Frames(10),
                ease: Ease::Soft,
            },
        ),
    ];
    for (lane, what) in things {
        let item = Item {
            id: ItemId(0),
            lane,
            row: 0,
            start: anchor,
            end: End::After(Frames(60)),
            what,
            by_hand: vec![],
            inside: None,
        };
        run(
            &mut project,
            &library,
            By::PERSON,
            Command::AddItem {
                timeline: TimelineId(1),
                item,
            },
        );
    }
    project
}

/// The names this plan added, taken out of a saved project: what a file from before it looks like.
fn as_saved_before(value: &mut serde_json::Value) {
    use serde_json::Value;
    match value {
        Value::Object(map) => {
            if map.contains_key("framing") {
                map.remove("crop");
            }
            if map.contains_key("what") && map.contains_key("by_hand") {
                map.remove("inside");
            }
            if map.contains_key("shape_chosen") {
                map.remove("story");
            }
            if map.contains_key("next_id") {
                map.remove("figures");
            }
            if let Some(Value::Object(picture)) = map.get_mut("Picture") {
                for name in ["moves", "path", "face"] {
                    picture.remove(name);
                }
            }
            map.values_mut().for_each(as_saved_before);
        }
        Value::Array(list) => list.iter_mut().for_each(as_saved_before),
        _ => {}
    }
}

/// Run with `--ignored` to write the file again from today's types.
#[test]
#[ignore]
fn make_the_old_project_file() {
    let mut json = serde_json::to_value(everything_project()).unwrap();
    as_saved_before(&mut json);
    let text = serde_json::to_string_pretty(&json).unwrap();
    std::fs::write("tests/old_project.json", text).unwrap();
}

#[test]
fn a_project_saved_before_the_creative_types_still_opens_with_nothing_cut() {
    let saved = include_str!("old_project.json");
    for name in ["\"figures\"", "\"story\"", "\"inside\"", "\"moves\""] {
        assert!(!saved.contains(name), "the file must be old: {name}");
    }
    let project: Project = serde_json::from_str(saved).expect("an old project opens");
    let t = &project.timelines[0];
    assert!(project.figures.is_empty());
    assert!(t.story.is_none());
    assert!(t.main.iter().all(|c| c.crop.is_none()));
    assert_eq!(t.items.len(), 3);
    assert!(t.items.iter().all(|i| i.inside.is_none()));
    let picture = t
        .items
        .iter()
        .find(|i| matches!(i.what, What::Picture { .. }))
        .unwrap();
    let What::Picture {
        crop, moves, face, ..
    } = &picture.what
    else {
        unreachable!()
    };
    assert_eq!(crop.left, 0.1, "the crop it had is kept");
    assert!(moves.is_empty() && face.is_none());
    // And it is the same project as one made today.
    assert_eq!(project, everything_project());
}

#[test]
fn a_new_project_with_everything_saves_and_reads_back() {
    let (mut project, _) = with_stream(30.0, 1080);
    let library = Library::default();
    let figure = character(&mut project, &library);
    let host = put(
        &mut project,
        &library,
        LaneKind::Effects,
        split(left_right(), SplitMove::Slide, SplitMove::Fade, 8),
        30,
        90,
        None,
    )
    .unwrap();
    put(
        &mut project,
        &library,
        LaneKind::Overlay,
        character_what(figure),
        30,
        90,
        Some((host, 1)),
    )
    .unwrap();
    let json = serde_json::to_string(&project).unwrap();
    assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), project);
}

// ---- Crop of the main clip ----

#[test]
fn a_crop_is_refused_when_it_hides_too_much_or_is_not_a_number() {
    let (mut project, _) = with_stream(30.0, 1080);
    let clip = project.timelines[0].main[0].id;
    let library = Library::default();
    let none = Crop::default();
    for crop in [
        Crop { left: -0.1, ..none },
        Crop {
            left: 0.6,
            right: 0.6,
            ..none
        },
        Crop { top: 0.99, ..none },
        Crop { right: 1.0, ..none },
        Crop {
            left: f32::NAN,
            ..none
        },
    ] {
        let to = ClipChange {
            crop: Some(crop),
            ..ClipChange::default()
        };
        let error = apply(
            &mut project,
            &library,
            By::PERSON,
            &Command::ChangeClips {
                clips: vec![clip],
                to,
            },
        )
        .unwrap_err();
        assert_eq!(error.code, "bad_crop", "{crop:?}");
    }
}

#[test]
fn a_crop_is_set_undone_and_taken_away_by_the_person() {
    let (project, _) = with_stream(30.0, 1080);
    let clip = project.timelines[0].main[0].id;
    let library = Library::default();
    let set = |p: &mut Project, crop| {
        run(
            p,
            &library,
            By::PERSON,
            Command::ChangeClips {
                clips: vec![clip],
                to: ClipChange {
                    crop: Some(crop),
                    ..ClipChange::default()
                },
            },
        )
    };
    let mut cropped = project.clone();
    set(&mut cropped, face_cam());
    assert_eq!(cropped.timelines[0].main[0].crop, face_cam());
    undoes(&project, &cropped);
    let mut reset = cropped.clone();
    set(&mut reset, Crop::default());
    assert!(
        reset.timelines[0].main[0].crop.is_none(),
        "Reset takes it away"
    );
    undoes(&cropped, &reset);
}

#[test]
fn the_cropped_part_fills_the_frame_and_is_never_stretched() {
    let (mut project, _) = with_stream(30.0, 1080);
    let library = Library::default();
    let clip = project.timelines[0].main[0].id;
    // The left half of a 16:9 picture is 8:9, a tall part, in a wide frame.
    let half = Crop {
        right: 0.5,
        ..Crop::default()
    };
    let change = |crop, fit| Command::ChangeClips {
        clips: vec![clip],
        to: ClipChange {
            crop,
            fit,
            ..ClipChange::default()
        },
    };
    run(&mut project, &library, By::PERSON, change(Some(half), None));
    let layers = show(&project, &library, 5);
    let l = the(&layers, LayerKey::Clip(clip));
    assert_eq!(l.crop, half);
    // Fill: as wide as the frame, so twice as tall; the top and bottom go beyond it.
    assert!(
        close(l.width, 1.0) && close(l.height, 2.0),
        "{} x {}",
        l.width,
        l.height
    );
    no_stretch(l, 960.0 / 1080.0);
    assert!(l.window.is_none());

    // Whole: the part shown entire (half as wide as the frame is tall), a blurred copy behind.
    run(
        &mut project,
        &library,
        By::PERSON,
        change(None, Some(Fit::Whole)),
    );
    let layers = show(&project, &library, 5);
    let l = the(&layers, LayerKey::Clip(clip));
    assert!(
        close(l.width, 0.5) && close(l.height, 1.0),
        "{} x {}",
        l.width,
        l.height
    );
    no_stretch(l, 960.0 / 1080.0);
    let behind = the(&layers, LayerKey::Behind(clip));
    assert_eq!(behind.crop, half);
    assert!(behind.blur > 0.0 && behind.width >= 1.0 && behind.height >= 1.0);
}

#[test]
fn a_crop_of_the_same_shape_as_the_frame_changes_only_what_is_shown() {
    let (mut project, _) = with_stream(30.0, 1080);
    let library = Library::default();
    let clip = project.timelines[0].main[0].id;
    let corner = Crop {
        right: 0.5,
        bottom: 0.5,
        ..Crop::default()
    };
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::ChangeClips {
            clips: vec![clip],
            to: ClipChange {
                crop: Some(corner),
                ..ClipChange::default()
            },
        },
    );
    let layers = show(&project, &library, 0);
    let l = the(&layers, LayerKey::Clip(clip));
    assert!(close(l.width, 1.0) && close(l.height, 1.0));
    assert_eq!(l.crop, corner);
}

#[test]
fn a_cropped_picture_on_top_keeps_the_shape_of_what_it_shows() {
    let (mut project, media) = with_stream(30.0, 1080);
    let library = Library::default();
    let crop = Crop {
        left: 0.25,
        right: 0.25,
        ..Crop::default()
    };
    let what = plain_picture(media, place_at(0.8, 0.25, 0.4), crop);
    let id = put(&mut project, &library, LaneKind::Overlay, what, 0, 60, None).unwrap();
    let layers = show(&project, &library, 10);
    let l = the(&layers, LayerKey::Item(id));
    // Half the width of a 16:9 picture: 8:9.
    no_stretch(l, 960.0 / 1080.0);
    assert!(close(l.width, 0.4) && close(l.height, 0.4 * R / (960.0 / 1080.0)));
    assert_eq!(l.crop, crop);
}

// ---- Split screen: the boxes ----

#[test]
fn layouts_give_boxes_inside_the_frame_that_do_not_overlap_and_keep_the_gap() {
    let layouts = [
        SplitLayout::LeftRight,
        SplitLayout::TopBottom,
        SplitLayout::Thirds,
        SplitLayout::Free,
    ];
    for layout in layouts {
        let boxes = layout.boxes(0.02);
        assert!(boxes.iter().all(|b| b.is_in_frame()), "{layout:?}");
        for pair in boxes.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let gap = (b.x - a.right()).max(b.y - a.bottom());
            assert!(close(gap, 0.02), "{layout:?} gap {gap}");
        }
    }
    let lr = SplitLayout::LeftRight.boxes(0.02);
    assert!(close(lr[0].width, 0.49) && close(lr[1].x, 0.51) && close(lr[1].right(), 1.0));
    let thirds = SplitLayout::Thirds.boxes(0.03);
    assert_eq!(thirds.len(), 3);
    assert!(close(thirds[2].right(), 1.0));
    for corner in [
        Corner::TopLeft,
        Corner::TopRight,
        Corner::BottomLeft,
        Corner::BottomRight,
    ] {
        let pip = SplitLayout::PictureInPicture { corner }.boxes(0.0);
        assert_eq!(pip[0], Rect::FULL);
        assert!(pip[1].is_in_frame() && close(pip[1].width, pip[1].height));
    }
}

#[test]
fn a_split_with_a_cell_outside_the_frame_or_no_cells_is_refused() {
    let (mut project, _) = with_stream(30.0, 1080);
    let library = Library::default();
    let mut outside = left_right();
    outside[1].box_ = Rect::new(0.6, 0.0, 0.6, 1.0);
    for cells in [outside, vec![]] {
        let what = split(cells, SplitMove::Cut, SplitMove::Cut, 0);
        let error = put(&mut project, &library, LaneKind::Effects, what, 0, 60, None).unwrap_err();
        assert!(
            ["cell_outside", "bad_cells"].contains(&error.code.as_str()),
            "{error}"
        );
    }
    let mut bad_crop = left_right();
    bad_crop[0].crop.left = 1.5;
    let what = split(bad_crop, SplitMove::Cut, SplitMove::Cut, 0);
    let error = put(&mut project, &library, LaneKind::Effects, what, 0, 60, None).unwrap_err();
    assert_eq!(error.code, "bad_crop");
}

// ---- Split screen: what is drawn ----

fn settled_split() -> (Project, Library, ItemId, ClipId) {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let clip = project.timelines[0].main[0].id;
    let id = put(
        &mut project,
        &library,
        LaneKind::Effects,
        split(left_right(), SplitMove::Slide, SplitMove::Slide, 10),
        30,
        90,
        None,
    )
    .unwrap();
    (project, library, id, clip)
}

#[test]
fn a_cell_shows_its_crop_filling_the_cell_and_cut_by_it() {
    let (project, library, id, _) = settled_split();
    let layers = show(&project, &library, 70);
    // The face cam: 0.27 x 0.36 of the picture, 4:3, in a cell 0.49 wide and full height.
    let cell = the(&layers, LayerKey::Cell(id, 0));
    let aspect = (1920.0 * 0.27) / (1080.0 * 0.36);
    no_stretch(cell, aspect);
    assert_eq!(cell.window, Some(Rect::new(0.0, 0.0, 0.49, 1.0)));
    assert!(
        close(cell.height, 1.0) && close(cell.width, aspect / R),
        "{} x {}",
        cell.width,
        cell.height
    );
    assert!(close(cell.x, 0.245) && close(cell.y, 0.5));
    assert_eq!(cell.crop, face_cam());
    // It covers its whole window: the shown part fills the box.
    let w = cell.window.unwrap();
    assert!(cell.x - cell.width / 2.0 <= w.x + 1e-4);
    assert!(cell.x + cell.width / 2.0 >= w.right() - 1e-4);
    assert!(cell.y - cell.height / 2.0 <= w.y + 1e-4);
    assert!(cell.y + cell.height / 2.0 >= w.bottom() - 1e-4);
    // The plain panel next to it.
    let panel = the(&layers, LayerKey::Cell(id, 1));
    assert!(matches!(&panel.paint, Paint::Colour { colour } if colour == "#1d1b2e"));
    assert_eq!(panel.window, Some(Rect::new(0.51, 0.0, 0.49, 1.0)));
    assert!(close(panel.x, 0.755) && close(panel.width, 0.49));
    // The main picture is no longer drawn full frame, and the background is behind the cells.
    assert!(!layers.iter().any(|l| matches!(l.key, LayerKey::Clip(_))));
    assert!(matches!(layers[0].key, LayerKey::Item(i) if i == id));
}

#[test]
fn every_cell_of_every_layout_is_filled_and_none_is_stretched() {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let corner = SplitLayout::PictureInPicture {
        corner: Corner::BottomRight,
    };
    for (layout, fit) in [
        (SplitLayout::LeftRight, Fit::Fill),
        (SplitLayout::TopBottom, Fit::Fill),
        (SplitLayout::Thirds, Fit::Fill),
        (corner, Fit::Fill),
        (SplitLayout::LeftRight, Fit::Whole),
        (SplitLayout::TopBottom, Fit::Whole),
        (SplitLayout::Thirds, Fit::Whole),
    ] {
        let mut cells = layout.starting_cells(0.02);
        for cell in &mut cells {
            cell.source = CellSource::Main;
            cell.fit = fit;
        }
        cells[0].crop = face_cam();
        let what = split(cells.clone(), SplitMove::Cut, SplitMove::Cut, 0);
        let id = put(&mut project, &library, LaneKind::Effects, what, 0, 60, None).unwrap();
        let layers = show(&project, &library, 20);
        for (n, cell) in cells.iter().enumerate() {
            let l = the(&layers, LayerKey::Cell(id, n as u8));
            no_stretch(l, cell.crop.aspect(1920, 1080));
            let w = l.window.unwrap();
            assert_eq!(w, cell.box_);
            let (left, right) = (l.x - l.width / 2.0, l.x + l.width / 2.0);
            let (top, bottom) = (l.y - l.height / 2.0, l.y + l.height / 2.0);
            if fit == Fit::Fill {
                assert!(
                    left <= w.x + 1e-4 && right >= w.right() - 1e-4,
                    "{layout:?} {n}"
                );
                assert!(
                    top <= w.y + 1e-4 && bottom >= w.bottom() - 1e-4,
                    "{layout:?} {n}"
                );
            } else {
                assert!(
                    left >= w.x - 1e-4 && right <= w.right() + 1e-4,
                    "{layout:?} {n}"
                );
                assert!(
                    top >= w.y - 1e-4 && bottom <= w.bottom() + 1e-4,
                    "{layout:?} {n}"
                );
                // Whole: either the width or the height of the box is used up.
                assert!(close(right - left, w.width) || close(bottom - top, w.height));
            }
        }
        run(
            &mut project,
            &library,
            By::PERSON,
            Command::RemoveItems { items: vec![id] },
        );
    }
}

#[test]
fn a_cell_of_another_file_runs_on_its_own_clock_from_the_start_of_the_split() {
    let (mut project, first) = with_stream(60.0, 1080);
    let library = Library::default();
    let other = apply(
        &mut project,
        &library,
        By::PERSON,
        &Command::AddMedia {
            media: video("game.mp4", 100.0, 720),
        },
    )
    .unwrap()
    .media[0];
    assert_ne!(other, first);
    let mut cells = SplitLayout::LeftRight.starting_cells(0.0);
    cells[1].source = CellSource::Media {
        media: other,
        from: seconds(10.0),
    };
    let what = split(cells, SplitMove::Cut, SplitMove::Cut, 0);
    let id = put(
        &mut project,
        &library,
        LaneKind::Effects,
        what,
        60,
        120,
        None,
    )
    .unwrap();
    let at = |frame: i64| match &the(&show(&project, &library, frame), LayerKey::Cell(id, 1)).paint
    {
        Paint::Video { media, at, .. } => (*media, *at),
        other => panic!("{other:?}"),
    };
    assert_eq!(at(60), (other, seconds(10.0)));
    assert_eq!(at(90), (other, seconds(11.0)));
    // A cell whose file is not in the list is refused.
    let mut gone = SplitLayout::LeftRight.starting_cells(0.0);
    gone[1].source = CellSource::Media {
        media: MediaId(99),
        from: Ticks::ZERO,
    };
    let what = split(gone, SplitMove::Cut, SplitMove::Cut, 0);
    let error = put(&mut project, &library, LaneKind::Effects, what, 0, 30, None).unwrap_err();
    assert_eq!(error.code, "no_such_media");
}

#[test]
fn a_split_over_cuts_shows_each_clips_own_footage() {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let clip = project.timelines[0].main[0].id;
    // Two cuts leave three pieces: 0-10, 20-30, 40-60 of the footage.
    for (from, to) in [(10.0, 20.0), (30.0, 40.0)] {
        let clip = project.timelines[0]
            .main
            .iter()
            .find(|c| {
                c.is_live() && c.start <= seconds(from) && seconds(from) < c.end(Rate::THIRTY)
            })
            .map_or(clip, |c| c.id);
        run(
            &mut project,
            &library,
            By::PERSON,
            Command::Cut {
                clip,
                spans: vec![span(from, to)],
                why: String::new(),
            },
        );
    }
    let mut cells = SplitLayout::LeftRight.starting_cells(0.0);
    cells[1].source = CellSource::Main;
    let what = split(cells, SplitMove::Cut, SplitMove::Cut, 0);
    let id = put(
        &mut project,
        &library,
        LaneKind::Effects,
        what,
        0,
        900,
        None,
    )
    .unwrap();
    let footage =
        |frame: i64| match &the(&show(&project, &library, frame), LayerKey::Cell(id, 0)).paint {
            Paint::Video { at, .. } => at.seconds(),
            other => panic!("{other:?}"),
        };
    assert!((footage(150) - 5.0).abs() < 1e-3);
    assert!((footage(299) - 10.0).abs() < 0.05, "end of the first piece");
    assert!(
        (footage(300) - 20.0).abs() < 1e-3,
        "the second piece starts at 20 s"
    );
    assert!((footage(450) - 25.0).abs() < 1e-3);
    assert!((footage(600) - 40.0).abs() < 1e-3);
    assert!((footage(750) - 45.0).abs() < 1e-3);
}

// ---- Split screen: coming and going ----

#[test]
fn a_slide_squeezes_the_main_picture_from_full_frame_and_slides_the_others_in() {
    let (project, library, id, _) = settled_split();
    // First frame of the way in: it looks like no split. The panel is out of the frame, right of it.
    let first = show(&project, &library, 30);
    let main = the(&first, LayerKey::Cell(id, 0));
    assert_eq!(main.window, Some(Rect::FULL));
    assert_eq!(main.crop, Crop::default(), "the clip's own crop, none here");
    assert!(close(main.width, 1.0) && close(main.height, 1.0));
    let panel = the(&first, LayerKey::Cell(id, 1));
    assert!(close(panel.window.unwrap().x, 1.0), "off to the right");
    // Half way: between the two, and the crop on its way.
    let mid = show(&project, &library, 35);
    let w = the(&mid, LayerKey::Cell(id, 0)).window.unwrap();
    assert!(w.width < 1.0 && w.width > 0.49, "{w:?}");
    let c = the(&mid, LayerKey::Cell(id, 0)).crop;
    assert!(c.right > 0.0 && c.right < 0.73);
    // The last frame of the way in is exactly the settled split.
    let settled = show(&project, &library, 40);
    let left = the(&settled, LayerKey::Cell(id, 0));
    assert_eq!(left.window, Some(Rect::new(0.0, 0.0, 0.49, 1.0)));
    assert_eq!(left.crop, face_cam());
    let right = the(&settled, LayerKey::Cell(id, 1));
    assert_eq!(right.window, Some(Rect::new(0.51, 0.0, 0.49, 1.0)));
    // And the last frame of the way out is exactly the first of the way in.
    let last = show(&project, &library, 119);
    assert_eq!(the(&last, LayerKey::Cell(id, 0)).window, Some(Rect::FULL));
    assert!(close(
        the(&last, LayerKey::Cell(id, 1)).window.unwrap().x,
        1.0
    ));
    // Everything in between never stretches.
    for frame in 30..120 {
        let layers = show(&project, &library, frame);
        let l = the(&layers, LayerKey::Cell(id, 0));
        no_stretch(l, l.crop.aspect(1920, 1080));
    }
    // After it the plain picture is back.
    let after = show(&project, &library, 120);
    assert!(after.iter().any(|l| matches!(l.key, LayerKey::Clip(_))));
    assert!(!after.iter().any(|l| matches!(l.key, LayerKey::Cell(..))));
}

#[test]
fn a_fade_keeps_the_full_picture_behind_until_the_cells_are_in() {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let what = split(left_right(), SplitMove::Fade, SplitMove::Fade, 10);
    let id = put(
        &mut project,
        &library,
        LaneKind::Effects,
        what,
        30,
        60,
        None,
    )
    .unwrap();
    let first = show(&project, &library, 30);
    assert!(
        first.iter().any(|l| matches!(l.key, LayerKey::Clip(_))),
        "full picture behind"
    );
    assert_eq!(the(&first, LayerKey::Cell(id, 0)).opacity, 0.0);
    let mid = show(&project, &library, 35);
    let o = the(&mid, LayerKey::Cell(id, 1)).opacity;
    assert!(o > 0.0 && o < 1.0);
    let settled = show(&project, &library, 40);
    assert!(!settled.iter().any(|l| matches!(l.key, LayerKey::Clip(_))));
    assert_eq!(the(&settled, LayerKey::Cell(id, 0)).opacity, 1.0);
}

#[test]
fn a_grow_makes_the_small_picture_come_out_of_its_corner() {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let corner = SplitLayout::PictureInPicture {
        corner: Corner::BottomRight,
    };
    let mut cells = corner.starting_cells(0.0);
    cells[1].source = CellSource::Main;
    let small = cells[1].box_;
    let what = What::Split {
        layout: corner,
        cells,
        gap: 0.0,
        background: "#000000".into(),
        enter: SplitMove::Grow,
        leave: SplitMove::Grow,
        length_in: Frames(12),
        length_out: Frames(12),
    };
    let id = put(
        &mut project,
        &library,
        LaneKind::Effects,
        what,
        30,
        60,
        None,
    )
    .unwrap();
    // At the start it is a point at its corner: nothing to see, so it is not drawn at all.
    let first = show(&project, &library, 30);
    assert!(!first.iter().any(|l| l.key == LayerKey::Cell(id, 1)));
    let mid = show(&project, &library, 36);
    let w = the(&mid, LayerKey::Cell(id, 1)).window.unwrap();
    assert!(w.width > 0.0 && w.width < small.width);
    assert!(
        close(w.right(), small.right()) && close(w.bottom(), small.bottom()),
        "grows from the corner"
    );
    let done = show(&project, &library, 42);
    assert_eq!(the(&done, LayerKey::Cell(id, 1)).window, Some(small));
    // The big picture keeps the whole frame all the way.
    assert_eq!(the(&done, LayerKey::Cell(id, 0)).window, Some(Rect::FULL));
}

#[test]
fn a_cut_has_no_in_between() {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let what = split(left_right(), SplitMove::Cut, SplitMove::Cut, 20);
    let id = put(
        &mut project,
        &library,
        LaneKind::Effects,
        what,
        30,
        60,
        None,
    )
    .unwrap();
    for frame in [30, 31, 60, 89] {
        let layers = show(&project, &library, frame);
        let w = the(&layers, LayerKey::Cell(id, 1)).window;
        assert_eq!(w, Some(Rect::new(0.51, 0.0, 0.49, 1.0)));
    }
}

#[test]
fn a_zoom_over_a_split_zooms_the_whole_split_windows_too() {
    let (mut project, library, id, _) = settled_split();
    let zoom = What::Zoom {
        amount: 2.0,
        x: 0.25,
        y: 0.5,
        arrive: Frames::ZERO,
        leave: Frames::ZERO,
        ease: Ease::Straight,
    };
    put(
        &mut project,
        &library,
        LaneKind::Effects,
        zoom,
        50,
        30,
        None,
    )
    .unwrap();
    let layers = show(&project, &library, 60);
    let w = the(&layers, LayerKey::Cell(id, 0)).window.unwrap();
    // The left cell (0 to 0.49 across) doubled around the point 0.25.
    assert!(
        close(w.x, 0.5 + (0.0 - 0.25) * 2.0) && close(w.width, 0.98),
        "{w:?}"
    );
}

// ---- Things inside a cell ----

#[test]
fn a_thing_inside_a_cell_is_placed_in_the_cell_and_cut_by_it() {
    let (mut project, library, id, _) = settled_split();
    let figure = character(&mut project, &library);
    let what = character_what(figure);
    let inside = put(
        &mut project,
        &library,
        LaneKind::Overlay,
        what,
        30,
        90,
        Some((id, 1)),
    )
    .unwrap();
    let layers = show(&project, &library, 70);
    let l = the(&layers, LayerKey::Item(inside));
    // Its place (0.5, 0.6, 0.5 wide) counted inside the cell that starts at 0.51 and is 0.49 wide.
    assert!(close(l.x, 0.51 + 0.5 * 0.49), "{}", l.x);
    assert!(close(l.y, 0.6), "{}", l.y);
    assert!(close(l.width, 0.5 * 0.49), "{}", l.width);
    assert!(close(l.height, l.width * R), "still square on screen");
    assert_eq!(l.window, Some(Rect::new(0.51, 0.0, 0.49, 1.0)));
    // It is drawn after the cells.
    let at = |key| layers.iter().position(|l| l.key == key).unwrap();
    assert!(at(LayerKey::Item(inside)) > at(LayerKey::Cell(id, 1)));
    // Where the split is not showing, the thing is not either.
    let outside = show(&project, &library, 125);
    assert!(!outside.iter().any(|l| l.key == LayerKey::Item(inside)));
    // A click in the picture finds it.
    let hit = layer_under(&layers, l.x, l.y).unwrap();
    assert_eq!(layers[hit].key, LayerKey::Item(inside));
    // A click in the other cell finds that cell, never the thing.
    let hit = layer_under(&layers, 0.2, 0.5).unwrap();
    assert_eq!(layers[hit].key, LayerKey::Cell(id, 0));
}

#[test]
fn a_thing_must_name_a_real_cell_of_a_real_split() {
    let (mut project, library, id, _) = settled_split();
    let figure = character(&mut project, &library);
    let try_inside = |project: &mut Project, inside| {
        let what = character_what(figure);
        put(
            project,
            &library,
            LaneKind::Overlay,
            what,
            30,
            60,
            Some(inside),
        )
    };
    assert_eq!(
        try_inside(&mut project, (id, 7)).unwrap_err().code,
        "no_such_cell"
    );
    assert_eq!(
        try_inside(&mut project, (ItemId(999), 0)).unwrap_err().code,
        "no_such_split"
    );
    // Not a split.
    let text = What::Text {
        text: "x".into(),
        look: TextLook::default(),
        place: Place::default(),
        enter: Motion::default(),
        leave: Motion::default(),
    };
    let text = put(&mut project, &library, LaneKind::Text, text, 0, 30, None).unwrap();
    assert_eq!(
        try_inside(&mut project, (text, 0)).unwrap_err().code,
        "no_such_split"
    );
    // A zoom cannot sit in a cell.
    let zoom = What::Zoom {
        amount: 1.2,
        x: 0.5,
        y: 0.5,
        arrive: Frames(1),
        leave: Frames(1),
        ease: Ease::Soft,
    };
    let error = put(
        &mut project,
        &library,
        LaneKind::Effects,
        zoom,
        0,
        30,
        Some((id, 0)),
    )
    .unwrap_err();
    assert_eq!(error.code, "not_inside");
}

#[test]
fn deleting_a_split_puts_what_was_inside_back_on_the_full_frame_and_says_so() {
    let (mut project, library, id, _) = settled_split();
    let figure = character(&mut project, &library);
    let what = character_what(figure);
    let inside = put(
        &mut project,
        &library,
        LaneKind::Overlay,
        what,
        30,
        90,
        Some((id, 1)),
    )
    .unwrap();
    let before_layers = show(&project, &library, 70);
    let spot = the(&before_layers, LayerKey::Item(inside)).clone();
    let before = project.clone();
    let made = run(
        &mut project,
        &library,
        By::PERSON,
        Command::RemoveItems { items: vec![id] },
    );
    assert!(
        made.notes
            .iter()
            .any(|n| n.contains("went back to the full frame")),
        "{:?}",
        made.notes
    );
    let t = &project.timelines[0];
    assert!(t.item(id).is_none());
    assert_eq!(t.item(inside).unwrap().inside, None);
    let after = show(&project, &library, 70);
    let now = the(&after, LayerKey::Item(inside));
    // It stays where it was on screen.
    assert!(close(now.x, spot.x) && close(now.y, spot.y) && close(now.width, spot.width));
    assert!(now.window.is_none());
    undoes(&before, &project);
}

#[test]
fn a_copied_edit_keeps_things_inside_its_own_copy_of_the_split() {
    let (mut project, library, id, _) = settled_split();
    let figure = character(&mut project, &library);
    let what = character_what(figure);
    put(
        &mut project,
        &library,
        LaneKind::Overlay,
        what,
        30,
        90,
        Some((id, 1)),
    )
    .unwrap();
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::CopyTimeline {
            timeline: TimelineId(1),
            name: "Copy".into(),
        },
    );
    let copy = &project.timelines[1];
    let host = copy
        .items
        .iter()
        .find(|i| matches!(i.what, What::Split { .. }))
        .unwrap()
        .id;
    let inner = copy.items.iter().find(|i| i.inside.is_some()).unwrap();
    assert_eq!(inner.inside, Some((host, 1)));
    assert_ne!(host, id);
}

// ---- Characters ----

#[test]
fn the_four_built_in_characters_are_valid_and_get_numbered_names() {
    let (mut project, _) = with_stream(10.0, 1080);
    let library = Library::default();
    for like in figure::BUILT_IN {
        let mut figure = Figure::built_in(like, Some("#abcdef")).unwrap();
        figure.name = format!("{like} one");
        run(
            &mut project,
            &library,
            By::CLAUDE,
            Command::AddFigure { figure },
        );
    }
    assert_eq!(project.figures.len(), 4);
    let ids: Vec<u32> = project.figures.iter().map(|f| f.id.0).collect();
    assert!(ids.windows(2).all(|w| w[0] < w[1]) && ids[0] > 0);
    assert!(Figure::built_in("some other company's mascot", None).is_none());
}

#[test]
fn a_character_is_added_changed_and_removed_with_undo_and_a_use_blocks_removal() {
    let (empty, _) = with_stream(30.0, 1080);
    let library = Library::default();
    let mut project = empty.clone();
    let id = character(&mut project, &library);
    undoes(&empty, &project);
    // Change: it is one character everywhere it is used.
    let mut figure = project.figures[0].clone();
    figure.name = "Nervy".into();
    figure.outline = Some("#000000".into());
    let before = project.clone();
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::ChangeFigure { figure },
    );
    assert_eq!(project.figures[0].name, "Nervy");
    undoes(&before, &project);
    // Use, then try to remove.
    let what = character_what(id);
    let uses = put(&mut project, &library, LaneKind::Overlay, what, 0, 60, None).unwrap();
    let error = apply(
        &mut project,
        &library,
        By::PERSON,
        &Command::RemoveFigure {
            figure: id,
            with_uses: false,
        },
    )
    .unwrap_err();
    assert_eq!(error.code, "in_use");
    let used = project.clone();
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::RemoveFigure {
            figure: id,
            with_uses: true,
        },
    );
    assert!(project.figures.is_empty() && project.timelines[0].item(uses).is_none());
    undoes(&used, &project);
    // Unused: removed plainly.
    let mut lonely = empty.clone();
    character(&mut lonely, &library);
    let mut gone = lonely.clone();
    let figure = lonely.figures[0].id;
    run(
        &mut gone,
        &library,
        By::PERSON,
        Command::RemoveFigure {
            figure,
            with_uses: false,
        },
    );
    undoes(&lonely, &gone);
}

#[test]
fn a_character_needs_a_real_figure_and_sane_numbers() {
    let (mut project, _) = with_stream(30.0, 1080);
    let library = Library::default();
    let what = character_what(FigureId(77));
    let error = put(&mut project, &library, LaneKind::Overlay, what, 0, 30, None).unwrap_err();
    assert_eq!(error.code, "no_such_figure");
    let figure = character(&mut project, &library);
    let mut what = character_what(figure);
    if let What::Character { moves, .. } = &mut what {
        moves.push(Move {
            kind: MoveKind::Shake,
            from: Anchor::Timeline(Frames(0)),
            until: None,
            strength: 9.0,
            speed: 1.0,
            angle: 0.0,
        });
    }
    let error = put(&mut project, &library, LaneKind::Overlay, what, 0, 30, None).unwrap_err();
    assert_eq!(error.code, "bad_strength");
    let mut what = character_what(figure);
    if let What::Character { path, .. } = &mut what {
        let key = |at, x| Key {
            at: Frames(at),
            x,
            y: 0.5,
            size: 0.3,
            turn: 0.0,
        };
        path.push(key(10, 0.1));
        path.push(key(5, 0.9));
    }
    let error = put(&mut project, &library, LaneKind::Overlay, what, 0, 30, None).unwrap_err();
    assert_eq!(error.code, "bad_path");
    // A character on the wrong lane.
    let what = character_what(figure);
    let error = put(&mut project, &library, LaneKind::Text, what, 0, 30, None).unwrap_err();
    assert_eq!(error.code, "wrong_lane");
    // A figure with a number that is not one.
    let mut bad = Figure::built_in("bot", None).unwrap();
    bad.parts.push(FigurePart {
        shape: FigureShape::Ellipse {
            x: f32::NAN,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        },
        fill: None,
        line: None,
        width: 0.1,
        tag: PartTag::Other,
    });
    let error = apply(
        &mut project,
        &library,
        By::CLAUDE,
        &Command::AddFigure { figure: bad },
    )
    .unwrap_err();
    assert_eq!(error.code, "bad_part");
}

#[test]
fn a_character_is_a_layer_with_its_face_that_changes_on_its_words() {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let figure = character(&mut project, &library);
    let mut what = character_what(figure);
    if let What::Character {
        faces, say, path, ..
    } = &mut what
    {
        faces.push((Anchor::Timeline(Frames(50)), Expression::Dead));
        *say = Some(Bubble {
            text: "not the database...".into(),
            from: Anchor::Timeline(Frames(35)),
            length: Frames(20),
            kind: BubbleKind::Talk,
        });
        let key = |at, x| Key {
            at: Frames(at),
            x,
            y: 0.8,
            size: 0.2,
            turn: 0.0,
        };
        path.push(key(0, 0.1));
        path.push(key(60, 0.9));
    }
    let id = put(
        &mut project,
        &library,
        LaneKind::Overlay,
        what,
        30,
        60,
        None,
    )
    .unwrap();
    let pose = |frame: i64| match &the(&show(&project, &library, frame), LayerKey::Item(id)).paint {
        Paint::Figure { figure: f, pose } => {
            assert_eq!(*f, figure);
            pose.clone()
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(pose(31).expression, Expression::Scared);
    assert_eq!(pose(79).expression, Expression::Dead);
    // The path: it starts at its first key, is half way at half the time, ends at its last.
    let x = |frame: i64| the(&show(&project, &library, frame), LayerKey::Item(id)).x;
    assert!(close(x(30), 0.1));
    assert!(close(x(60), 0.5), "half way at half time");
    assert!(close(x(89), 0.9) || x(89) > 0.89);
    // The bubble words show only while it speaks, above the character.
    let words = |frame: i64| {
        show(&project, &library, frame)
            .into_iter()
            .find(|l| l.key == LayerKey::BubbleText(id))
    };
    assert!(words(34).is_none());
    let said = words(40).expect("speaking");
    assert!(matches!(&said.paint, Paint::Text { text, .. } if text == "not the database..."));
    assert!(said.y < the(&show(&project, &library, 40), LayerKey::Item(id)).y);
    assert!(words(60).is_none());
}

#[test]
fn the_same_frame_is_the_same_in_any_order() {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let figure = character(&mut project, &library);
    put(
        &mut project,
        &library,
        LaneKind::Overlay,
        character_what(figure),
        0,
        120,
        None,
    )
    .unwrap();
    let lines = (0..12)
        .map(|i| ChatLine {
            name: "auto".into(),
            colour: None,
            text: format!("line {i}"),
            after: None,
        })
        .collect();
    let what = chat(lines, ChatStyle::Pop, 6);
    put(&mut project, &library, LaneKind::Text, what, 0, 120, None).unwrap();
    let forward: Vec<Vec<Layer>> = (0..120).map(|f| show(&project, &library, f)).collect();
    for f in (0..120).rev() {
        assert_eq!(
            show(&project, &library, f),
            forward[f as usize],
            "frame {f}"
        );
    }
}

#[test]
fn a_prop_is_a_square_layer_on_the_overlay_lane() {
    let (mut project, _) = with_stream(30.0, 1080);
    let library = Library::default();
    let what = What::Prop {
        kind: PropKind::Exclaim,
        place: place_at(0.15, 0.12, 0.1),
        moves: vec![],
        enter: Motion::default(),
        leave: Motion::default(),
    };
    let before = project.clone();
    let id = put(&mut project, &library, LaneKind::Overlay, what, 0, 30, None).unwrap();
    undoes(&before, &project);
    let layers = show(&project, &library, 3);
    let l = the(&layers, LayerKey::Item(id));
    assert!(matches!(
        l.paint,
        Paint::Prop {
            kind: PropKind::Exclaim,
            ..
        }
    ));
    assert!(close(l.height, l.width * R));
    // The person can delete it.
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::RemoveItems { items: vec![id] },
    );
    assert!(project.timelines[0].items.is_empty());
}

// ---- Chat ----

fn chat(lines: Vec<ChatLine>, style: ChatStyle, every: i64) -> What {
    What::Chat {
        lines,
        log: None,
        style,
        place: place_at(0.8, 0.5, 0.3),
        size: 0.04,
        every: Frames(every),
    }
}

fn say(name: &str, text: &str) -> ChatLine {
    ChatLine {
        name: name.into(),
        colour: None,
        text: text.into(),
        after: None,
    }
}

fn lines_of(layers: &[Layer], id: ItemId) -> Vec<&Layer> {
    layers
        .iter()
        .filter(|l| matches!(l.key, LayerKey::Line(i, _) if i == id))
        .collect()
}

#[test]
fn a_rising_chat_shows_at_most_seven_lines_newest_at_the_bottom() {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let lines: Vec<ChatLine> = (0..20)
        .map(|i| say("pixelgoblin", &format!("message {i}")))
        .collect();
    let what = chat(lines, ChatStyle::Rise, 4);
    let id = put(&mut project, &library, LaneKind::Text, what, 0, 200, None).unwrap();
    let layers = show(&project, &library, 40);
    let shown = lines_of(&layers, id);
    assert!(shown.len() <= chat::MOST_SHOWN, "{}", shown.len());
    // The oldest is first (drawn first, highest), the newest last and lowest.
    let ys: Vec<f32> = shown.iter().map(|l| l.y).collect();
    assert!(ys.windows(2).all(|w| w[0] <= w[1] + 1e-5), "{ys:?}");
    let newest = shown.last().unwrap();
    assert!(matches!(
        &newest.paint,
        Paint::Text { text, one_line: true, lead: Some((name, _)), .. }
            if text == "message 10" && name == "pixelgoblin:"
    ));
    // Settled lines are a line height apart.
    let settled = show(&project, &library, 44);
    // (The newest is still coming in; the ones before it have settled, a line height apart.)
    let mut ys: Vec<f32> = lines_of(&settled, id).iter().map(|l| l.y).collect();
    ys.pop();
    for pair in ys.windows(2) {
        assert!(close(pair[1] - pair[0], 0.04 * 1.35), "{ys:?}");
    }
    // Each line is gone after its four seconds.
    assert!(lines_of(&show(&project, &library, 4 * 19 + 30 * 4 + 40), id).is_empty());
}

#[test]
fn a_name_keeps_its_colour_and_auto_names_are_invented_and_all_different() {
    assert_eq!(chat::colour_of("KEKW"), chat::colour_of("kekw"));
    assert!(chat::PALETTE.contains(&chat::colour_of("somebody")));
    let names: std::collections::HashSet<String> = (0..200).map(chat::auto_name).collect();
    assert_eq!(names.len(), 200);
    let (mut project, _) = with_stream(30.0, 1080);
    let library = Library::default();
    let lines = vec![say("auto", "a"), say("auto", "b"), say("auto", "c")];
    let what = chat(lines, ChatStyle::Burst, 2);
    let id = put(&mut project, &library, LaneKind::Text, what, 0, 60, None).unwrap();
    let layers = show(&project, &library, 20);
    let leads: Vec<String> = lines_of(&layers, id)
        .iter()
        .map(|l| match &l.paint {
            Paint::Text {
                lead: Some((name, colour)),
                ..
            } => {
                assert!(colour.starts_with('#'));
                name.clone()
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(leads.len(), 3);
    assert_eq!(
        leads.iter().collect::<std::collections::HashSet<_>>().len(),
        3
    );
    // The same frame gives the same names again.
    assert_eq!(show(&project, &library, 20), layers);
}

#[test]
fn a_long_line_is_cut_with_dots_and_a_pop_chat_puts_lines_at_places_of_their_own() {
    assert_eq!(chat::cut_line("short"), "short");
    let cut = chat::cut_line(&"x".repeat(80));
    assert_eq!(cut.chars().count(), chat::LONGEST_LINE);
    assert!(cut.ends_with("..."));
    let (mut project, _) = with_stream(30.0, 1080);
    let library = Library::default();
    let lines: Vec<ChatLine> = (0..5).map(|i| say("a", &format!("{i}"))).collect();
    let what = chat(lines, ChatStyle::Pop, 2);
    let id = put(&mut project, &library, LaneKind::Text, what, 0, 60, None).unwrap();
    let layers = show(&project, &library, 14);
    let shown = lines_of(&layers, id);
    assert_eq!(shown.len(), 5);
    let spots: std::collections::HashSet<(i32, i32)> = shown
        .iter()
        .map(|l| ((l.x * 1000.0) as i32, (l.y * 1000.0) as i32))
        .collect();
    assert!(spots.len() > 1, "not all in one place");
    // Gone after 1.5 s.
    assert!(lines_of(&show(&project, &library, 8 + 50), id).is_empty());
}

#[test]
fn a_chat_needs_lines_or_a_recording_and_a_sane_size() {
    let (mut project, media) = with_stream(30.0, 1080);
    let library = Library::default();
    let empty = chat(vec![], ChatStyle::Rise, 5);
    let error = put(&mut project, &library, LaneKind::Text, empty, 0, 30, None).unwrap_err();
    assert_eq!(error.code, "no_lines");
    let mut huge = chat(vec![say("a", "b")], ChatStyle::Rise, 5);
    if let What::Chat { size, .. } = &mut huge {
        *size = 0.9;
    }
    let error = put(&mut project, &library, LaneKind::Text, huge, 0, 30, None).unwrap_err();
    assert_eq!(error.code, "bad_chat");
    let mut from_log = chat(vec![], ChatStyle::Rise, 5);
    if let What::Chat { log, .. } = &mut from_log {
        *log = Some(ChatFrom {
            media,
            from: seconds(0.0),
            to: seconds(10.0),
        });
    }
    assert!(
        put(
            &mut project,
            &library,
            LaneKind::Text,
            from_log,
            0,
            30,
            None
        )
        .is_ok()
    );
}

#[test]
fn the_real_chat_of_the_recording_follows_the_footage_through_cuts() {
    let (mut project, media) = with_stream(60.0, 1080);
    let mut library = Library::default();
    let message = |at: f64, name: &str, text: &str| ChatMessage {
        at: seconds(at),
        name: name.into(),
        colour: Some("#ff0000".into()),
        text: text.into(),
    };
    library.chat.insert(
        media,
        std::sync::Arc::new(ChatLog::new(vec![
            message(1.4, "c", "third"),
            message(1.0, "a", "first"),
            message(1.2, "b", "second"),
            message(20.0, "d", "in the cut part"),
            message(50.0, "e", "after the cut"),
        ])),
    );
    let mut from_log = chat(vec![], ChatStyle::Rise, 5);
    if let What::Chat { log, .. } = &mut from_log {
        *log = Some(ChatFrom {
            media,
            from: seconds(0.0),
            to: seconds(60.0),
        });
    }
    let id = put(
        &mut project,
        &library,
        LaneKind::Text,
        from_log,
        0,
        1500,
        None,
    )
    .unwrap();
    // 1.5 s into the footage: the three first messages, in the order they came, with the real names.
    let layers = show(&project, &library, 45);
    let names: Vec<String> = lines_of(&layers, id)
        .iter()
        .map(|l| match &l.paint {
            Paint::Text {
                lead: Some((n, c)), ..
            } => {
                assert_eq!(c, "#ff0000", "the colour the chat gave");
                n.clone()
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(names, ["a:", "b:", "c:"]);
    // Without the library the lines are left out.
    let t = &project.timelines[0];
    let none = layers_at(&project, t, &lay_out(t), &[], Frames(45));
    assert!(lines_of(&none, id).is_empty());
    // Cut 5 s to 40 s of the footage away: the chat of that stretch is never shown.
    let clip = project.timelines[0].main[0].id;
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::Cut {
            clip,
            spans: vec![span(5.0, 40.0)],
            why: String::new(),
        },
    );
    let shown_at = |frame: i64| lines_of(&show(&project, &library, frame), id).len();
    // Footage 40.0 s to 42.3 s is timeline 5.0 s to 7.3 s: nothing was said lately.
    for frame in 150..220 {
        assert_eq!(shown_at(frame), 0, "at frame {frame}");
    }
    // 50.1 s of the footage is 15.1 s on the timeline: "after the cut" has just come.
    assert_eq!(shown_at(453), 1);
}

// ---- The story ----

fn a_story(media: MediaId) -> Story {
    Story {
        premise: "A streamer tries to build a game in one night.".into(),
        goal: "Ship before sunrise".into(),
        ending: "It runs, barely".into(),
        length_goal: Frames(30 * 600),
        acts: vec![Act {
            name: "The plan".into(),
            from: (media, seconds(0.0)),
            to: seconds(20.0),
            change: "from hope to a first crash".into(),
            beats: vec![
                Beat {
                    at: seconds(9.0),
                    what: "first build fails".into(),
                    kind: BeatKind::Turn,
                },
                Beat {
                    at: seconds(2.0),
                    what: "the plan".into(),
                    kind: BeatKind::Setup,
                },
            ],
        }],
        threads: vec!["the crate sound".into()],
    }
}

#[test]
fn a_story_is_set_read_changed_undone_and_taken_away() {
    let (project, media) = with_stream(60.0, 1080);
    let library = Library::default();
    let command = |story| Command::SetStory {
        timeline: TimelineId(1),
        story,
    };
    let mut set = project.clone();
    run(
        &mut set,
        &library,
        By::CLAUDE,
        command(Some(a_story(media))),
    );
    let story = set.timelines[0].story.as_ref().unwrap();
    assert_eq!(
        story.acts[0].beats[0].what, "the plan",
        "beats are kept in time order"
    );
    undoes(&project, &set);
    let mut changed = set.clone();
    let mut again = a_story(media);
    again.ending = "It does not run".into();
    run(&mut changed, &library, By::PERSON, command(Some(again)));
    undoes(&set, &changed);
    // The person deletes it.
    let mut gone = set.clone();
    run(&mut gone, &library, By::PERSON, command(None));
    assert!(gone.timelines[0].story.is_none());
    undoes(&set, &gone);
}

#[test]
fn a_story_with_an_act_that_ends_before_it_starts_or_a_missing_file_is_refused() {
    let (mut project, media) = with_stream(60.0, 1080);
    let library = Library::default();
    let command = |story| Command::SetStory {
        timeline: TimelineId(1),
        story: Some(story),
    };
    let mut backwards = a_story(media);
    backwards.acts[0].to = seconds(0.0);
    let error = apply(&mut project, &library, By::CLAUDE, &command(backwards)).unwrap_err();
    assert_eq!(error.code, "bad_span");
    let mut lost = a_story(media);
    lost.acts[0].from.0 = MediaId(99);
    let error = apply(&mut project, &library, By::CLAUDE, &command(lost)).unwrap_err();
    assert_eq!(error.code, "no_such_media");
    let mut crowd = a_story(media);
    crowd.acts = vec![crowd.acts[0].clone(); Story::MOST_ACTS + 1];
    let error = apply(&mut project, &library, By::CLAUDE, &command(crowd)).unwrap_err();
    assert_eq!(error.code, "story_too_big");
}

// ---- What check() says ----

fn creative_warnings(project: &Project, library: &Library) -> Vec<String> {
    let t = &project.timelines[0];
    check(project, library, t, &lay_out(t))
        .into_iter()
        .filter(|w| w.kind == WarningKind::Creative)
        .map(|w| w.message)
        .collect()
}

#[test]
fn check_says_gently_when_fills_crowd_each_other_and_never_about_a_picture() {
    let (mut project, media) = with_stream(300.0, 1080);
    let library = Library::default();
    let figure = character(&mut project, &library);
    assert!(creative_warnings(&project, &library).is_empty());
    // Three fills five seconds apart: one warning for the run, not an error.
    for start in [0, 150, 300] {
        let what = character_what(figure);
        put(
            &mut project,
            &library,
            LaneKind::Overlay,
            what,
            start,
            60,
            None,
        )
        .unwrap();
    }
    let said = creative_warnings(&project, &library);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("3 splits, characters or chats"));
    // A fill every 30 seconds is the guide: nothing to say.
    let (mut calm, _) = with_stream(300.0, 1080);
    let figure = character(&mut calm, &library);
    for start in [0, 900, 1800] {
        let what = character_what(figure);
        put(
            &mut calm,
            &library,
            LaneKind::Overlay,
            what,
            start,
            60,
            None,
        )
        .unwrap();
    }
    assert!(creative_warnings(&calm, &library).is_empty());
    // A picture of anything at all, animated like a character, is never a reason to warn.
    let mut what = plain_picture(media, Place::default(), Crop::default());
    if let What::Picture { moves, face, .. } = &mut what {
        moves.push(Move {
            kind: MoveKind::Shake,
            from: Anchor::Timeline(Frames(0)),
            until: None,
            strength: 1.0,
            speed: 1.0,
            angle: 0.0,
        });
        *face = Some((
            Face {
                x: 0.0,
                y: 0.0,
                size: 0.3,
                eyes: Eyes::Round,
                colour: "#000000".into(),
            },
            Expression::Scared,
        ));
    }
    put(&mut calm, &library, LaneKind::Overlay, what, 5000, 60, None).unwrap();
    assert!(creative_warnings(&calm, &library).is_empty());
}

#[test]
fn check_warns_over_two_hours_and_when_the_story_is_not_shorter_than_the_recording() {
    let (project, media) = with_stream(60.0, 1080);
    let library = Library::default();
    assert!(creative_warnings(&project, &library).is_empty());
    // A story of 10 minutes about a 60 second recording: not shorter than it.
    let mut set = project.clone();
    run(
        &mut set,
        &library,
        By::CLAUDE,
        Command::SetStory {
            timeline: TimelineId(1),
            story: Some(a_story(media)),
        },
    );
    let said = creative_warnings(&set, &library);
    assert!(
        said.iter()
            .any(|m| m.contains("not shorter than the recording")),
        "{said:?}"
    );
    // A reel of 2 h 30 min.
    let (long, _) = with_stream(9000.0, 720);
    let said = creative_warnings(&long, &library);
    assert!(said.iter().any(|m| m.contains("Over 2 hours")), "{said:?}");
    // A long video of 100 minutes has no length rule at all.
    let (hundred, _) = with_stream(6000.0, 720);
    assert!(creative_warnings(&hundred, &library).is_empty());
}

#[test]
fn check_says_when_a_thing_outlasts_its_split() {
    let (mut project, library, id, _) = settled_split();
    let figure = character(&mut project, &library);
    let what = character_what(figure);
    put(
        &mut project,
        &library,
        LaneKind::Overlay,
        what,
        30,
        200,
        Some((id, 1)),
    )
    .unwrap();
    let said = creative_warnings(&project, &library);
    assert!(
        said.iter()
            .any(|m| m.contains("inside a split that is not there for all of it")),
        "{said:?}"
    );
}
