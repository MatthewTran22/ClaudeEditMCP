//! A speech bubble on a character that stands inside a split cell keeps its proportions, sits above the
//! head inside the cell, and has its words in the middle of its shape.

mod common;

use common::*;
use editor_core::apply::By;
use editor_core::layers::{Layer, LayerKey, Paint, layers_at_in};
use editor_core::*;

const R: f32 = 16.0 / 9.0;

fn put(project: &mut Project, lane: LaneKind, what: What, inside: Option<(ItemId, u8)>) -> ItemId {
    let item = Item {
        id: ItemId(0),
        lane,
        row: 0,
        start: Anchor::Timeline(Frames(0)),
        end: End::After(Frames(120)),
        what,
        by_hand: vec![],
        inside,
    };
    apply(
        project,
        &Library::default(),
        By::PERSON,
        &Command::AddItem {
            timeline: TimelineId(1),
            item,
        },
    )
    .unwrap()
    .items[0]
}

fn show(project: &Project) -> Vec<Layer> {
    let t = &project.timelines[0];
    layers_at_in(project, None, t, &lay_out(t), &[], Frames(40))
}

fn says(figure: FigureId, text: &str) -> What {
    What::Character {
        figure,
        place: Place {
            x: 0.5,
            y: 0.65,
            width: 0.2,
            ..Place::default()
        },
        flip: false,
        face: Expression::Shocked,
        faces: vec![],
        moves: vec![],
        path: vec![],
        say: Some(Bubble {
            text: text.into(),
            from: Anchor::Timeline(Frames(0)),
            length: Frames(100),
            kind: BubbleKind::Talk,
        }),
        enter: Motion::default(),
        leave: Motion::default(),
    }
}

fn find(layers: &[Layer], key: LayerKey) -> &Layer {
    layers
        .iter()
        .find(|l| l.key == key)
        .unwrap_or_else(|| panic!("no {key:?}"))
}

/// The body of the bubble as a box of the frame: (left, top, width, height) and the words' box.
fn boxes(layers: &[Layer], id: ItemId) -> ([f32; 4], [f32; 4], (f32, f32), Layer) {
    let shape = find(layers, LayerKey::Bubble(id));
    let Paint::Bubble { body, tip, .. } = &shape.paint else {
        panic!()
    };
    let (l, t) = (shape.x - shape.width / 2.0, shape.y - shape.height / 2.0);
    let body_box = [
        l + body[0] * shape.width,
        t + body[1] * shape.height,
        body[2] * shape.width,
        body[3] * shape.height,
    ];
    let words = find(layers, LayerKey::BubbleText(id));
    let Paint::Text { look, .. } = &words.paint else {
        panic!()
    };
    let words_box = [
        words.x - words.width / 2.0,
        words.y - look.size * 1.25 / 2.0,
        words.width,
        look.size * 1.25,
    ];
    (
        body_box,
        words_box,
        (l + tip.0 * shape.width, t + tip.1 * shape.height),
        shape.clone(),
    )
}

fn setup(text: &str, cells: Option<(Vec<Cell>, usize)>) -> (Project, ItemId, Option<Rect>) {
    let (mut project, _) = with_stream(30.0, 1080);
    run(
        &mut project,
        &Library::default(),
        By::CLAUDE,
        Command::AddFigure {
            figure: Figure::built_in("blob", None).unwrap(),
        },
    );
    let figure = project.figures[0].id;
    let (inside, cell) = match cells {
        Some((cells, n)) => {
            let cell = cells[n].box_;
            let split = What::Split {
                layout: SplitLayout::Free,
                cells,
                gap: 0.0,
                background: "#000000".into(),
                enter: SplitMove::Cut,
                leave: SplitMove::Cut,
                length_in: Frames(0),
                length_out: Frames(0),
            };
            let id = put(&mut project, LaneKind::Effects, split, None);
            (Some((id, n as u8)), Some(cell))
        }
        None => (None, None),
    };
    let id = put(&mut project, LaneKind::Overlay, says(figure, text), inside);
    (project, id, cell)
}

fn px_aspect(b: &[f32; 4]) -> f32 {
    b[2] * R / b[3]
}

fn cells_of(layout: SplitLayout) -> Vec<Cell> {
    let mut cells = layout.starting_cells(0.02);
    for c in &mut cells {
        c.source = CellSource::Main;
    }
    cells
}

#[test]
fn a_bubble_in_any_cell_keeps_the_proportions_it_has_outside_one() {
    let corner = SplitLayout::PictureInPicture {
        corner: Corner::BottomRight,
    };
    for text in [
        "it's all gone",
        "no",
        "it deleted the whole database and then it said sorry and then it did it again",
    ] {
        let (outside, id, _) = setup(text, None);
        let layers = show(&outside);
        let (plain_body, ..) = boxes(&layers, id);
        let wanted = px_aspect(&plain_body);
        for (name, layout, n) in [
            ("left_right", SplitLayout::LeftRight, 1),
            ("top_bottom", SplitLayout::TopBottom, 1),
            ("pip", corner, 1),
        ] {
            if name == "top_bottom" && text.len() > 40 {
                // A cell as wide as the frame but half as high has no room for four lines beside a head.
                continue;
            }
            let (project, id, cell) = setup(text, Some((cells_of(layout), n)));
            let cell = cell.unwrap();
            let layers = show(&project);
            let (body, words, tip, shape) = boxes(&layers, id);
            let got = px_aspect(&body);
            assert!(
                (got / wanted - 1.0).abs() < 0.03,
                "{name} {text:?}: aspect {got} against {wanted}"
            );
            // Words are inside the body, in the middle of it.
            assert!(
                words[0] >= body[0] && words[0] + words[2] <= body[0] + body[2],
                "{name}: words too wide"
            );
            assert!(
                words[1] >= body[1] - 1e-5 && words[1] + words[3] <= body[1] + body[3] + 1e-5,
                "{name}: words too tall"
            );
            assert!(((words[0] + words[2] / 2.0) - (body[0] + body[2] / 2.0)).abs() < 1e-4);
            // The tail ends on the head: above the middle of the character, inside its box.
            let who = find(&layers, LayerKey::Item(id));
            assert!(
                (tip.0 - who.x).abs() < 1e-4,
                "{name}: tip at {} the head at {}",
                tip.0,
                who.x
            );
            assert!(
                tip.1 < who.y && tip.1 > who.y - who.height / 2.0,
                "{name}: tip {} head {}",
                tip.1,
                who.y
            );
            // The bubble is above the character and inside the cell, not cut by it.
            let above = body[1] + body[3] <= who.y - who.height / 2.0 + 1e-4;
            let beside = body[0] + body[2] <= who.x - who.width / 2.0 + 1e-4
                || body[0] >= who.x + who.width / 2.0 - 1e-4;
            assert!(above || beside, "{name} {text:?}: on the character");
            let (l, t) = (shape.x - shape.width / 2.0, shape.y - shape.height / 2.0);
            assert!(
                l >= cell.x - 1e-4 && t >= cell.y - 1e-4,
                "{name}: outside the cell top left"
            );
            assert!(
                l + shape.width <= cell.right() + 1e-4 && t + shape.height <= cell.bottom() + 1e-4,
                "{name}: outside the cell"
            );
            assert_eq!(shape.window, Some(cell));
        }
    }
}
