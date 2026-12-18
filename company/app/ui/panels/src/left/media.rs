//! The Media tab: every file of the project, with what is going on with it, and the sounds that come
//! with the app under Sound.

use std::sync::Arc;

use editor_core::*;
use editor_messages::{ImportTo, Reply, Request, address};
use editor_ui_kit::{Entry, Icon, Picture};
use editor_ui_state::{Carried, Dialog, SourceView, add_files, editor};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::Local;
use super::say::{self, Filter};

#[component]
pub fn MediaTab() -> impl IntoView {
    let e = editor();
    let filter = RwSignal::new(Filter::All);
    let find = RwSignal::new(String::new());
    let renaming = RwSignal::new(None::<MediaId>);
    let sounds = RwSignal::new(Vec::<LibrarySound>::new());
    let list = NodeRef::<leptos::html::Div>::new();

    // The sounds that come with the app are only asked for when somebody looks for sound.
    Effect::new(move |_| {
        if filter.get() == Filter::Sound && sounds.read_untracked().is_empty() {
            leptos::task::spawn_local(async move {
                if let Ok(Reply::Sounds(all)) = editor_ui_state::ask(Request::Sounds).await {
                    sounds.set(all);
                }
            });
        }
    });

    // Files held over this list will only be added to it.
    Effect::new(move |_| {
        let over = e.files_over.get();
        let inside = over.is_some_and(|spot| {
            list.get_untracked().is_some_and(|el| {
                let r = el.get_bounding_client_rect();
                spot.x >= r.left()
                    && spot.x <= r.right()
                    && spot.y >= r.top()
                    && spot.y <= r.bottom()
            })
        });
        if inside {
            e.landing.set(Some(ImportTo::List));
        } else if e.landing.get_untracked() == Some(ImportTo::List) {
            e.landing.set(None);
        }
    });
    on_cleanup(move || {
        if e.landing.try_get_untracked().flatten() == Some(ImportTo::List) {
            e.landing.set(None);
        }
    });

    let files = Memo::new(move |_| {
        let project = e.project.get();
        let statuses = e.media.get();
        let (filter, text) = (filter.get(), find.get());
        project
            .media
            .iter()
            .filter(|m| !statuses.get(&m.id).is_some_and(|s| s.app_sound))
            .filter(|m| filter.takes(&m.kind) && say::has_text(&m.name, &text))
            .cloned()
            .collect::<Vec<Arc<Media>>>()
    });
    let any_files = move || {
        e.project
            .read()
            .media
            .iter()
            .any(|m| !e.media.read().get(&m.id).is_some_and(|s| s.app_sound))
    };
    // Only under Sound, so that the list of the person's own files stays theirs.
    let shown_sounds = move || {
        let text = find.get();
        sounds
            .get()
            .into_iter()
            .filter(|s| {
                filter.get() == Filter::Sound
                    && say::has_text(&format!("{} {}", s.name, s.good_for), &text)
            })
            .collect::<Vec<_>>()
    };
    let landing = move || e.landing.get() == Some(ImportTo::List);
    // With the keyboard in the list, a paste goes to the list: a picture pasted here is a file, not an
    // overlay. In the app the engine reads the clipboard, so Ctrl+V asks it. In a browser the page's
    // own paste event does it, and only needs to know where.
    let on_key = move |k: web_sys::KeyboardEvent| {
        let typing = k
            .target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
            .is_some();
        if (k.ctrl_key() || k.meta_key())
            && k.key().eq_ignore_ascii_case("v")
            && e.has_window.get_untracked()
            && !typing
        {
            k.prevent_default();
            k.stop_propagation();
            e.send(Request::Paste {
                timeline: e.open_timeline.get_untracked(),
                at: e.playhead.get_untracked(),
                list_only: true,
            });
        }
    };

    view! {
        <div class="bar">
            <button class="b box" title="Add files" on:click=move |_| {
                add_files(e, ImportTo::Smart { timeline: e.open_timeline.get_untracked() })
            }><Picture icon=Icon::Plus/>"Add files"</button>
            <label class="field">
                <Picture icon=Icon::Search/>
                <input placeholder="Search" aria-label="Search files" prop:value=move || find.get()
                    on:input=move |ev| find.set(event_target_value(&ev))
                    on:keydown=move |k| if k.key() == "Escape" { find.set(String::new()) }/>
            </label>
        </div>
        <div class="filter" role="group" aria-label="Kind of file">
            {Filter::EACH.map(|f| view! {
                <button aria-pressed=move || (filter.get() == f).to_string() on:click=move |_| filter.set(f)>{f.name()}</button>
            }).collect_view()}
        </div>
        <div class="scroll files" class:landing=landing node_ref=list on:keydown=on_key
            on:focusin=move |_| e.landing.set(Some(ImportTo::List))
            on:focusout=move |_| if e.landing.get_untracked() == Some(ImportTo::List) && e.files_over.get_untracked().is_none() {
                e.landing.set(None);
            }>
            <For each=move || files.get() key=|m| (m.id, m.name.clone(), m.path.clone()) let(m)>
                <FileRow media=m renaming/>
            </For>
            <Show when=move || !shown_sounds().is_empty()>
                <h3 class="group">"Sounds that come with the app"</h3>
                <For each=shown_sounds key=|s| s.name.clone() let(s)>
                    <SoundRow sound=s/>
                </For>
            </Show>
            <Show when=move || files.read().is_empty() && shown_sounds().is_empty()>
                <p class="none">{move || if any_files() || filter.get() != Filter::All { "Nothing by that name." } else { "No files yet" }}</p>
                <Show when=move || !any_files()>
                    <p class="none hint">"Drop files here, or copy a picture and press Ctrl+V."</p>
                </Show>
            </Show>
        </div>
    }
}

/// Where a file's small picture is. Videos use the sheet of small pictures, which is made while the
/// file is getting ready: asking again when more is ready makes a late sheet show.
fn picture_style(m: &Media, ready: u8) -> Option<String> {
    match m.kind {
        MediaKind::Video { .. } => Some(format!(
            "background-image:url({}?r={});background-size:auto 100%;background-position:0 0",
            address::thumbs(m.id, 0),
            ready / 10
        )),
        MediaKind::Image { .. } | MediaKind::Loop { .. } => Some(format!(
            "background-image:url({})",
            address::still(m.id, Ticks::ZERO, 124)
        )),
        MediaKind::Sound { .. } => None,
    }
}

#[component]
fn FileRow(media: Arc<Media>, renaming: RwSignal<Option<MediaId>>) -> impl IntoView {
    let e = editor();
    let local = expect_context::<Local>();
    let id = media.id;
    let has_sound = media.kind.has_sound();
    let status = move || e.media.with(|all| all.get(&id).cloned());
    let ready = move || status().map_or(100, |s| s.ready);
    let music = matches!(media.kind, editor_core::MediaKind::Sound { .. });
    let state = move || status().and_then(|s| say::state_of(&s, has_sound, music));
    let used = move || say::used(&e.timeline.read(), id);
    let is_used = move || used() > 0;
    let name = media.name.clone();
    let meta = say::length_text(&media.kind);
    let sound = matches!(media.kind, MediaKind::Sound { .. });
    let picture = {
        let media = media.clone();
        move || picture_style(&media, ready()).unwrap_or_default()
    };
    let wave = NodeRef::<leptos::html::Canvas>::new();
    if sound {
        let length = media.kind.length().unwrap_or_default();
        Effect::new(move |_| {
            let _ = ready();
            if let Some(canvas) = wave.get() {
                leptos::task::spawn_local(draw_wave(canvas, id, length));
            }
        });
    }
    // The name turns into a field, with its text chosen.
    let name_field = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if renaming.get() == Some(id)
            && let Some(field) = name_field.get()
        {
            let _ = field.focus();
            field.select();
        }
    });
    let selected = move || e.source.read().is_some_and(|s| s.media == id);
    let m = media.clone();
    let on_menu = move |ev: web_sys::MouseEvent| {
        local.menus.open_for(&ev, file_menu(&m, renaming));
    };
    let m = media.clone();
    let on_down = move |ev: web_sys::PointerEvent| {
        if !state().is_some_and(|s| s.text == "File missing") {
            local.carry.arm(&ev, Carried::Media(id), m.name.clone());
        }
    };
    let m = media.clone();
    let open = move || {
        if !local.carry.was_carrying() {
            e.source.set(Some(SourceView {
                media: m.id,
                at: Ticks::ZERO,
                from: None,
                to: None,
            }));
        }
    };
    let open_by_key = open.clone();
    let old_name = media.name.clone();
    let rename = move |ev: web_sys::KeyboardEvent| match ev.key().as_str() {
        "Enter" => finish_rename(id, event_target_value(&ev), &old_name),
        "Escape" => renaming.set(None),
        _ => {}
    };
    let m = media.clone();
    view! {
        <div
            class="file"
            class:on=selected
            tabindex="0"
            data-file=id.0
            on:contextmenu=on_menu
            on:pointerdown=on_down
            on:dblclick=move |_| open()
            on:keydown=move |k| match k.key().as_str() {
                "Enter" if renaming.get_untracked() != Some(id) => open_by_key(),
                "F2" => renaming.set(Some(id)),
                _ => {}
            }
        >
            <div class="pic" class:snd=sound style=picture>
                {sound.then(|| view! { <canvas node_ref=wave width="124" height="70"></canvas> })}
            </div>
            <div class="what">
                <Show when=move || renaming.get() == Some(id) fallback=move || view! { <div class="name" title=m.path.clone()>{name.clone()}</div> }>
                    <input class="value left" aria-label="Name" value=media.name.clone() node_ref=name_field on:focus=super::select_all
                        on:keydown=rename.clone()
                        on:blur=move |_| renaming.set(None)
                        on:pointerdown=|ev| ev.stop_propagation()/>
                </Show>
                <div class="meta" class:missing=move || state().is_some_and(|s| s.bad) title=move || state().and_then(|s| s.more)>
                    {move || state().map_or_else(|| meta.clone(), |s| s.text)}
                </div>
            </div>
            <Show when=move || state().is_some_and(|s| s.text == "File missing")>
                <button class="b box" on:pointerdown=|ev| ev.stop_propagation() on:click=move |_| find_file(id)>"Find file..."</button>
            </Show>
            <Show when=is_used>
                <span class="used" title=move || format!("Used {} times in this edit", used())>
                    <Picture icon=Icon::Check/><span class="num">{used}</span>
                </span>
            </Show>
        </div>
    }
}

fn finish_rename(id: MediaId, name: String, old: &str) {
    let e = editor();
    let name = name.trim().to_string();
    if !name.is_empty() && name != old {
        e.edit(
            "Rename file",
            vec![Command::RenameMedia { media: id, name }],
        );
    }
}

/// The Windows file window finds the new place. In a browser the engine says it cannot, and that is
/// shown as it is shown for the plain page.
fn find_file(id: MediaId) {
    editor().send(Request::FindFile {
        media: id,
        path: None,
    });
}

fn remove(media: &Media) {
    let e = editor();
    let uses = say::used(&e.timeline.get_untracked(), media.id);
    if uses > 0 {
        e.dialog.set(Some(Dialog::RemoveMedia(media.id)));
    } else {
        e.edit(
            "Remove file",
            vec![Command::RemoveMedia {
                media: media.id,
                with_clips: false,
            }],
        );
    }
}

fn file_menu(media: &Arc<Media>, renaming: RwSignal<Option<MediaId>>) -> Vec<Entry> {
    let e = editor();
    let id = media.id;
    let words_can_be_made = media.kind.has_sound()
        && e.media.with_untracked(|all| {
            all.get(&id).is_some_and(|s| {
                !s.missing
                    && matches!(
                        s.words,
                        editor_messages::WordsStatus::NotStarted
                            | editor_messages::WordsStatus::Partial { .. }
                            | editor_messages::WordsStatus::NoSpeech
                            | editor_messages::WordsStatus::Failed { .. }
                    )
            })
        });
    let (m1, m2, m3) = (media.clone(), media.clone(), media.clone());
    vec![
        Entry::item("Add at playhead", move || add_at_playhead(&m1)),
        Entry::item("Show in folder", move || {
            editor().send(Request::ShowInFolder {
                path: m2.path.clone(),
            });
        }),
        Entry::item("Get all the words", move || {
            // After a failure, or when nothing was heard, listen again from the start. Otherwise keep what is made.
            let again = editor().media.with_untracked(|all| {
                all.get(&id).is_some_and(|s| {
                    matches!(
                        s.words,
                        editor_messages::WordsStatus::NoSpeech
                            | editor_messages::WordsStatus::Failed { .. }
                    )
                })
            });
            editor().send(if again {
                Request::WriteDownWords { media: id }
            } else {
                Request::GetWords {
                    media: id,
                    from: None,
                    to: None,
                }
            });
        })
        .disabled_if(!words_can_be_made),
        Entry::Line,
        Entry::item("Find file...", move || find_file(id)),
        Entry::item("Rename", move || renaming.set(Some(id))).key("F2"),
        Entry::item("Remove from project", move || remove(&m3)),
    ]
}

fn add_at_playhead(media: &Media) {
    let e = editor();
    e.put(Carried::Media(media.id), e.playhead.get_untracked());
}

#[component]
fn SoundRow(sound: LibrarySound) -> impl IntoView {
    let local = expect_context::<Local>();
    let name = sound.name.clone();
    let carried = sound.name.clone();
    let kind = sound.media.kind.clone();
    let add = {
        let sound = sound.clone();
        move || add_sound(&sound)
    };
    let (menu, double) = (add.clone(), add);
    view! {
        <div
            class="file"
            tabindex="0"
            title=sound.credit.clone()
            on:pointerdown=move |ev| local.carry.arm(&ev, Carried::LibrarySound { name: carried.clone(), kind: kind.clone() }, carried.clone())
            on:contextmenu=move |ev| {
                let add = menu.clone();
                local.menus.open_for(&ev, vec![Entry::item("Add at playhead", add)]);
            }
            on:dblclick=move |_| if !local.carry.was_carrying() { double() }
        >
            <div class="pic snd"></div>
            <div class="what">
                <div class="name">{name}</div>
                <div class="meta">{say::length_text(&sound.media.kind)}" - "{sound.good_for.clone()}</div>
            </div>
        </div>
    }
}

/// One of the app's sounds goes in the project first, then on the sound lane at the playhead.
fn add_sound(sound: &LibrarySound) {
    let e = editor();
    e.put(
        Carried::LibrarySound {
            name: sound.name.clone(),
            kind: sound.media.kind.clone(),
        },
        e.playhead.get_untracked(),
    );
}

/// The loudness of a sound, as small bars. Asked for at a level that gives a few hundred values.
async fn draw_wave(canvas: web_sys::HtmlCanvasElement, id: MediaId, length: Ticks) {
    let bins = (length.seconds() * 100.0).max(1.0);
    let level = (0..address::WAVE_LEVELS)
        .find(|l| bins / 4f64.powi(*l as i32) <= 700.0)
        .unwrap_or(address::WAVE_LEVELS - 1);
    let Ok(reply) = gloo_net::http::Request::get(&address::wave(id, level))
        .send()
        .await
    else {
        return;
    };
    let Ok(bytes) = reply.binary().await else {
        return;
    };
    let Some(g) = canvas
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|c| c.dyn_into::<web_sys::CanvasRenderingContext2d>().ok())
    else {
        return;
    };
    g.clear_rect(0.0, 0.0, 124.0, 70.0);
    g.set_fill_style_str("#8fc4ad");
    for (x, loud) in columns(&bytes, 62).into_iter().enumerate() {
        let h = (f64::from(loud) / 255.0 * 56.0).max(1.0);
        g.fill_rect(x as f64 * 2.0, 35.0 - h / 2.0, 1.4, h);
    }
}

/// The loudest value in each of `n` equal parts.
fn columns(bytes: &[u8], n: usize) -> Vec<u8> {
    if bytes.is_empty() {
        return Vec::new();
    }
    (0..n)
        .map(|i| {
            let (a, b) = (
                i * bytes.len() / n,
                ((i + 1) * bytes.len() / n).max(i * bytes.len() / n + 1),
            );
            bytes[a.min(bytes.len() - 1)..b.min(bytes.len())]
                .iter()
                .copied()
                .max()
                .unwrap_or(0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wave_is_cut_into_columns_by_their_loudest_point() {
        assert_eq!(columns(&[1, 9, 2, 3], 2), vec![9, 3]);
        assert_eq!(columns(&[5], 4).len(), 4);
        assert!(columns(&[], 4).is_empty());
    }
}
