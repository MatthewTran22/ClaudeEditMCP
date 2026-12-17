use editor_core::{Command, Frames, Shape, TimelineChange};
use editor_messages::{ImportTo, Request};
use editor_ui_kit::{Icon, Picture, times::exact};
use editor_ui_player::{Stage, play_or_pause};
use editor_ui_state::editor;
use leptos::prelude::*;

use super::kit::Local;
use super::say;

/// Width and height of a shape, for the frame of the picture.
fn ratio(shape: Shape) -> (u32, u32) {
    match shape {
        Shape::Wide => (16, 9),
        Shape::Tall => (9, 16),
        Shape::Square => (1, 1),
        Shape::Portrait => (4, 5),
    }
}

/// The frame around the picture: what is shown, the controls under it and the notes over it. The
/// picture inside `Stage` is the player's.
#[component]
pub fn Preview() -> impl IntoView {
    let e = editor();
    let local = Local::get();
    let empty = move || e.project.read().media.is_empty();
    let shape = move || e.timeline.read().shape;
    let frame = move || {
        let (w, h) = ratio(shape());
        format!("--w: {w}; --h: {h}")
    };
    let rate = move || e.timeline.read().rate;
    // In the raw part the time is the recording's own; in the reel it is the video's.
    let time = move || match e.raw_at.get() {
        Some(at) => format!("Raw {}", say::clock_seconds(at.at.seconds())),
        None => exact(e.playhead.get(), rate()),
    };
    let lengths = move || {
        let reel = e.layout.read().length.seconds(rate());
        say::reel_line(reel, e.timeline.read().raw_left().seconds())
    };
    let starts = move || {
        let layout = e.layout.read();
        let mut all: Vec<Frames> = layout.clips.iter().map(|c| c.from).collect();
        all.push(layout.length);
        all
    };
    let go_to = move |previous: bool| {
        let (before, after) = say::neighbour_joins(&starts(), e.playhead.get_untracked());
        if let Some(to) = if previous { before } else { after } {
            e.seek(to);
        }
    };
    // A file that is not where the project left it: the picture says so in the same words as the lane.
    let missing = move || {
        let at = e.playhead.get();
        let clip = e.layout.read().clip_at(at).copied()?;
        let media = e.timeline.read().clip(clip.id)?.media()?;
        e.media.read().get(&media).filter(|m| m.missing)?;
        let project = e.project.read();
        Some(format!("Missing: {}", project.media(media)?.name))
    };
    let source_name = move || {
        let source = e.source.get()?;
        e.project.read().media(source.media).map(|m| m.name.clone())
    };
    let add_files = move |_| {
        e.send(Request::PickFiles {
            to: ImportTo::Smart {
                timeline: e.open_timeline.get_untracked(),
            },
        })
    };
    view! {
        <main id="preview" class:full=move || local.full.get()>
            <Show when=move || e.before.read().is_some()><div id="before">"Before Claude"</div></Show>
            {move || source_name().map(|name| view! {
                <div id="source"><span>{format!("Source: {name}")}</span>
                    <button class="b" title="Back to edit (Esc)" on:click=move |_| e.source.set(None)>"Back to edit"</button></div>
            })}
            <div id="view">
                <div id="stage" style=frame>
                    <Stage/>
                    <Show when=move || e.raw_at.read().is_some()><div id="rawtag">"Raw footage"</div></Show>
                    {move || missing().map(|text| view! { <div id="gone">{text}</div> })}
                    <Show when=empty>
                        <div id="nothing"><b>"Drop a video here"</b><span>"Video, pictures or sound. Ctrl+V pastes."</span>
                            <button class="b box" on:click=add_files>"Add files"</button></div>
                    </Show>
                </div>
            </div>
            <div id="play">
                <div class="time">{time}
                    <span>"/ " {move || lengths().0}</span>
                    {move || lengths().1.map(|raw| view! { <span class="raw">{raw}</span> })}
                </div>
                <div class="mid">
                    <button class="b icon go" title="Previous join (Up)" aria-label="Previous join" disabled=empty on:click=move |_| go_to(true)><Picture icon=Icon::PreviousJoin/></button>
                    <button class="b icon go" title="Play (Space)" aria-label="Play" disabled=empty on:click=move |_| play_or_pause()>
                        {move || view! { <Picture icon=if e.playing.get() { Icon::Pause } else { Icon::Play }/> }}
                    </button>
                    <button class="b icon go" title="Next join (Down)" aria-label="Next join" disabled=empty on:click=move |_| go_to(false)><Picture icon=Icon::NextJoin/></button>
                </div>
                <div class="end">
                    <select aria-label="Shape" title="Shape of the video" style="width: 64px" disabled=empty
                        on:change=move |ev| {
                            let to = match event_target_value(&ev).as_str() { "9:16" => Shape::Tall, "1:1" => Shape::Square, "4:5" => Shape::Portrait, _ => Shape::Wide };
                            e.edit("Change shape", vec![Command::ChangeTimeline { timeline: e.open_timeline.get_untracked(), to: TimelineChange { shape: Some(to), ..Default::default() } }]);
                        }>
                        {[(Shape::Wide, "16:9"), (Shape::Tall, "9:16"), (Shape::Square, "1:1"), (Shape::Portrait, "4:5")].into_iter().map(|(s, label)| view! {
                            <option selected=move || shape() == s>{label}</option>
                        }).collect_view()}
                    </select>
                    <Picture icon=Icon::Volume/>
                    <input type="range" aria-label="Volume of the preview" title="Volume of the preview. Not saved, not exported." min="0" max="100"
                        prop:value=move || e.listening_volume.get().to_string()
                        style=move || format!("--at: {}%", e.listening_volume.get())
                        on:input=move |ev| e.listening_volume.set(event_target_value(&ev).parse().unwrap_or(80))/>
                    <button class="b icon" title="Full window (F)" aria-label="Full window" aria-pressed=move || local.full.get().to_string()
                        on:click=move |_| local.full.update(|f| *f = !*f)><Picture icon=Icon::FullWindow/></button>
                </div>
            </div>
        </main>
    }
}
