//! The right panel: Details for what is chosen, and Changes for what Claude did.

use editor_core::review::RowKind;
use editor_core::{ClipChange, Command, Frames, Shape, TimelineChange, What};
use editor_messages::{Reply, Request};
use editor_ui_kit::{Icon, Picture, SliderRow, times::clock};
use editor_ui_state::{Tab, editor};
use leptos::prelude::*;
use std::sync::Arc;

use super::kit::take_back;
use super::say;

#[component]
pub fn RightPanel() -> impl IntoView {
    let e = editor();
    let has_claude = move || e.assistant.read().is_some();
    // Without Claude there is no Changes tab, so Details is always the one shown.
    let tab = move || {
        if has_claude() {
            e.right_tab.get()
        } else {
            Tab::Details
        }
    };
    view! {
        <aside id="right" class="panel">
            <div class="tabs" role="tablist">
                <button role="tab" aria-selected=move || (tab() == Tab::Details).to_string() on:click=move |_| e.right_tab.set(Tab::Details)>"Details"</button>
                <Show when=has_claude>
                    <button role="tab" aria-selected=move || (tab() == Tab::Changes).to_string() on:click=move |_| e.right_tab.set(Tab::Changes)>
                        "Changes" <Show when=move || !e.review.read().is_empty()><span class="num">{move || e.review.read().len()}</span></Show>
                    </button>
                </Show>
            </div>
            {move || match tab() {
                Tab::Details => view! { <Details/> }.into_any(),
                Tab::Changes => view! { <Changes/> }.into_any(),
            }}
        </aside>
    }
}

// ---------------------------------------------------------------- controls

/// A number that can be dragged with a slider, typed, or put back by a double-click. A drag is one
/// undo step: it is shown with `preview_drag` and done once, on letting go.
#[component]
fn Slide(
    label: &'static str,
    min: f64,
    max: f64,
    step: f64,
    unit: &'static str,
    default: f64,
    value: Signal<f64>,
    /// The commands for a value, or none when there is nothing to change.
    make: impl Fn(f64) -> Vec<Command> + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let e = editor();
    let title = format!("Change {}", label.to_lowercase());
    // One undo step for a whole drag; a typed value or a reset is a drag of one move.
    view! {
        <SliderRow label=label value min max step unit default
            on_start=move || e.begin_drag()
            on_move=move |v| { let _ = e.preview_drag(&make(v)); }
            on_done=move |v| e.finish_drag(&title, make(v))
            on_cancel=move || e.finish_drag("", Vec::new())/>
    }
}

#[component]
fn Section(#[prop(optional)] heading: Option<&'static str>, children: Children) -> impl IntoView {
    view! { <div class="sect">{heading.map(|h| view! { <h3>{h}</h3> })}{children()}</div> }
}

// ----------------------------------------------------------------- details

#[component]
fn Details() -> impl IntoView {
    let e = editor();
    view! {
        <div class="scroll">
            {move || {
                let s = e.selection.get();
                let t = e.timeline.get();
                let clips = s.clips.iter().filter(|id| t.clip(**id).is_some_and(|c| c.cut.is_none())).count();
                if clips > 0 { view! { <ClipDetails/> }.into_any() }
                else if !s.cuts.is_empty() { view! { <CutDetails/> }.into_any() }
                else if let Some(item) = s.items.first().copied() { view! { <ItemDetails item=item/> }.into_any() }
                else if s.caption.is_some() { view! { <super::caption::CaptionDetails/> }.into_any() }
                else if s.raw.is_some() { view! { <super::caption::RawRangeDetails/> }.into_any() }
                else if let Some(whole) = s.whole { view! { <super::caption::WholeDetails whole=whole/> }.into_any() }
                else { view! { <EditDetails/> }.into_any() }
            }}
        </div>
    }
}

/// Nothing is chosen: the edit itself.
#[component]
fn EditDetails() -> impl IntoView {
    let e = editor();
    let id = move || e.open_timeline.get();
    let change = move |to: TimelineChange| vec![Command::ChangeTimeline { timeline: id(), to }];
    let name = move || e.timeline.read().name.clone();
    let shape = move || e.timeline.read().shape;
    let volume = Signal::derive(move || e.timeline.read().volume as f64);
    let length = move || {
        let t = e.timeline.get();
        say::clock_seconds(e.layout.read().length.seconds(t.rate))
    };
    view! {
        <Section>
            <div class="row"><label>"Name"</label>
                <input class="value left wide" aria-label="Edit name" prop:value=name
                    on:change=move |ev| {
                        let new = event_target_value(&ev).trim().to_string();
                        if !new.is_empty() { e.edit("Rename edit", vec![Command::RenameTimeline { timeline: id(), name: new }]) }
                    }/></div>
            <div class="row"><label>"Shape"</label>
                <div class="choice wide">
                    {[(Shape::Wide, "16:9"), (Shape::Tall, "9:16"), (Shape::Square, "1:1"), (Shape::Portrait, "4:5")].into_iter().map(|(s, label)| view! {
                        <button aria-pressed=move || (shape() == s).to_string()
                            on:click=move |_| e.edit("Change shape", change(TimelineChange { shape: Some(s), ..Default::default() }))>{label}</button>
                    }).collect_view()}
                </div></div>
            <Slide label="Volume" min=0.0 max=200.0 step=1.0 unit="%" default=100.0 value=volume
                make=move |v| change(TimelineChange { volume: Some(v as u16), ..Default::default() })/>
            <div class="row"><span class="lab">"Length"</span><span class="num wide">{length}</span></div>
        </Section>
        <Show when=move || e.project.read().media.is_empty()><p class="none">"Choose something on the timeline to change it."</p></Show>
    }
}

#[component]
fn ClipDetails() -> impl IntoView {
    let e = editor();
    let chosen = move || {
        let s = e.selection.read();
        let t = e.timeline.read();
        s.clips
            .iter()
            .filter_map(|id| t.clip(*id))
            .filter(|c| c.cut.is_none())
            .map(|c| c.id)
            .collect::<Vec<_>>()
    };
    let first = move || {
        let t = e.timeline.read();
        chosen().first().and_then(|id| t.clip(*id).cloned())
    };
    let change = move |to: ClipChange| {
        vec![Command::ChangeClips {
            clips: chosen(),
            to,
        }]
    };
    let seconds = move |frames: Frames| frames.seconds(e.timeline.read().rate);
    let frames = move |s: f64| Frames::from_seconds(s, e.timeline.read().rate);
    let volume = Signal::derive(move || first().map_or(100.0, |c| c.volume as f64));
    let speed = Signal::derive(move || first().map_or(100.0, |c| c.speed_percent as f64) / 100.0);
    let fade_in = Signal::derive(move || first().map_or(0.0, |c| seconds(c.fade_in)));
    let fade_out = Signal::derive(move || first().map_or(0.0, |c| seconds(c.fade_out)));
    let muted = move || first().is_some_and(|c| c.muted);
    let name = move || match chosen().len() {
        1 => first()
            .and_then(|c| c.media())
            .and_then(|m| e.project.read().media(m).map(|m| m.name.clone()))
            .unwrap_or_else(|| "Clip".into()),
        n => format!("{n} clips"),
    };
    view! {
        <div class="thing"><i class="kind" style="background: var(--video)"></i><div><div class="name">{name}</div>
            <div class="meta">{move || first().map(|c| say::clock_seconds(seconds(c.length))).unwrap_or_default()}</div></div></div>
        <Section heading="Sound">
            <Slide label="Volume" min=0.0 max=200.0 step=1.0 unit="%" default=100.0 value=volume
                make=move |v| change(ClipChange { volume: Some(v as u16), ..Default::default() })/>
            <div class="row"><label for="mute">"Mute"</label>
                <input id="mute" type="checkbox" class="check" prop:checked=muted
                    on:change=move |ev| e.edit("Mute", change(ClipChange { muted: Some(event_target_checked(&ev)), ..Default::default() }))/></div>
        </Section>
        <Section heading="Time">
            <Slide label="Speed" min=0.25 max=4.0 step=0.05 unit="x" default=1.0 value=speed
                make=move |v| change(ClipChange { speed_percent: Some((v * 100.0).round() as u32), ..Default::default() })/>
            <Slide label="Fade in" min=0.0 max=5.0 step=0.1 unit=" s" default=0.0 value=fade_in
                make=move |v| change(ClipChange { fade_in: Some(frames(v)), ..Default::default() })/>
            <Slide label="Fade out" min=0.0 max=5.0 step=0.1 unit=" s" default=0.0 value=fade_out
                make=move |v| change(ClipChange { fade_out: Some(frames(v)), ..Default::default() })/>
        </Section>
    }
}

/// A cut mark: what was taken out, by whom and why, and the way back.
#[component]
fn CutDetails() -> impl IntoView {
    let e = editor();
    let pieces = move || {
        let t = e.timeline.read();
        e.selection
            .read()
            .cuts
            .iter()
            .filter_map(|id| t.clip(*id).cloned())
            .filter(|c| c.cut.is_some())
            .collect::<Vec<_>>()
    };
    let total = move || pieces().iter().map(|c| c.length.0).sum::<i64>();
    let note = move || pieces().first().and_then(|c| c.cut.clone());
    view! {
        <div class="thing"><i class="kind" style="background: var(--claude)"></i><div>
            <div class="name">{move || format!("Cut {}", say::clock_seconds(Frames(total()).seconds(e.timeline.read().rate)))}</div>
            <div class="meta">{move || note().map(|n| format!("{}: {}", if n.by == editor_core::Author::Claude { "Claude" } else { "You" }, n.why)).unwrap_or_default()}</div></div></div>
        <Section>
            <button class="b box" on:click=move |_| {
                let clips = pieces().iter().map(|c| c.id).collect();
                e.edit("Bring back", vec![Command::BringBack { clips }]);
            }><Picture icon=Icon::BringBack/>"Bring back"</button>
        </Section>
    }
}

/// Text, sound and pictures on the other lanes. Only what every kind shares and what is easy to say.
#[component]
fn ItemDetails(item: editor_core::ItemId) -> impl IntoView {
    let e = editor();
    let current = move || e.timeline.read().item(item).cloned();
    let change = move |f: Box<dyn Fn(&mut editor_core::Item)>| {
        current()
            .map(|mut i| {
                f(&mut i);
                vec![Command::ChangeItem { item: i }]
            })
            .unwrap_or_default()
    };
    let volume = Signal::derive(move || match current().map(|i| i.what) {
        Some(What::Sound { volume, .. } | What::Picture { volume, .. }) => volume as f64,
        _ => 100.0,
    });
    // A still picture has no sound; a gif or a second video on top may.
    let sound = move || match current().map(|i| i.what) {
        Some(What::Sound { .. }) => true,
        Some(What::Picture { media, .. }) => e
            .project
            .read()
            .media(media)
            .is_some_and(|m| m.kind.has_sound()),
        _ => false,
    };
    // Where a picture or a text sits, as in the mock's Picture section.
    let place = move || match current().map(|i| i.what) {
        Some(What::Picture { place, .. } | What::Text { place, .. }) => Some(place),
        _ => None,
    };
    let change_place = move |f: fn(&mut editor_core::Place, f32), v: f64| {
        change(Box::new(move |i: &mut editor_core::Item| {
            if let What::Picture { place, .. } | What::Text { place, .. } = &mut i.what {
                f(place, v as f32);
            }
        }))
    };
    let placed = move |get: fn(&editor_core::Place) -> f32, otherwise: f64| {
        Signal::derive(move || place().map_or(otherwise, |p| get(&p) as f64))
    };
    let words = move || match current().map(|i| i.what) {
        Some(What::Text { text, .. }) => Some(text),
        _ => None,
    };
    let title = move || match current().map(|i| i.what) {
        Some(What::Text { .. }) => "Title".to_string(),
        Some(What::Sound { .. }) => "Sound".to_string(),
        Some(What::Picture { .. }) => "Picture".to_string(),
        Some(what) => editor_ui_state::placing::effect_name(&what),
        None => String::new(),
    };
    let seconds = move |frames: Frames| frames.seconds(e.timeline.read().rate);
    let frames = move |s: f64| Frames::from_seconds(s, e.timeline.read().rate);
    let length = move || {
        let t = e.timeline.read();
        editor_core::lay_out(&t)
            .item(item)
            .map(|placed| say::clock_seconds((placed.to - placed.from).seconds(t.rate)))
            .unwrap_or_default()
    };
    // A zoom: how far, and how long it takes to come and to go.
    let zoom = move || match current().map(|i| i.what) {
        Some(What::Zoom {
            amount,
            arrive,
            leave,
            ..
        }) => Some((amount as f64, seconds(arrive), seconds(leave))),
        _ => None,
    };
    // Which of the three a slider changes: 0 how far, 1 coming in, 2 going out.
    let change_zoom = move |part: u8, v: f64| {
        change(Box::new(move |i: &mut editor_core::Item| {
            if let What::Zoom {
                amount,
                arrive,
                leave,
                ..
            } = &mut i.what
            {
                match part {
                    0 => *amount = v as f32,
                    1 => *arrive = frames(v),
                    _ => *leave = frames(v),
                }
            }
        }))
    };
    let strength = move || match current().map(|i| i.what) {
        Some(What::Flash { strength } | What::Shake { strength }) => Some(strength as f64 * 100.0),
        _ => None,
    };
    view! {
        <div class="thing"><i class="kind" style="background: var(--text-2)"></i><div><div class="name">{title}</div>
            <div class="meta">{length}</div></div></div>
        <Show when=move || place().is_some()>
            <Section heading="Picture">
                <Slide label="Size" min=5.0 max=100.0 step=1.0 unit="%" default=50.0
                    value=placed(|p| p.width * 100.0, 50.0)
                    make=move |v| change_place(|p, v| p.width = v / 100.0, v)/>
                <Slide label="Across" min=0.0 max=100.0 step=1.0 unit="%" default=50.0
                    value=placed(|p| p.x * 100.0, 50.0)
                    make=move |v| change_place(|p, v| p.x = v / 100.0, v)/>
                <Slide label="Down" min=0.0 max=100.0 step=1.0 unit="%" default=50.0
                    value=placed(|p| p.y * 100.0, 50.0)
                    make=move |v| change_place(|p, v| p.y = v / 100.0, v)/>
                <Slide label="Turn" min=-180.0 max=180.0 step=1.0 unit="°" default=0.0
                    value=placed(|p| p.turn, 0.0)
                    make=move |v| change_place(|p, v| p.turn = v, v)/>
                <Slide label="See-through" min=0.0 max=100.0 step=1.0 unit="%" default=0.0
                    value=placed(|p| (1.0 - p.opacity) * 100.0, 0.0)
                    make=move |v| change_place(|p, v| p.opacity = 1.0 - v / 100.0, v)/>
            </Section>
        </Show>
        <Show when=move || zoom().is_some()>
            <Section heading="Zoom">
                <Slide label="Amount" min=1.0 max=3.0 step=0.05 unit="x" default=1.5
                    value=Signal::derive(move || zoom().map_or(1.5, |z| z.0))
                    make=move |v| change_zoom(0, v)/>
                <Slide label="Comes in" min=0.0 max=5.0 step=0.1 unit=" s" default=0.0
                    value=Signal::derive(move || zoom().map_or(0.0, |z| z.1))
                    make=move |v| change_zoom(1, v)/>
                <Slide label="Goes out" min=0.0 max=5.0 step=0.1 unit=" s" default=0.0
                    value=Signal::derive(move || zoom().map_or(0.0, |z| z.2))
                    make=move |v| change_zoom(2, v)/>
            </Section>
        </Show>
        <Show when=move || strength().is_some()>
            <Section heading="Effect">
                <Slide label="Strength" min=0.0 max=100.0 step=1.0 unit="%" default=80.0
                    value=Signal::derive(move || strength().unwrap_or(80.0))
                    make=move |v| change(Box::new(move |i: &mut editor_core::Item| match &mut i.what {
                        What::Flash { strength } | What::Shake { strength } => *strength = (v / 100.0) as f32,
                        _ => {}
                    }))/>
            </Section>
        </Show>
        {move || words().map(|text| view! {
            <Section><textarea aria-label="Words" prop:value=text
                on:change=move |ev| {
                    let new = event_target_value(&ev);
                    e.edit("Change text", change(Box::new(move |i: &mut editor_core::Item| if let What::Text { text, .. } = &mut i.what { *text = new.clone(); })));
                }></textarea></Section>
        })}
        <Show when=sound>
            <Section heading="Sound">
                <Slide label="Volume" min=0.0 max=200.0 step=1.0 unit="%" default=100.0 value=volume
                    make=move |v| change(Box::new(move |i: &mut editor_core::Item| match &mut i.what {
                        What::Sound { volume, .. } | What::Picture { volume, .. } => *volume = v as u16,
                        _ => {}
                    }))/>
            </Section>
        </Show>
        <Section>
            <button class="b box" on:click=move |_| e.edit("Delete", vec![Command::RemoveItems { items: vec![item] }])><Picture icon=Icon::Delete/>"Delete"</button>
        </Section>
    }
}

// ----------------------------------------------------------------- changes

#[component]
fn Changes() -> impl IntoView {
    let e = editor();
    let chosen = RwSignal::new(None::<editor_core::review::RowId>);
    let result = move || e.assistant.get().and_then(|a| a.result);
    let before = move || e.before.read().is_some();
    let show_before = move |_| {
        if before() {
            e.before.set(None);
            return;
        }
        leptos::task::spawn_local(async move {
            if let Some(Reply::Project(p)) = e.ask_or_tell(Request::BeforeClaude).await {
                e.before.set(Some(Arc::new(*p)));
            }
        });
    };
    // A switch that is left on would keep the timeline read only after the changes are gone.
    Effect::new(move |_| {
        if e.review.read().is_empty() {
            e.before.set(None)
        }
    });
    view! {
        <div class="sum">
            <p class="meta">{move || result().unwrap_or_else(|| format!("Claude made {} changes", e.review.read().len()))}</p>
            <div class="acts"><button class="b box" aria-pressed=move || before().to_string() on:click=show_before>"Show before"</button></div>
        </div>
        <div class="scroll">
            <Show when=move || e.review.read().is_empty()><p class="none">"Nothing to review. Claude's changes show up here."</p></Show>
            <For each=move || e.review.get() key=|r| (r.id, r.undone) let(row)>
                {
                    let (id, undone, kind) = (row.id, row.undone, row.kind);
                    let (at, length, timeline) = (row.at, row.length, row.timeline);
                    let rate = e.project.read_untracked().timeline(timeline).map(|t| t.rate).unwrap_or(editor_core::Rate::THIRTY);
                    // Two seconds before and after, on the clock of that edit.
                    let (back, ahead) = (Frames::from_seconds(2.0, rate), Frames::from_seconds(2.0, rate));
                    let play = move |_: leptos::ev::MouseEvent| {
                        chosen.set(Some(id));
                        e.open_timeline.set(timeline);
                        e.seek(Frames((at.0 - back.0).max(0)));
                        e.play_until.set(Some(Frames(at.0 + ahead.0 + if kind == RowKind::Cut { 0 } else { length.0 })));
                        e.playing.set(true);
                    };
                    let button = say::change_button(kind, undone);
                    view! {
                        <div class="change" class:on=move || chosen.get() == Some(id) class:undone=undone on:click=play>
                            <span class="at num">{clock(at, rate)}<Picture icon=Icon::Play/></span>
                            <div>
                                <div class="one" title=row.title.clone()>{row.title.clone()}</div>
                                {match (row.warning.clone(), row.words.is_empty()) {
                                    (Some(w), _) => {
                                        let tip = w.clone();
                                        view! { <div class="two warn" title=tip><Picture icon=Icon::Warning/><span>{w}</span></div> }.into_any()
                                    }
                                    (None, false) => view! { <div class="two">{format!("\u{201c}{}\u{201d}", row.words)}</div> }.into_any(),
                                    (None, true) => view! { <div class="two">{row.also.clone().unwrap_or_default()}</div> }.into_any(),
                                }}
                            </div>
                            <button class="act" on:click=move |ev| {
                                ev.stop_propagation();
                                e.send(if undone { Request::RedoChange { row: id } } else { Request::UndoChange { row: id } });
                            }>{button}</button>
                        </div>
                    }
                }
            </For>
        </div>
        <div class="foot">
            <button class="b" on:click=|_| take_back(Request::UndoAllByClaude { even_mine: false })>"Undo all"</button>
            <button class="b box" on:click=move |_| e.send(Request::KeepAll)>"Keep all"</button>
        </div>
    }
}
