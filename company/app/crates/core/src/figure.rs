//! The characters that come with the app, all our own drawings. Coordinates are in the character's own
//! square, -1 to 1 across, y down; rectangles, ellipses and the like are given by their middle.
//! `Pose` (what a character looks like at one frame) is worked out in `layers_at`; moves and drops
//! come with slice K2.

use crate::creative::*;
use crate::project::MediaId;

/// The names `Figure::built_in` knows.
pub const BUILT_IN: [&str; 4] = ["blob", "bot", "bean", "block"];

fn part(shape: FigureShape, fill: &str, tag: PartTag) -> FigurePart {
    FigurePart {
        shape,
        fill: Some(fill.into()),
        line: None,
        width: 0.06,
        tag,
    }
}

fn stick(x1: f32, y1: f32, x2: f32, y2: f32, colour: &str, tag: PartTag) -> FigurePart {
    FigurePart {
        shape: FigureShape::Line { x1, y1, x2, y2 },
        fill: None,
        line: Some(colour.into()),
        width: 0.09,
        tag,
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32, round: f32) -> FigureShape {
    FigureShape::Rect { x, y, w, h, round }
}

fn ellipse(x: f32, y: f32, w: f32, h: f32) -> FigureShape {
    FigureShape::Ellipse { x, y, w, h }
}

impl Figure {
    /// One of `BUILT_IN`, in `colour` ("#rrggbb") or its own. Its id is 0 until it is added.
    pub fn built_in(like: &str, colour: Option<&str>) -> Option<Figure> {
        let (own, parts, face, eyes): (&str, Vec<FigurePart>, (f32, f32, f32), Eyes) = match like {
            "blob" => {
                let c = colour.unwrap_or("#f28c28");
                (
                    c,
                    vec![
                        part(ellipse(-0.35, 0.9, 0.5, 0.35), c, PartTag::LegLeft),
                        part(ellipse(0.35, 0.9, 0.5, 0.35), c, PartTag::LegRight),
                        part(ellipse(0.0, 0.1, 1.7, 1.6), c, PartTag::Body),
                    ],
                    (0.0, -0.05, 0.55),
                    Eyes::Dots,
                )
            }
            "bot" => {
                let c = colour.unwrap_or("#3fbf6a");
                (
                    c,
                    vec![
                        stick(0.0, -1.0, 0.0, -1.4, "#222222", PartTag::Head),
                        part(ellipse(0.0, -1.45, 0.2, 0.2), "#ff4040", PartTag::Head),
                        stick(-0.75, 0.1, -1.0, 0.7, c, PartTag::ArmLeft),
                        stick(0.75, 0.1, 1.0, 0.7, c, PartTag::ArmRight),
                        part(rect(-0.3, 1.0, 0.3, 0.5, 0.05), c, PartTag::LegLeft),
                        part(rect(0.3, 1.0, 0.3, 0.5, 0.05), c, PartTag::LegRight),
                        part(rect(0.0, 0.3, 1.2, 1.0, 0.1), c, PartTag::Body),
                        part(rect(0.0, -0.6, 1.0, 0.7, 0.12), c, PartTag::Head),
                    ],
                    (0.0, -0.6, 0.8),
                    Eyes::Visor,
                )
            }
            "bean" => {
                let c = colour.unwrap_or("#8e6bd8");
                (
                    c,
                    vec![
                        part(ellipse(-0.6, 0.2, 0.3, 0.5), c, PartTag::ArmLeft),
                        part(ellipse(0.6, 0.2, 0.3, 0.5), c, PartTag::ArmRight),
                        part(rect(0.0, 0.0, 1.0, 1.9, 0.5), c, PartTag::Body),
                    ],
                    (0.0, -0.5, 0.6),
                    Eyes::Round,
                )
            }
            "block" => {
                let c = colour.unwrap_or("#4d7cff");
                (
                    c,
                    vec![
                        stick(-0.5, 0.0, -0.95, 0.5, "#222222", PartTag::ArmLeft),
                        stick(0.5, 0.0, 0.95, 0.5, "#222222", PartTag::ArmRight),
                        stick(-0.25, 0.7, -0.3, 1.4, "#222222", PartTag::LegLeft),
                        stick(0.25, 0.7, 0.3, 1.4, "#222222", PartTag::LegRight),
                        part(rect(0.0, 0.1, 1.0, 1.1, 0.0), c, PartTag::Body),
                        part(rect(0.0, -0.85, 0.9, 0.9, 0.0), c, PartTag::Head),
                    ],
                    (0.0, -0.85, 0.7),
                    Eyes::Square,
                )
            }
            _ => return None,
        };
        let _ = own;
        Some(Figure {
            id: FigureId(0),
            name: like.to_string(),
            parts,
            face: Some(Face {
                x: face.0,
                y: face.1,
                size: face.2,
                eyes,
                colour: "#1a1a1a".into(),
            }),
            picture: None,
            outline: Some("#1a1a1a".into()),
        })
    }

    /// A character that is a picture of the person's own, with a face on top.
    pub fn from_picture(name: &str, picture: MediaId) -> Figure {
        Figure {
            id: FigureId(0),
            name: name.to_string(),
            parts: Vec::new(),
            face: None,
            picture: Some(picture),
            outline: None,
        }
    }
}
