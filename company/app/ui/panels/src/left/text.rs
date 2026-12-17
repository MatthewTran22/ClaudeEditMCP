//! The Text tab: text to add, and the settings for the captions of this edit.

use editor_core::*;
use editor_messages::address;
use editor_ui_kit::{Choice, Dropdown, Icon, Picture, Row, SliderRow, TickBox};
use editor_ui_state::placing::{TextSample, add_item};
use editor_ui_state::{Carried, editor};
use leptos::prelude::*;

use super::Local;

/// A small picture of what is under the playhead, behind the samples, so that they look as they will.
pub(super) fn backdrop() -> String {
    let e = editor();
    let t = e.timeline.get_untracked();
    let under = e
        .layout
        .read_untracked()
        .footage_at(&t, e.playhead.get_untracked());
    under
        .and_then(|(clip, at)| Some((t.clip(clip)?.media()?, at)))
        .map(|(media, at)| format!("background-image:url({})", address::still(media, at, 200)))
        .unwrap_or_default()
}

const LOOKS: [(&str, &str, CaptionLook); 3] = [
    ("Clean", "clean", CaptionLook::Clean),
    ("Bold", "bold", CaptionLook::Bold),
    ("Highlight word", "highlight", CaptionLook::HighlightWord),
];
const PLACES: [(&str, &str, CaptionPlace); 3] = [
    ("Low", "low", CaptionPlace::Low),
    ("Middle", "middle", CaptionPlace::Middle),
    ("High", "high", CaptionPlace::High),
];

fn captions_command(to: CaptionStyle) -> Command {
    Command::ChangeTimeline {
        timeline: editor().open_timeline.get_untracked(),
        to: TimelineChange {
            captions: Some(to),
            ..TimelineChange::default()
        },
    }
}

fn add_sample(sample: TextSample) {
    let e = editor();
    let t = e.timeline.get_untracked();
    let (what, length) = sample.what(&t);
    super::add_and_choose(
        "Add text",
        vec![add_item(&t, what, length, e.playhead.get_untracked())],
    );
}

#[component]
pub fn TextTab() -> impl IntoView {
    let e = editor();
    let local = expect_context::<Local>();
    let back = backdrop();
    let style = move || e.timeline.read().captions.clone();

    // A change to the captions: one step. A slider shows it while it moves.
    let change = move |edit: fn(&mut CaptionStyle, f64), title: &'static str| {
        move |v: f64| {
            let mut next = style();
            edit(&mut next, v);
            e.edit(title, vec![captions_command(next)]);
        }
    };
    let slide = move |edit: fn(&mut CaptionStyle, f64), title: &'static str| {
        let step = move |v: f64| {
            let mut next = style();
            edit(&mut next, v);
            captions_command(next)
        };
        (
            move |v: f64| {
                let _ = e.preview_drag(&[step(v)]);
            },
            move |v: f64| e.finish_drag(title, vec![step(v)]),
        )
    };
    let size = |s: &mut CaptionStyle, v: f64| s.size_percent = v as u16;
    let words = |s: &mut CaptionStyle, v: f64| s.words = v as u8;
    let (size_move, size_done) = slide(size, "Caption size");
    let (words_move, words_done) = slide(words, "Words at once");
    let _ = change;

    view! {
        <div class="scroll">
            <div class="bar add-text">
                <button class="b box" title="Add text" on:click=move |_| add_sample(TextSample::Plain)>
                    <Picture icon=Icon::Plus/>"Add text"
                </button>
            </div>
            <div class="sect">
                <div class="samples">
                    {TextSample::ALL.map(|sample| {
                        let (what, length) = sample.what(&e.timeline.read_untracked());
                        view! {
                            <button
                                class=format!("sample text-{}", sample.name().replace(' ', "-").to_lowercase())
                                style=back.clone()
                                on:click=move |_| if !local.carry.was_carrying() { add_sample(sample) }
                                on:pointerdown=move |ev| local.carry.arm(&ev, Carried::Item { what: what.clone(), length }, sample.name().to_string())
                            >
                                <span class="sample-text">{if sample == TextSample::BigWord { "TOKYO" } else { "Tokyo" }}</span>
                                <span class="cap">{sample.name()}</span>
                            </button>
                        }
                    })}
                </div>
            </div>
            <div class="sect">
                <h3>"Captions"</h3>
                <Row label="Show">
                    <TickBox checked=Signal::derive(move || style().on) label="Show captions" on_change=move |on: bool| {
                        e.edit("Captions", vec![captions_command(CaptionStyle { on, ..style() })]);
                    }/>
                </Row>
                <Row label="Style">
                    <Dropdown
                        options=LOOKS.iter().map(|(n, v, _)| (n.to_string(), v.to_string())).collect()
                        value=Signal::derive(move || LOOKS.iter().find(|(_, _, l)| *l == style().look).map(|(_, v, _)| v.to_string()).unwrap_or_default())
                        label="Caption style"
                        on_pick=move |v: String| {
                            if let Some((_, _, look)) = LOOKS.iter().find(|(_, key, _)| *key == v) {
                                e.edit("Caption style", vec![captions_command(CaptionStyle { look: *look, ..style() })]);
                            }
                        }/>
                </Row>
                <Row label="Place">
                    <Choice
                        options=PLACES.iter().map(|(n, v, _)| (n.to_string(), v.to_string())).collect()
                        value=Signal::derive(move || PLACES.iter().find(|(_, _, p)| *p == style().place).map(|(_, v, _)| v.to_string()).unwrap_or_default())
                        label="Caption place"
                        on_pick=move |v: String| {
                            if let Some((_, _, place)) = PLACES.iter().find(|(_, key, _)| *key == v) {
                                e.edit("Caption place", vec![captions_command(CaptionStyle { place: *place, ..style() })]);
                            }
                        }/>
                </Row>
                <SliderRow label="Size" value=Signal::derive(move || f64::from(style().size_percent)) min=50.0 max=200.0 step=5.0 unit="%" default=100.0
                    on_start=move || e.begin_drag() on_move=size_move on_done=size_done on_cancel=move || e.finish_drag("", Vec::new())/>
                <SliderRow label="Words at once" value=Signal::derive(move || f64::from(style().words)) min=1.0 max=7.0 step=1.0 default=5.0
                    on_start=move || e.begin_drag() on_move=words_move on_done=words_done on_cancel=move || e.finish_drag("", Vec::new())/>
            </div>
        </div>
    }
}
