//! Space, J, K and L, from UX.md 7.4. They belong to the player wherever the focus is, except in a field
//! someone types in. Space never presses the button that has the focus: in an editor it plays.

use editor_ui_kit::typing;
use editor_ui_kit::on_window;
use editor_ui_state::Editor;
use leptos::ev;
use leptos::prelude::*;

use crate::player;

/// The fastest J and L go, either way.
const FASTEST: f64 = 8.0;

/// What J, K or L make of playing at `speed`: whether it plays, and how fast. Pressing the same way
/// again doubles the speed; the other way starts at normal speed.
pub fn shuttle(key: &str, playing: bool, speed: f64) -> Option<(bool, f64)> {
    match key {
        "k" => Some((false, 1.0)),
        "l" if playing && speed > 0.0 => Some((true, (speed * 2.0).min(FASTEST))),
        "l" => Some((true, 1.0)),
        "j" if playing && speed < 0.0 => Some((true, (speed * 2.0).max(-FASTEST))),
        "j" => Some((true, -1.0)),
        _ => None,
    }
}

pub fn install(e: Editor) {
    on_window(ev::keydown, move |k| {
        if typing(&k) || k.ctrl_key() || k.meta_key() || k.alt_key() {
            return;
        }
        let key = k.key().to_lowercase();
        if key == " " {
            k.prevent_default();
            // Held down, Space would start and stop many times a second.
            if !k.repeat() {
                play_or_pause(e);
            }
        } else if let Some((playing, speed)) = shuttle(
            &key,
            e.playing.get_untracked(),
            e.play_speed.get_untracked(),
        ) {
            k.prevent_default();
            if playing {
                play(e, speed);
            } else {
                e.playing.set(false);
                e.play_speed.set(1.0);
            }
        }
    });
}

pub fn play_or_pause(e: Editor) {
    if e.playing.get_untracked() {
        e.playing.set(false);
        e.play_speed.set(1.0);
        e.play_until.set(None);
    } else {
        play(e, 1.0);
    }
}

fn play(e: Editor, speed: f64) {
    if speed == 1.0 {
        player::unlock_audio();
    }
    e.play_until.set(None);
    e.play_speed.set(speed);
    let from_raw = (speed > 0.0 && e.raw_at.get_untracked().is_none())
        .then(|| {
            let length = e.layout.read_untracked().length;
            crate::pure::raw_to_play(&e.timeline.get_untracked(), length)
        })
        .flatten();
    if let Some((media, at)) = from_raw {
        // Nothing in the reel yet, only the recording: Play shows the recording, not a black stage.
        e.seek_raw(media, at);
    } else if speed > 0.0
        && e.raw_at.get_untracked().is_none()
        && e.playhead.get_untracked() >= e.layout.read_untracked().length
    {
        // Forward at the very end starts again from the beginning, in the reel.
        e.seek(Default::default());
    }
    // Already playing: a new speed starts the run again from where the playhead is.
    if e.playing.get_untracked() {
        e.jumps.update(|n| *n += 1);
    }
    e.playing.set(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn j_k_and_l_shuttle() {
        assert_eq!(shuttle("l", false, 1.0), Some((true, 1.0)));
        assert_eq!(shuttle("l", true, 1.0), Some((true, 2.0)));
        assert_eq!(shuttle("l", true, 8.0), Some((true, 8.0)));
        assert_eq!(shuttle("j", true, 2.0), Some((true, -1.0)));
        assert_eq!(shuttle("j", true, -1.0), Some((true, -2.0)));
        assert_eq!(shuttle("l", true, -4.0), Some((true, 1.0)));
        assert_eq!(shuttle("k", true, 4.0), Some((false, 1.0)));
        assert_eq!(shuttle("x", true, 1.0), None);
    }
}
