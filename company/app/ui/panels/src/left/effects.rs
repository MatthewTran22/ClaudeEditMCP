//! The Effects tab: click one to put it at the playhead, or drag it onto the timeline.

use editor_ui_state::placing::{EffectSample, add_item, freeze_at};
use editor_ui_state::{Carried, editor};
use leptos::prelude::*;

use super::Local;

/// The drawing of a freeze frame: three bars that stand still.
const FREEZE: &str = "M2 23V5h14v18M22 23V5h14v18M42 23V5h14v18";

fn add_effect(sample: EffectSample) {
    let e = editor();
    let t = e.timeline.get_untracked();
    let (what, length) = sample.what(&t);
    super::add_and_choose(
        sample.name(),
        vec![add_item(&t, what, length, e.playhead.get_untracked())],
    );
}

#[component]
pub fn EffectsTab() -> impl IntoView {
    let e = editor();
    let local = expect_context::<Local>();
    // An effect shapes footage: without any there is nothing to put it on.
    let footage = move || e.timeline.read().main.iter().any(|c| c.is_live());
    let tile = move |sample: EffectSample| {
        view! {
            <button
                class="sample"
                disabled=move || !footage()
                title=move || if footage() { "Click to add at the playhead, or drag onto the timeline" } else { "Add a video first" }
                on:click=move |_| if !local.carry.was_carrying() { add_effect(sample) }
                on:pointerdown=move |ev| {
                    let (what, length) = sample.what(&e.timeline.read_untracked());
                    local.carry.arm(&ev, Carried::Item { what, length }, sample.name().to_string());
                }
            >
                <svg class="ramp" viewBox="0 0 60 28"><path d=sample.drawing()/></svg>
                <span class="cap">{sample.name()}</span>
            </button>
        }
    };
    // Freezing cuts the footage under the playhead, so it can only be clicked, not dropped.
    let freeze = move || {
        view! {
            <button
                class="sample"
                disabled=move || !footage()
                title="Hold the picture under the playhead for a second"
                on:click=move |_| {
                    let t = e.timeline.get_untracked();
                    match freeze_at(&t, e.playhead.get_untracked()) {
                        Some(command) => e.edit("Freeze frame", vec![command]),
                        None => e.report("Put the playhead on a video to freeze a frame."),
                    }
                }
            >
                <svg class="ramp" viewBox="0 0 60 28"><path d=FREEZE/></svg>
                <span class="cap">"Freeze frame"</span>
            </button>
        }
    };
    view! {
        <div class="scroll">
            <div class="sect"><h3>"Zoom"</h3><div class="samples fx">{EffectSample::ZOOMS.map(tile)}</div></div>
            <div class="sect"><h3>"Moment"</h3><div class="samples fx">{freeze()}{EffectSample::MOMENTS.map(tile)}</div></div>
            <div class="sect"><h3>"Look"</h3><div class="samples fx">{EffectSample::LOOKS.map(tile)}</div></div>
        </div>
    }
}
