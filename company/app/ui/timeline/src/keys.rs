//! Keys of the timeline, from UX.md 7.4. The player owns Space, J, K and L. Letters do nothing while
//! someone types.

use editor_core::Frames;
use editor_ui_state::{Selection, editor};
use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::actions;
use crate::mouse::{self, Parts};

fn typing(ev: &web_sys::KeyboardEvent) -> bool {
    ev.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
        .is_some_and(|el| {
            matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                || el.is_content_editable()
        })
}

pub fn install(parts: Parts) {
    // A window listener runs outside the component, where `editor()` finds nothing: go back in.
    let owner = Owner::current().expect("the timeline has an owner");
    window_event_listener(ev::keydown, move |ev| owner.with(|| on_key(ev, parts)));
}

fn on_key(ev: web_sys::KeyboardEvent, parts: Parts) {
    {
        if typing(&ev) {
            return;
        }
        let e = editor();
        let (ctrl, shift) = (ev.ctrl_key() || ev.meta_key(), ev.shift_key());
        let key = ev.key();
        let handled = match (ctrl, key.to_lowercase().as_str()) {
            (false, "e") => {
                actions::add_to_reel();
                true
            }
            (false, "delete" | "backspace") => {
                actions::delete(shift);
                true
            }
            (true, "b" | "k") => {
                actions::split();
                true
            }
            (false, "q") => {
                actions::remove_side(true);
                true
            }
            (false, "w") => {
                actions::remove_side(false);
                true
            }
            (true, "a") => {
                actions::select_all();
                true
            }
            (true, "=" | "+") => {
                actions::zoom_in();
                true
            }
            (true, "-") => {
                actions::zoom_out();
                true
            }
            (false, "z") if shift => {
                actions::zoom_fit();
                true
            }
            (false, "n") => {
                e.snap.update(|s| *s = !*s);
                true
            }
            (false, "home") => {
                e.seek(Frames::ZERO);
                true
            }
            (false, "end") => {
                e.seek(e.layout.get_untracked().length);
                true
            }
            (false, "arrowleft" | "arrowright") => {
                let rate = e.timeline.get_untracked().rate;
                let step = if shift {
                    (rate.frames / rate.seconds).max(1)
                } else {
                    1
                };
                let sign = if key == "ArrowLeft" { -1 } else { 1 };
                e.seek(Frames(e.playhead.get_untracked().0 + sign * step));
                true
            }
            (false, "arrowup") => {
                actions::step_join(false);
                true
            }
            (false, "arrowdown") => {
                actions::step_join(true);
                true
            }
            (false, "escape") => {
                if !mouse::cancel(parts) && !parts.menus.is_open() {
                    e.selection.set(Selection::default());
                }
                true
            }
            _ => false,
        };
        if handled {
            ev.prevent_default();
        }
    }
}
