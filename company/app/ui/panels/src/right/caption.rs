//! Details for a chosen caption, a chosen lane or a chosen part of the raw footage: what it is, its
//! words (for a caption) and the ways to take it away. The same things are on Delete and the right-click
//! menus, which all go through `editor_ui_timeline::remove`.

use editor_core::{LaneKind, MediaId};
use editor_ui_kit::{Icon, Picture};
use editor_ui_state::{Whole, editor};
use editor_ui_timeline::remove;
use leptos::prelude::*;

use super::say;

/// A caption was chosen on the timeline. Its words can be written differently; its footage and its
/// times cannot change from here.
#[component]
pub fn CaptionDetails() -> impl IntoView {
    let e = editor();
    let chosen = move || {
        let (clip, first, _) = e.selection.read().caption?;
        let captions = e.captions.read();
        remove::find_caption(&captions, clip, first).cloned()
    };
    let media_of = move |clip| -> Option<MediaId> { e.timeline.read().clip(clip)?.media() };
    let words = move || chosen().map(|c| c.text()).unwrap_or_default();
    let when = move || {
        chosen()
            .map(|c| {
                let rate = e.timeline.read().rate;
                say::clock_seconds(c.from.seconds(rate))
            })
            .unwrap_or_default()
    };
    let save = move |text: String| {
        let Some(caption) = chosen() else { return };
        let Some(media) = media_of(caption.clip).and_then(|m| e.project.read().media(m).cloned())
        else {
            return;
        };
        if let Some(command) = remove::fix_words(&media, &caption, &text) {
            e.edit("Change caption words", vec![command]);
        }
    };
    let delete = move |_| {
        if let Some((clip, first, _)) = e.selection.get_untracked().caption {
            remove::delete_caption(clip, first);
        }
    };
    view! {
        <div class="thing"><i class="kind" style="background: var(--words-quiet)"></i><div>
            <div class="name">"Caption"</div>
            <div class="meta">{when}</div></div></div>
        <div class="sect">
            <textarea aria-label="Caption words" prop:value=words
                on:change=move |ev| save(event_target_value(&ev))></textarea>
            <p class="meta">"Only the words change here. The footage and the timing stay."</p>
        </div>
        <div class="sect">
            <button class="b box" on:click=delete><Picture icon=Icon::Delete/>"Delete this caption"</button>
            <button class="b box" on:click=move |_| remove::remove_all(LaneKind::Captions)><Picture icon=Icon::Delete/>"Remove all captions"</button>
        </div>
    }
}

/// A whole lane (all captions, all text, ...) or a whole part of the raw footage is chosen.
#[component]
pub fn WholeDetails(whole: Whole) -> impl IntoView {
    let e = editor();
    let title = match whole {
        Whole::Raw(_) => "Raw footage".to_string(),
        Whole::Lane(lane) => remove::remove_all_label(lane)
            .trim_start_matches("Remove all ")
            .to_string(),
    };
    let title = {
        let mut chars = title.chars();
        chars
            .next()
            .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
            .unwrap_or_default()
    };
    let count = move || match whole {
        Whole::Lane(LaneKind::Captions) => format!("{} on screen", e.captions.read().len()),
        Whole::Lane(lane) => {
            let n = e
                .timeline
                .read()
                .items
                .iter()
                .filter(|i| i.lane == lane)
                .count();
            format!("{n} on this lane")
        }
        Whole::Raw(index) => e.timeline.read().raw.get(index).map_or(String::new(), |p| {
            format!(
                "{} to {} of the recording",
                say::clock_seconds(p.span.from.seconds()),
                say::clock_seconds(p.span.to.seconds())
            )
        }),
    };
    let delete = move |_| match whole {
        Whole::Lane(lane) => remove::remove_all(lane),
        Whole::Raw(_) => editor_ui_timeline::actions::delete(false),
    };
    let label = match whole {
        Whole::Lane(lane) => remove::remove_all_label(lane),
        Whole::Raw(_) => "Take off the timeline",
    };
    view! {
        <div class="thing"><i class="kind" style="background: var(--text-2)"></i><div>
            <div class="name">{title}</div>
            <div class="meta">{count}</div></div></div>
        <div class="sect">
            <button class="b box" on:click=delete><Picture icon=Icon::Delete/>{label}</button>
            {matches!(whole, Whole::Raw(_)).then(|| view! { <p class="meta">"Your recording is not touched. Undo brings it back."</p> })}
        </div>
    }
}

/// A stretch of raw footage was chosen by dragging over it.
#[component]
pub fn RawRangeDetails() -> impl IntoView {
    let e = editor();
    let when = move || {
        e.selection
            .read()
            .raw
            .map(|(_, span)| {
                format!(
                    "{} to {} of the recording",
                    say::clock_seconds(span.from.seconds()),
                    say::clock_seconds(span.to.seconds())
                )
            })
            .unwrap_or_default()
    };
    view! {
        <div class="thing"><i class="kind" style="background: var(--text-2)"></i><div>
            <div class="name">"Raw footage"</div>
            <div class="meta">{when}</div></div></div>
        <div class="sect">
            <button class="b box" on:click=move |_| editor_ui_timeline::actions::add_to_reel()><Picture icon=Icon::Plus/>"Add to reel"</button>
            <button class="b box" on:click=move |_| editor_ui_timeline::actions::delete(false)><Picture icon=Icon::Delete/>"Take off the timeline"</button>
            <p class="meta">"Your recording is not touched. Undo brings it back."</p>
        </div>
    }
}
