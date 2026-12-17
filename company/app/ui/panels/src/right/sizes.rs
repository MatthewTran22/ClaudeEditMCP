//! The lines between the panels can be dragged. Limits are from UX.md section 2: left 220 to 480,
//! right 220 to 400, timeline 240 to 70 percent of the window. A double-click on a line puts it back.

use editor_ui_state::{editor, recall};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sizes {
    /// None: what the stylesheet says for this window size.
    pub left: Option<f64>,
    pub right: Option<f64>,
    /// How much taller the timeline is than its normal height; below zero, shorter.
    pub nudge: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
}

impl Sizes {
    /// The inline style of the page: only what was moved.
    pub fn css(&self) -> String {
        let mut css = String::new();
        if let Some(px) = self.left {
            css += &format!("--left: {px}px; ");
        }
        if let Some(px) = self.right {
            css += &format!("--right: {px}px; ");
        }
        if self.nudge != 0.0 {
            // The page takes this much off the upper part, so the timeline gets it.
            css += &format!("--nudge: {}px; ", self.nudge);
        }
        css
    }
}

pub fn clamp_side(side: Side, px: f64) -> f64 {
    match side {
        Side::Left => px.clamp(220.0, 480.0),
        Side::Right => px.clamp(220.0, 400.0),
        Side::Top => px,
    }
}

/// The height the timeline may have: 240 up to 70 percent of the window.
pub fn clamp_timeline(height: f64, window: f64) -> f64 {
    height.clamp(240.0, (window * 0.7).max(240.0))
}

fn width_of(id: &str) -> f64 {
    web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(id))
        .map_or(0.0, |el| el.get_bounding_client_rect().width())
}

/// The timeline starts under the line `#split`.
fn timeline_height() -> (f64, f64) {
    let window = web_sys::window();
    let inner = window
        .as_ref()
        .and_then(|w| w.inner_height().ok())
        .and_then(|h| h.as_f64())
        .unwrap_or(900.0);
    let split = window
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("split"))
        .map_or(inner, |el| el.get_bounding_client_rect().bottom());
    (inner - split, inner)
}

fn name_of(side: Side) -> &'static str {
    match side {
        Side::Left => "size-left",
        Side::Right => "size-right",
        Side::Top => "size-timeline",
    }
}

/// Remembered sizes come back at the start. A bad value is ignored.
pub fn restore(sizes: RwSignal<Sizes>) {
    for side in [Side::Left, Side::Right, Side::Top] {
        spawn_local(async move {
            let Some(px) = recall(name_of(side))
                .await
                .and_then(|v| v.parse::<f64>().ok())
            else {
                return;
            };
            sizes.update(|s| match side {
                Side::Left => s.left = Some(clamp_side(side, px)),
                Side::Right => s.right = Some(clamp_side(side, px)),
                Side::Top => s.nudge = px,
            });
        });
    }
}

/// A line that can be dragged. Put it in the grid cell of the panel it belongs to.
#[component]
pub fn Grip(side: Side, sizes: RwSignal<Sizes>) -> impl IntoView {
    let e = editor();
    // Where the drag began: pointer position, and the size at that moment.
    let start = RwSignal::new(None::<(f64, f64)>);
    let remember = move || {
        let s = sizes.get_untracked();
        let value = match side {
            Side::Left => s.left,
            Side::Right => s.right,
            Side::Top => Some(s.nudge),
        };
        // Back to normal is remembered as "nothing", so that a bigger screen is not held to it.
        e.remember(
            name_of(side),
            &value.map(|v| v.to_string()).unwrap_or_default(),
        );
    };
    let (id, title) = match side {
        Side::Left => ("grip-l", "Drag to resize. Double-click to reset."),
        Side::Right => ("grip-r", "Drag to resize. Double-click to reset."),
        Side::Top => ("grip-t", "Drag to resize. Double-click to reset."),
    };
    view! {
        <i class="grip" id=id title=title
            on:pointerdown=move |ev| {
                if let Some(el) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                    let _ = el.set_pointer_capture(ev.pointer_id());
                }
                let from = match side {
                    Side::Left => (ev.client_x() as f64, width_of("left")),
                    Side::Right => (ev.client_x() as f64, width_of("right")),
                    Side::Top => (ev.client_y() as f64, timeline_height().0),
                };
                start.set(Some(from));
            }
            on:pointermove=move |ev| {
                let Some((pointer, size)) = start.get_untracked() else { return };
                sizes.update(|s| match side {
                    Side::Left => s.left = Some(clamp_side(side, size + ev.client_x() as f64 - pointer)),
                    Side::Right => s.right = Some(clamp_side(side, size - (ev.client_x() as f64 - pointer))),
                    Side::Top => {
                        let (now, window) = timeline_height();
                        let wanted = clamp_timeline(size + pointer - ev.client_y() as f64, window);
                        s.nudge += wanted - now;
                    }
                });
            }
            on:pointerup=move |_| { if start.get_untracked().is_some() { start.set(None); remember(); } }
            on:dblclick=move |_| {
                sizes.update(|s| match side {
                    Side::Left => s.left = None,
                    Side::Right => s.right = None,
                    Side::Top => s.nudge = 0.0,
                });
                remember();
            }></i>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panels_keep_to_their_limits() {
        assert_eq!(clamp_side(Side::Left, 100.0), 220.0);
        assert_eq!(clamp_side(Side::Left, 900.0), 480.0);
        assert_eq!(clamp_side(Side::Right, 900.0), 400.0);
    }

    #[test]
    fn the_timeline_keeps_between_240_and_70_percent() {
        assert_eq!(clamp_timeline(100.0, 900.0), 240.0);
        assert_eq!(clamp_timeline(800.0, 900.0), 630.0);
        assert_eq!(clamp_timeline(300.0, 900.0), 300.0);
    }

    #[test]
    fn only_what_was_moved_is_written_to_the_style() {
        assert_eq!(Sizes::default().css(), "");
        let moved = Sizes {
            left: Some(320.0),
            right: None,
            nudge: 40.0,
        };
        assert_eq!(moved.css(), "--left: 320px; --nudge: 40px; ");
    }
}
