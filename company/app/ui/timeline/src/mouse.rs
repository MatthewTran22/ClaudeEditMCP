//! The mouse on the lanes, the ruler and the overview. One drag is one step: `begin_drag`, then
//! `preview_drag` while moving, then `finish_drag` once. Esc cancels (see `keys`).

use std::cell::RefCell;

use editor_core::{ClipId, Command, Edge, MediaId, Strip, Ticks};
use editor_ui_kit::{Entry, Menus};
use editor_ui_state::{Selection, Whole, editor};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, PointerEvent, WheelEvent};

use crate::actions;
use crate::drag::{Placed, insert_after, pick_span};
use crate::draw::Overlay;
use crate::scene::{Hit, Row, Scene};
use crate::viewport;

use crate::range;

use range::SLOP;

enum Drag {
    /// The playhead follows the mouse.
    Scrub,
    Pan {
        x: f64,
        from: f64,
    },
    /// Choosing a stretch of raw footage.
    Pick {
        index: usize,
        anchor: Ticks,
        x: f64,
        picking: bool,
        media: MediaId,
    },
    Trim {
        clip: ClipId,
        edge: Edge,
        x: f64,
        began: bool,
        last: Vec<Command>,
    },
    Move {
        clips: Vec<ClipId>,
        x: f64,
        began: bool,
        others: Vec<Placed>,
        last: Vec<Command>,
    },
    /// Highlighting a stretch of time across every lane (see `range`). `anchor` is the place where
    /// the mouse went down.
    Range {
        anchor: f64,
        x: f64,
        began: bool,
    },
    /// The overview: the view's middle follows the mouse.
    Overview,
}

thread_local! {
    static DRAG: RefCell<Option<Drag>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy)]
pub struct Parts {
    pub scene: Memo<Scene>,
    pub overlay: RwSignal<Overlay>,
    pub menus: Menus,
}

/// Where the mouse is in an element: pixels from its left and top, and its height.
fn at(ev: &PointerEvent) -> Option<(HtmlElement, f64, f64, f64)> {
    let el = ev.current_target()?.dyn_into::<HtmlElement>().ok()?;
    let rect = el.get_bounding_client_rect();
    Some((
        el,
        f64::from(ev.client_x()) - rect.left(),
        f64::from(ev.client_y()) - rect.top(),
        rect.height(),
    ))
}

pub fn down(row: Row, ev: PointerEvent, parts: Parts) {
    let e = editor();
    parts.menus.close();
    let Some((el, x, y, height)) = at(&ev) else {
        return;
    };
    let _ = el.set_pointer_capture(ev.pointer_id());
    if ev.button() == 1 {
        ev.prevent_default();
        let from = e.view.get_untracked().from;
        DRAG.with(|d| *d.borrow_mut() = Some(Drag::Pan { x, from }));
        return;
    }
    if ev.button() != 0 {
        return;
    }
    let view = e.view.get_untracked();
    let strip = e.strip.get_untracked();
    let hit = parts
        .scene
        .with_untracked(|s| s.hit_row(row, &view, &strip, x, y, height));
    let more = ev.shift_key() || ev.ctrl_key();
    let t = e.timeline.get_untracked();
    let drag = match hit {
        // Empty space (or Alt over a thing): a drag from here highlights a stretch; a click that
        // does not move is a click (the playhead goes there).
        hit if range::press_makes_range(&hit, ev.alt_key(), more) => {
            if matches!(hit, Hit::Empty) {
                e.choose(Selection::default());
                e.seek_place(view.place(x));
            } else {
                e.selection.set(Selection::default());
            }
            Some(Drag::Range {
                anchor: range_place(&e, view.place(x), &view),
                x,
                began: false,
            })
        }
        Hit::Clip(id) | Hit::Edge(id, _) if more => {
            e.selection.update(|s| toggle(&mut s.clips, id));
            None
        }
        Hit::Edge(id, edge) => {
            e.choose(Selection {
                clips: vec![id],
                ..Selection::default()
            });
            Some(Drag::Trim {
                clip: id,
                edge,
                x,
                began: false,
                last: Vec::new(),
            })
        }
        Hit::Clip(id) => {
            let chosen = e.selection.with_untracked(|s| s.clips.contains(&id));
            if !chosen {
                e.choose(Selection {
                    clips: vec![id],
                    ..Selection::default()
                });
            }
            let clips = e.selection.with_untracked(|s| s.clips.clone());
            let others = e.layout.with_untracked(|l| {
                l.clips
                    .iter()
                    .map(|c| (c.id, c.from.0 as f64, c.to.0 as f64))
                    .collect()
            });
            Some(Drag::Move {
                clips,
                x,
                began: false,
                others,
                last: Vec::new(),
            })
        }
        Hit::Item(id) => {
            e.choose(Selection {
                items: vec![id],
                ..Selection::default()
            });
            None
        }
        Hit::Cut(pieces) => {
            e.choose(Selection {
                cuts: pieces,
                ..Selection::default()
            });
            None
        }
        Hit::Stretch(id) => {
            let clips = t
                .main
                .iter()
                .filter(|c| c.is_live() && c.slice == Some(id))
                .map(|c| c.id)
                .collect();
            e.choose(Selection {
                clips,
                slice: Some(id),
                ..Selection::default()
            });
            None
        }
        Hit::Raw { index, at } => {
            let media = strip.raw.iter().find(|p| p.index == index).map(|p| p.media);
            media.map(|media| {
                e.choose(Selection::default());
                Drag::Pick {
                    index,
                    anchor: at,
                    x,
                    picking: false,
                    media,
                }
            })
        }
        Hit::Caption(clip, first, last) => {
            // The caption is chosen and the playhead goes to where the click is, inside it.
            e.choose(Selection {
                caption: Some((clip, first, last)),
                ..Selection::default()
            });
            e.seek_place(view.place(x));
            Some(Drag::Scrub)
        }
        Hit::Empty => {
            if !more {
                e.choose(Selection::default());
            }
            e.seek_place(view.place(x));
            Some(Drag::Scrub)
        }
    };
    DRAG.with(|d| *d.borrow_mut() = drag);
}

/// A place of the strip as an end of the highlight: whole frames, snapped when Snap is on.
fn range_place(e: &editor_ui_state::Editor, place: f64, view: &editor_ui_state::View) -> f64 {
    let layout = e.layout.read_untracked();
    let marks = range::marks(&layout, e.playhead.get_untracked());
    range::snap(
        place.clamp(0.0, layout.length.0 as f64),
        &marks,
        view.pixels_per_frame,
        e.snap.get_untracked(),
    )
}

fn toggle(all: &mut Vec<ClipId>, id: ClipId) {
    match all.iter().position(|c| *c == id) {
        Some(i) => {
            all.remove(i);
        }
        None => all.push(id),
    }
}

pub fn moved(ev: PointerEvent, parts: Parts) {
    let e = editor();
    let Some((_, x, ..)) = at(&ev) else {
        return;
    };
    let view = e.view.get_untracked();
    let strip = e.strip.get_untracked();
    DRAG.with(|d| {
        let mut d = d.borrow_mut();
        match d.as_mut() {
            None => {}
            Some(Drag::Scrub) => e.seek_place(view.place(x).clamp(0.0, strip.end() - 1.0)),
            Some(Drag::Pan { x: from_x, from }) => {
                let now = viewport::pan(&view, &strip, 0.0);
                let panned = editor_ui_state::View { from: *from, ..now };
                e.view.set(viewport::pan(&panned, &strip, *from_x - x));
                crate::FITTED.with(|f| f.set(false));
            }
            Some(Drag::Overview) => {}
            Some(Drag::Range {
                anchor,
                x: x0,
                began,
            }) => {
                if !*began && !range::is_drag(*x0, x) {
                    return;
                }
                *began = true;
                let now = range_place(&e, view.place(x), &view);
                let length = e.layout.read_untracked().length;
                let stretch = range::ordered(*anchor, now, length);
                if e.selection.with_untracked(|s| s.stretch != stretch) {
                    e.selection.set(Selection {
                        stretch,
                        ..Selection::default()
                    });
                }
            }
            Some(Drag::Pick {
                index,
                anchor,
                x: x0,
                picking,
                media,
            }) => {
                if (x - *x0).abs() > SLOP {
                    *picking = true;
                }
                if *picking
                    && let Some((_, span)) = pick_span(&strip, *index, *anchor, view.place(x))
                {
                    let (a, b) = (
                        strip.place_of(*media, span.from),
                        strip.place_of(*media, Ticks((span.to.0 - 1).max(span.from.0))),
                    );
                    parts.overlay.update(|o| o.picking = a.zip(b));
                }
            }
            Some(Drag::Trim {
                clip,
                edge,
                x: x0,
                began,
                last,
            }) => {
                if !*began && (x - *x0).abs() <= SLOP {
                    return;
                }
                if !*began {
                    e.begin_drag();
                    *began = true;
                }
                // Shift: fine trim, 4 px to a frame at any zoom.
                let per_frame = if ev.shift_key() {
                    4.0
                } else {
                    view.pixels_per_frame
                };
                let frames = ((x - *x0) / per_frame).round() as i64;
                let t = e
                    .project
                    .with_untracked(|p| p.timeline(e.open_timeline.get_untracked()).cloned());
                let Some(command) = t.and_then(|t| actions::trim_by(&t, *clip, *edge, frames))
                else {
                    return;
                };
                *last = vec![command];
                if e.preview_drag(last).is_ok() {
                    // Show the frame at the edge while it moves.
                    let layout = e.layout.get_untracked();
                    if let Some(placed) = layout.clip(*clip) {
                        e.peek.set(Some(match edge {
                            Edge::Start => placed.from,
                            Edge::End => editor_core::Frames((placed.to.0 - 1).max(placed.from.0)),
                        }));
                    }
                }
            }
            Some(Drag::Move {
                clips,
                x: x0,
                began,
                others,
                last,
            }) => {
                if !*began && (x - *x0).abs() <= SLOP {
                    return;
                }
                if !*began {
                    e.begin_drag();
                    *began = true;
                }
                let after = insert_after(others, clips, view.place(x));
                *last = vec![Command::Move {
                    clips: clips.clone(),
                    after,
                }];
                let _ = e.preview_drag(last);
                parts.overlay.update(|o| o.catch = None);
            }
        }
    });
}

pub fn up(ev: PointerEvent, parts: Parts) {
    let e = editor();
    let strip = e.strip.get_untracked();
    let view = e.view.get_untracked();
    let under = at(&ev);
    let x = under.as_ref().map_or(0.0, |(_, x, ..)| *x);
    let drag = DRAG.with(|d| d.borrow_mut().take());
    parts.overlay.set(Overlay::default());
    // Something carried from the left panel lands where it is let go: on the reel, or after it.
    let on_lanes = under
        .as_ref()
        .is_some_and(|(el, ..)| el.closest("#lanes").ok().flatten().is_some());
    if drag.is_none()
        && on_lanes
        && let Some(what) = e.carrying.get_untracked()
    {
        e.carrying.set(None);
        let frame = match strip.at(view.place(x)) {
            Some(editor_core::Spot::Reel(frame)) => frame,
            _ => e.layout.read_untracked().main_length,
        };
        e.put(what, frame);
        return;
    }
    match drag {
        Some(Drag::Pick {
            index,
            anchor,
            picking,
            media,
            ..
        }) => {
            if picking {
                let chosen = pick_span(&strip, index, anchor, view.place(x));
                e.selection.update(|s| s.raw = chosen);
            } else {
                // A click: the whole raw part is chosen (Delete takes it off), and the picture shows
                // the recording from here.
                e.choose(Selection {
                    whole: Some(Whole::Raw(index)),
                    ..Selection::default()
                });
                e.seek_raw(media, anchor);
            }
        }
        Some(Drag::Trim {
            began: true, last, ..
        }) => e.finish_drag("Trim", last),
        Some(Drag::Move {
            began: true, last, ..
        }) => e.finish_drag("Move", last),
        _ => {}
    }
}

/// Esc: let go of whatever is being dragged, and change nothing.
pub fn cancel(parts: Parts) -> bool {
    let e = editor();
    let drag = DRAG.with(|d| d.borrow_mut().take());
    parts.overlay.set(Overlay::default());
    match drag {
        Some(Drag::Trim { began: true, .. } | Drag::Move { began: true, .. }) => {
            e.finish_drag("", Vec::new());
            true
        }
        Some(Drag::Range { .. }) => {
            e.selection.update(|s| s.stretch = None);
            true
        }
        Some(_) => true,
        None => false,
    }
}

pub fn wheel(ev: WheelEvent) {
    let e = editor();
    let view = e.view.get_untracked();
    let strip = e.strip.get_untracked();
    let x = ev
        .current_target()
        .and_then(|t| t.dyn_into::<HtmlElement>().ok())
        .map_or(0.0, |el| {
            f64::from(ev.client_x()) - el.get_bounding_client_rect().left()
        });
    if ev.ctrl_key() {
        ev.prevent_default();
        let factor = (-ev.delta_y() * 0.0015).exp();
        e.view.set(viewport::zoom(&view, &strip, factor, x));
        crate::FITTED.with(|f| f.set(false));
    } else if ev.shift_key() || ev.delta_x() != 0.0 {
        ev.prevent_default();
        let by = if ev.delta_x() != 0.0 {
            ev.delta_x()
        } else {
            ev.delta_y()
        };
        e.view.set(viewport::pan(&view, &strip, by));
        crate::FITTED.with(|f| f.set(false));
    }
}

/// Click or drag on the ruler: the playhead goes there, in the reel or the raw footage.
pub fn ruler_down(ev: PointerEvent) {
    let Some((el, x, ..)) = at(&ev) else {
        return;
    };
    let _ = el.set_pointer_capture(ev.pointer_id());
    let e = editor();
    let view = e.view.get_untracked();
    e.selection.update(|s| s.stretch = None);
    e.seek_place(view.place(x));
    // Shift+drag on the ruler highlights a stretch; a plain click or drag moves the playhead.
    let drag = if ev.shift_key() {
        Drag::Range {
            anchor: range_place(&e, view.place(x), &view),
            x,
            began: false,
        }
    } else {
        Drag::Scrub
    };
    DRAG.with(|d| *d.borrow_mut() = Some(drag));
}

// ---- The overview: the whole edit at Fit, and a box around what is in view ----

/// A place of the strip at the current zoom, as a place of the strip at Fit. They differ in the raw
/// footage, which is squeezed otherwise.
pub fn to_fit(now: &Strip, fit: &Strip, place: f64) -> f64 {
    match now.at(place) {
        Some(editor_core::Spot::Reel(frame)) => frame.0 as f64 + (place - place.floor()),
        Some(editor_core::Spot::Raw { media, at, .. }) => {
            fit.place_of(media, at).unwrap_or(fit.end())
        }
        None => place.clamp(0.0, fit.end()),
    }
}

/// The other way round.
pub fn from_fit(now: &Strip, fit: &Strip, place: f64) -> f64 {
    match fit.at(place) {
        Some(editor_core::Spot::Reel(frame)) => frame.0 as f64 + (place - place.floor()),
        Some(editor_core::Spot::Raw { media, at, .. }) => {
            now.place_of(media, at).unwrap_or(now.end())
        }
        None => place.clamp(0.0, now.end()),
    }
}

fn center_on(fit_x: f64, width: f64) {
    let e = editor();
    let now = e.strip.get_untracked();
    let view = e.view.get_untracked();
    let fit = fit_strip(&now, &view);
    let place = from_fit(
        &now,
        &fit,
        view.fit(&now).place(fit_x * view.width / width.max(1.0)),
    );
    let shown = view.width / view.pixels_per_frame;
    e.view.set(viewport::pan(
        &editor_ui_state::View {
            from: place - shown / 2.0,
            ..view
        },
        &now,
        0.0,
    ));
    crate::FITTED.with(|f| f.set(false));
}

/// The strip as it is at Fit.
pub fn fit_strip(now: &Strip, view: &editor_ui_state::View) -> Strip {
    rebuild(now, now.fit(view.width).1)
}

fn rebuild(now: &Strip, squeeze: f64) -> Strip {
    let k = now.squeeze / squeeze;
    let mut place = now.reel_end.0 as f64;
    let raw = now
        .raw
        .iter()
        .map(|p| {
            let width = (p.to - p.from) * k;
            let placed = editor_core::PlacedRaw {
                from: place,
                to: place + width,
                ..*p
            };
            place += width;
            placed
        })
        .collect();
    Strip {
        squeeze,
        raw,
        ..now.clone()
    }
}

pub fn overview_down(ev: PointerEvent) {
    let Some((el, x, ..)) = at(&ev) else {
        return;
    };
    let _ = el.set_pointer_capture(ev.pointer_id());
    let width = el.get_bounding_client_rect().width();
    center_on(x, width);
    DRAG.with(|d| *d.borrow_mut() = Some(Drag::Overview));
}

pub fn overview_move(ev: PointerEvent) {
    let overview = DRAG.with(|d| matches!(*d.borrow(), Some(Drag::Overview)));
    if !overview {
        return;
    }
    if let Some((el, x, ..)) = at(&ev) {
        center_on(x, el.get_bounding_client_rect().width());
    }
}

pub fn overview_double_click() {
    actions::zoom_fit();
}

// ---- Right-click ----

pub fn context_menu(row: Row, ev: PointerEvent, parts: Parts) {
    let e = editor();
    let Some((_, x, y, height)) = at(&ev) else {
        return;
    };
    let view = e.view.get_untracked();
    let strip = e.strip.get_untracked();
    let hit = parts
        .scene
        .with_untracked(|s| s.hit_row(row, &view, &strip, x, y, height));
    let entries = match hit {
        Hit::Clip(id) | Hit::Edge(id, _) => {
            if !e.selection.with_untracked(|s| s.clips.contains(&id)) {
                e.choose(Selection {
                    clips: vec![id],
                    ..Selection::default()
                });
            }
            clip_entries()
        }
        Hit::Raw { index, .. } => {
            let chosen = e.selection.with_untracked(|s| s.raw.is_some());
            if !chosen {
                e.choose(Selection {
                    whole: Some(Whole::Raw(index)),
                    ..Selection::default()
                });
            }
            raw_entries()
        }
        Hit::Item(id) => {
            if !e.selection.with_untracked(|s| s.items.contains(&id)) {
                e.choose(Selection {
                    items: vec![id],
                    ..Selection::default()
                });
            }
            vec![Entry::item("Delete", || actions::delete(false)).key("Delete")]
        }
        Hit::Caption(clip, first, last) => {
            e.choose(Selection {
                caption: Some((clip, first, last)),
                ..Selection::default()
            });
            vec![
                Entry::item("Delete this caption", || actions::delete(false)).key("Delete"),
                Entry::item("Remove all captions", || {
                    crate::remove::remove_all(editor_core::LaneKind::Captions)
                }),
            ]
        }
        Hit::Stretch(id) => {
            e.selection.update(|s| s.slice = Some(id));
            stretch_entries(id)
        }
        Hit::Cut(pieces) => {
            e.choose(Selection {
                cuts: pieces.clone(),
                ..Selection::default()
            });
            vec![Entry::item("Bring back", move || {
                editor().edit(
                    "Bring back",
                    vec![Command::BringBack {
                        clips: pieces.clone(),
                    }],
                );
            })]
        }
        _ => return,
    };
    parts.menus.open_for(&ev, entries);
}

fn clip_entries() -> Vec<Entry> {
    vec![
        Entry::item("Split", actions::split).key("Ctrl+B"),
        Entry::item("Delete", || actions::delete(false)).key("Delete"),
        Entry::item("Delete and leave gap", || actions::delete(true)).key("Shift+Delete"),
        Entry::Line,
        Entry::item("Make raw footage", actions::make_raw),
    ]
}

fn raw_entries() -> Vec<Entry> {
    let e = editor();
    let chosen = e.selection.with_untracked(|s| s.raw.is_some());
    let mut entries = vec![
        Entry::item("Add to reel", actions::add_to_reel)
            .key("E")
            .disabled_if(!chosen),
        Entry::item("Delete raw footage", || actions::delete(false)).key("Delete"),
    ];
    if !chosen {
        entries.push(Entry::Say(
            "Drag over the raw footage to choose a stretch first.".into(),
        ));
    }
    entries
}

fn stretch_entries(id: editor_core::SliceId) -> Vec<Entry> {
    use editor_core::{SliceChange, SliceState};
    let set = move |title: &'static str, state: SliceState| {
        editor().edit(
            title,
            vec![Command::ChangeSlice {
                slice: id,
                to: SliceChange {
                    name: None,
                    why: None,
                    state: Some(state),
                },
            }],
        );
    };
    let again = actions::stretch_again(&editor().timeline.read_untracked(), id);
    let can_again = again.is_some();
    let again = move || {
        if let Some(commands) = again.clone() {
            editor().edit("Do this stretch again", commands);
        }
    };
    vec![
        Entry::item("Good", move || set("Good", SliceState::Good)),
        Entry::item("Open again", move || set("Open again", SliceState::Draft)),
        Entry::item("Do this stretch again", again).disabled_if(!can_again),
    ]
}

/// The name of what is under the mouse becomes the hover text of the lane, for blocks too small to
/// show it inside.
pub fn hover(row: Row, ev: &PointerEvent, parts: Parts) {
    let Row::Lane(lane) = row else { return };
    if ev.buttons() != 0 {
        return;
    }
    let Some((el, x, y, height)) = at(ev) else {
        return;
    };
    let e = editor();
    let view = e.view.get_untracked();
    let text = parts.scene.with_untracked(|s| {
        s.block_under(lane, &view, x, y, height)
            .filter(|b| b.kind != crate::scene::Kind::Raw)
            .map(|b| b.label.clone())
    });
    match text {
        Some(t) => {
            let _ = el.set_attribute("title", &t);
        }
        None => {
            let _ = el.remove_attribute("title");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::library::Span;
    use editor_core::{Frames, RawPart, Timeline, TimelineId, strip};

    #[test]
    fn a_place_survives_the_trip_to_the_overview_and_back() {
        let mut t = Timeline::new(TimelineId(1), "t");
        t.raw.push(RawPart {
            media: MediaId(1),
            span: Span {
                from: Ticks::from_seconds(600.0),
                to: Ticks::from_seconds(9000.0),
            },
        });
        let now = strip(&t, Frames(1800), 3.0);
        let view = editor_ui_state::View {
            from: 0.0,
            pixels_per_frame: 2.0,
            width: 1000.0,
            squeeze: 3.0,
        };
        let fit = fit_strip(&now, &view);
        assert_ne!(fit.squeeze, now.squeeze);
        for place in [10.0, 1799.0, 1801.0, 2500.0] {
            let there = to_fit(&now, &fit, place);
            assert!((from_fit(&now, &fit, there) - place).abs() < 1.0, "{place}");
        }
        // The raw footage still starts where the reel ends.
        assert_eq!(fit.raw[0].from, 1800.0);
    }
}
