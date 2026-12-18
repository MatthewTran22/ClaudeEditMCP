//! The Words tab: what is said, in this edit or in the whole file. Only the lines in view are drawn,
//! so a file of 16,539 words scrolls as freely as a short one.

use std::collections::HashSet;
use std::ops::Range;

use editor_core::words as spoken;
use editor_core::*;
use editor_messages::Request;
use editor_ui_kit::{ClaudeMark, Dropdown, Icon, IconButton, Picture, times};
use editor_ui_kit::on_window;
use editor_ui_state::{Carried, SourceView, editor};
use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::Local;
use super::rows::{self, Label, PIXELS_PER_LETTER, Rows};
use super::{say, size};

/// A line is 24 px: 18 of text and 3 above and below.
const LINE: f64 = 24.0;
/// Lines drawn beyond the edge of the view, so that a fast scroll never shows a gap.
const BEYOND: usize = 8;
/// The time at the left of a line, and the padding of the line.
const NOT_TEXT: f64 = 52.0 + 16.0 + 12.0;

/// Spelling being fixed: the words shown, and what they were when heard.
#[derive(Clone, Debug, PartialEq)]
struct Fixing {
    media: MediaId,
    first: WordKey,
    last: WordKey,
    heard: String,
    text: String,
}

/// The mouse went down on a word.
#[derive(Clone, Copy)]
struct Down {
    word: usize,
    /// It was in the picked words, so a drag carries them instead of picking others.
    carries: bool,
}

fn word_under(target: Option<web_sys::EventTarget>) -> Option<usize> {
    target?
        .dyn_into::<web_sys::Element>()
        .ok()?
        .closest(".w")
        .ok()??
        .get_attribute("data-i")?
        .parse()
        .ok()
}

fn is_typing(k: &web_sys::KeyboardEvent) -> bool {
    k.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
        .is_some_and(|el| {
            matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                || el.is_content_editable()
        })
}

#[component]
pub fn WordsTab() -> impl IntoView {
    let e = editor();
    let local = expect_context::<Local>();
    let (whole, file) = (local.whole, local.file);
    let scroller = NodeRef::<leptos::html::Div>::new();
    let (chars, top, height) = (
        RwSignal::new(30usize),
        RwSignal::new(0.0),
        RwSignal::new(400.0),
    );
    let picked = RwSignal::new(None::<(usize, usize)>);
    let down = StoredValue::new(None::<Down>);
    let fixing = RwSignal::new(None::<Fixing>);
    let find = RwSignal::new(String::new());
    let cursor = RwSignal::new(0usize);
    let spelling = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if fixing.get().is_some()
            && let Some(field) = spelling.get()
        {
            let _ = field.focus();
            field.select();
        }
    });

    size::watch(scroller, move |w, h| {
        chars.set((((w - NOT_TEXT) / PIXELS_PER_LETTER).floor() as usize).max(10));
        height.set(h);
    });

    // Files that have words, or will: the ones to choose from in "Whole file".
    let candidates = Memo::new(move |_| {
        let statuses = e.media.get();
        e.project
            .get()
            .media
            .iter()
            .filter(|m| m.kind.has_sound() && !statuses.get(&m.id).is_some_and(|s| s.app_sound))
            .map(|m| (m.id, m.name.clone()))
            .collect::<Vec<_>>()
    });
    // The file chosen, else the recording that is being worked through, else the first.
    let current = Memo::new(move |_| {
        let all = candidates.get();
        let t = e.timeline.get();
        file.get()
            .filter(|id| all.iter().any(|(m, _)| m == id))
            .or_else(|| {
                t.raw
                    .first()
                    .map(|r| r.media)
                    .filter(|id| all.iter().any(|(m, _)| m == id))
            })
            .or_else(|| all.first().map(|(id, _)| *id))
    });

    let rows = Memo::new(move |_| {
        let (project, library) = (e.project.get(), e.library.get());
        let chars = chars.get();
        if whole.get() {
            current.get().map_or_else(Rows::default, |id| {
                Rows::whole_file(&project, &library, id, chars)
            })
        } else {
            Rows::this_edit(
                &project,
                &library,
                &e.timeline.get(),
                &e.layout.get(),
                chars,
            )
        }
    });

    // The word being said at the playhead, or in the raw footage being looked at.
    let now = Memo::new(move |_| {
        let rows = rows.read();
        let moment = if let Some(raw) = e.raw_at.get() {
            Some((raw.media, None, raw.at))
        } else {
            let t = e.timeline.get();
            e.layout
                .read()
                .footage_at(&t, e.playhead.get())
                .and_then(|(clip, at)| Some((t.clip(clip)?.media()?, Some(clip), at)))
        };
        let (media, clip, at) = moment?;
        rows.now(media, if whole.get() { None } else { clip }, at)
    });

    let found = Memo::new(move |_| {
        let (marked, places) = rows.read().find(&find.read());
        (marked, places)
    });
    let count = move || found.read().1.len();
    let hits: Memo<HashSet<usize>> = Memo::new(move |_| found.read().0.iter().copied().collect());

    let visible = Memo::new(move |_| {
        let total = rows.read().lines.len();
        let first = ((top.get() / LINE) as usize)
            .saturating_sub(BEYOND)
            .min(total);
        let last = (((top.get() + height.get()) / LINE) as usize + BEYOND).min(total);
        first..last
    });

    let scroll_to_line = move |line: usize| {
        if let Some(el) = scroller.get_untracked() {
            let at = line as f64 * LINE - height.get_untracked() * 0.4;
            el.set_scroll_top(at.max(0.0) as i32);
        }
    };
    let show_word = move |word: usize| {
        if let Some(line) = rows.read_untracked().line_of(word) {
            scroll_to_line(line);
        }
    };
    // Opening the tab, or the other half of it, shows what is being said now.
    Effect::new(move |_| {
        let _ = (whole.get(), current.get());
        let at = now.get_untracked();
        picked.set(None);
        if let Some(word) = at {
            request_animation_frame(move || show_word(word));
        }
    });
    // Searching goes to the first place, and the arrows to the next.
    Effect::new(move |_| {
        let text = find.get();
        cursor.set(0);
        if !text.trim().is_empty()
            && let Some(first) = found.read_untracked().1.first().copied()
        {
            show_word(first);
        }
    });
    let step = move |delta: i32| {
        let n = count();
        if n == 0 {
            return;
        }
        let next = editor_ui_kit::menu_step(n, Some(cursor.get_untracked().min(n - 1)), delta);
        cursor.set(next);
        if let Some(word) = found.read_untracked().1.get(next).copied() {
            show_word(word);
        }
    };

    let range = move || picked.get().map(|(a, b)| a.min(b)..a.max(b) + 1);

    // ---- doing things with the words ----
    let jump = move |word: usize| {
        let rows = rows.read_untracked();
        let Some(w) = rows.words.get(word) else {
            return;
        };
        let at = w.start + Ticks::from_seconds(0.01);
        let t = e.timeline.get_untracked();
        let layout = e.layout.get_untracked();
        if let Some(clip) = w.clip.filter(|_| !whole.get_untracked()) {
            if let Some(frame) = layout.frame_of(&t, clip, at) {
                e.seek(frame);
            }
        } else if let Some(frame) = rows::frame_of_moment(&t, &layout, w.media, at) {
            e.seek(frame);
        } else if t
            .raw
            .iter()
            .any(|r| r.media == w.media && r.span.from <= at && at < r.span.to)
        {
            e.seek_raw(w.media, at);
        } else {
            e.source.set(Some(SourceView {
                media: w.media,
                at,
                from: None,
                to: None,
            }));
        }
    };
    let cut = move || {
        let Some(range) = range() else { return };
        let commands = rows
            .read_untracked()
            .cut(&e.library.read_untracked(), range);
        if !commands.is_empty() {
            e.edit("Cut words", commands);
        }
        picked.set(None);
    };
    let add = move || {
        let Some(range) = range() else { return };
        let Some((media, span)) = rows
            .read_untracked()
            .span_of(&e.library.read_untracked(), range)
        else {
            return;
        };
        let t = e.timeline.get_untracked();
        let at = e.playhead.get_untracked();
        let end = e.layout.read_untracked().length;
        let commands = vec![Command::Insert {
            timeline: t.id,
            pieces: vec![NewPiece {
                source: Source::Media(media),
                span,
            }],
            at: if at >= end {
                InsertAt::End
            } else {
                InsertAt::Frame(at)
            },
            slice: None,
        }];
        e.edit("Add words to the edit", commands);
        picked.set(None);
    };
    let begin_fix = move |word: usize| {
        let rows = rows.read_untracked();
        let Some(w) = rows.words.get(word) else {
            return;
        };
        let project = e.project.get_untracked();
        let library = e.library.get_untracked();
        let (Some(media), Some(speech)) = (project.media(w.media), library.speech.get(&w.media))
        else {
            return;
        };
        // A fix may cover several heard words: change all of it, never half.
        let (first, last, text) = media
            .word_fixes
            .iter()
            .find(|f| f.first <= w.key && w.key <= f.last)
            .map_or((w.key, w.key, w.text.clone()), |f| {
                (f.first, f.last, f.text.clone())
            });
        let heard = spoken::word_index(speech, first)
            .map(|i| speech.words[i].text.clone())
            .unwrap_or_default();
        fixing.set(Some(Fixing {
            media: w.media,
            first,
            last,
            heard,
            text,
        }));
    };
    let fix = move |everywhere: bool| {
        let Some(f) = fixing.get_untracked() else {
            return;
        };
        let text = f.text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let command = if everywhere {
            Command::FixEverywhere {
                media: f.media,
                heard: f.heard.clone(),
                text,
            }
        } else {
            let same = spoken::plain(&text) == spoken::plain(&f.heard) && text == f.heard.trim();
            Command::FixWords {
                media: f.media,
                first: f.first,
                last: f.last,
                text: (!same).then_some(text),
            }
        };
        e.edit("Fix spelling", vec![command]);
        fixing.set(None);
    };

    // ---- the mouse ----
    let on_down = move |ev: web_sys::PointerEvent| {
        let Some(word) = word_under(ev.target()) else {
            return;
        };
        if ev.button() != 0 {
            return;
        }
        if ev.shift_key()
            && let Some((anchor, _)) = picked.get_untracked()
        {
            picked.set(Some((anchor, word)));
            return;
        }
        let inside = range().is_some_and(|r| r.contains(&word));
        if inside {
            let carried = range().and_then(|r| {
                let rows = rows.read_untracked();
                let (media, span) = rows.span_of(&e.library.read_untracked(), r.clone())?;
                Some((
                    Carried::Footage { media, span },
                    format!("{} words", r.len()),
                ))
            });
            if let Some((what, label)) = carried {
                local.carry.arm(&ev, what, label);
            }
        } else {
            picked.set(Some((word, word)));
        }
        down.set_value(Some(Down {
            word,
            carries: inside,
        }));
    };
    let on_move = move |ev: web_sys::PointerEvent| {
        let Some(d) = down.get_value() else { return };
        if d.carries || ev.buttons() & 1 == 0 {
            return;
        }
        if let Some(word) = word_under(ev.target()) {
            picked.update(|p| {
                if let Some(p) = p {
                    p.1 = word;
                }
            });
        }
    };
    on_window(ev::pointerup, move |_| {
        let Some(d) = down.get_value() else { return };
        down.set_value(None);
        let one = picked.get_untracked().is_some_and(|(a, b)| a == b);
        // A click, not a pick: nothing stays chosen, and the playhead goes there.
        if (!d.carries && one || d.carries && !local.carry.was_carrying())
            && d.word < rows.read_untracked().words.len()
        {
            picked.set(None);
            jump(d.word);
        }
    });
    on_window(ev::keydown, move |k| {
        if is_typing(&k) {
            return;
        }
        match k.key().as_str() {
            "Delete" | "Backspace"
                if picked.get_untracked().is_some() && !whole.get_untracked() =>
            {
                k.prevent_default();
                cut();
            }
            "Escape" if picked.get_untracked().is_some() => picked.set(None),
            _ => {}
        }
    });

    // ---- what to say above the list ----
    let heard_state = move || {
        let ids: Vec<MediaId> = if whole.get() {
            current.get().into_iter().collect()
        } else {
            e.timeline
                .read()
                .main
                .iter()
                .filter_map(|c| c.media())
                .collect()
        };
        say::words_progress(&e.media.read(), &ids)
    };
    // Footage whose words nobody has asked for yet. They are made when asked: here, or by Claude.
    let missing = Memo::new(move |_| {
        let (project, statuses) = (e.project.get(), e.media.get());
        if whole.get() {
            let Some(id) = current.get() else {
                return Vec::new();
            };
            let length = project.media(id).and_then(|m| m.kind.length());
            match (statuses.get(&id).map(|s| &s.words), length) {
                (
                    Some(
                        editor_messages::WordsStatus::NotStarted
                        | editor_messages::WordsStatus::Partial { .. },
                    ),
                    Some(length),
                ) => vec![(id, editor_core::Ticks::ZERO, length)],
                _ => Vec::new(),
            }
        } else {
            crate::right::say::words_missing(&project, &e.timeline.get(), &statuses)
        }
    });
    let get_words = move |_| {
        for (id, from, to) in missing.get_untracked() {
            let whole_file = whole.get_untracked();
            e.send(Request::GetWords {
                media: id,
                from: (!whole_file).then_some(from),
                to: (!whole_file).then_some(to),
            });
        }
    };
    let nothing_to_show = move || {
        if rows.read().lines.is_empty() {
            Some(if e.timeline.read().main.is_empty() && !whole.get() {
                "Words appear here once there is a video."
            } else if whole.get() && current.get().is_none() {
                "No file with sound yet."
            } else if heard_state().is_some() {
                "The words are being made."
            } else if !missing.read().is_empty() {
                "Words not made yet."
            } else {
                "No words in this file."
            })
        } else {
            None
        }
    };

    let choosing = move || whole.get() && candidates.read().len() > 1;
    let on_find_key = move |k: web_sys::KeyboardEvent| match k.key().as_str() {
        "Enter" => step(if k.shift_key() { -1 } else { 1 }),
        "Escape" => find.set(String::new()),
        _ => {}
    };
    let on_scroll = move |_| {
        if let Some(el) = scroller.get_untracked() {
            top.set(f64::from(el.scroll_top()));
        }
    };

    view! {
        <div class="bar">
            <label class="field">
                <Picture icon=Icon::Search/>
                <input placeholder="Search words" aria-label="Search words" prop:value=move || find.get()
                    on:input=move |ev| find.set(event_target_value(&ev)) on:keydown=on_find_key/>
                <Show when=move || !find.read().trim().is_empty()>
                    <span class="num">{move || if count() == 0 { "0 of 0".to_string() } else { format!("{} of {}", cursor.get().min(count() - 1) + 1, count()) }}</span>
                </Show>
            </label>
            <IconButton icon=Icon::Up title="Previous match (Shift+Enter)" disabled=Signal::derive(move || count() == 0) on_click=move || step(-1)/>
            <IconButton icon=Icon::Down title="Next match (Enter)" disabled=Signal::derive(move || count() == 0) on_click=move || step(1)/>
        </div>
        <div class="filter" role="group" aria-label="Which words">
            <button aria-pressed=move || (!whole.get()).to_string() on:click=move |_| whole.set(false)>"This edit"</button>
            <button aria-pressed=move || whole.get().to_string() on:click=move |_| whole.set(true)>"Whole file"</button>
        </div>
        <Show when=choosing>
            <div class="bar which">
                <Dropdown
                    options=candidates.get_untracked()
                        .into_iter().map(|(id, name)| (name, id.0.to_string())).collect()
                    value=Signal::derive(move || current.get().map(|id| id.0.to_string()).unwrap_or_default())
                    label="File"
                    on_pick=move |v: String| file.set(v.parse().ok().map(MediaId))/>
            </div>
        </Show>
        {move || heard_state().map(|text| view! { <p class="progress"><i class="spin"></i>{text}</p> })}
        <Show when=move || heard_state().is_none() && !missing.read().is_empty()>
            <div class="progress">
                <span>{move || format!("Words not made yet for {}.", crate::right::say::words_missing_text(&e.project.read(), &missing.read()))}</span>
                <button class="b box" on:click=get_words>
                    {move || if whole.get() { "Get all the words" } else { "Get the words" }}
                </button>
            </div>
        </Show>
        <div class="scroll words" node_ref=scroller on:scroll=on_scroll
            on:pointerdown=on_down on:pointermove=on_move
            on:dblclick=move |ev| if let Some(word) = word_under(ev.target()) { begin_fix(word) }>
            {move || nothing_to_show().map(|text| view! { <p class="none">{text}</p> })}
            <div class="long-list" style=move || format!("height:{}px", rows.read().lines.len() as f64 * LINE)>
                <div class="page" style=move || format!("top:{}px", visible.get().start as f64 * LINE)>
                    <For each=move || visible.get() key=|line| *line let(line)>
                        {move || view! { <Line line rows now picked hits cursor found/> }}
                    </For>
                </div>
            </div>
        </div>
        <Show when=move || fixing.read().is_some()>
            <div class="picked-bar fixing">
                <input class="value left" aria-label="Spelling" node_ref=spelling on:focus=super::select_all
                    prop:value=move || fixing.read().as_ref().map(|f| f.text.clone()).unwrap_or_default()
                    on:input=move |ev| fixing.update(|f| if let Some(f) = f { f.text = event_target_value(&ev) })
                    on:keydown=move |k| match k.key().as_str() {
                        "Enter" => fix(false),
                        "Escape" => fixing.set(None),
                        _ => {}
                    }/>
                <button class="b box" title="Only here. Enter" on:click=move |_| fix(false)>"Fix"</button>
                <button class="b box" title="Wherever these words are heard" on:click=move |_| fix(true)>"Fix everywhere"</button>
            </div>
        </Show>
        <Show when=move || picked.get().is_some() && fixing.read().is_none()>
            <div class="picked-bar">
                <span>{move || range().map(|r| {
                    let rows = rows.read();
                    format!("{} words, {}", r.len(), times::length(
                        Frames::from_seconds(rows.length_of(r).seconds(), Rate::THIRTY), Rate::THIRTY))
                })}</span>
                <Show when=move || whole.get() fallback=move || view! {
                    <button class="b box" on:click=move |_| cut()>"Delete"</button>
                }>
                    <button class="b box" on:click=move |_| add()>"Add to edit"</button>
                </Show>
            </div>
        </Show>
    }
}

/// One line: its time, its words, and "Bring back" if it was cut.
#[component]
fn Line(
    line: usize,
    rows: Memo<Rows>,
    now: Memo<Option<usize>>,
    picked: RwSignal<Option<(usize, usize)>>,
    hits: Memo<HashSet<usize>>,
    cursor: RwSignal<usize>,
    found: Memo<(Vec<usize>, Vec<usize>)>,
) -> impl IntoView {
    let e = editor();
    view! {
        {move || {
            let rows = rows.read();
            let Some(l) = rows.lines.get(line) else { return ().into_any() };
            let (here, bring_back) = (l.words.clone(), l.bring_back);
            let said = now.get().is_some_and(|w| here.contains(&w));
            let pick: Option<Range<usize>> = picked.get().map(|(a, b)| a.min(b)..a.max(b) + 1);
            let current = found.with(|(_, places)| {
                places.get(cursor.get().min(places.len().saturating_sub(1))).copied()
            });
            let current = current.map(|first| first..first + 1);
            let marked = hits.get();
            let words = here.map(|i| {
                let w = &rows.words[i];
                let class = format!(
                    "w{}{}{}{}{}{}",
                    if w.gone { " gone" } else { "" },
                    if now.get() == Some(i) { " now" } else { "" },
                    if pick.as_ref().is_some_and(|p| p.contains(&i)) { " picked" } else { "" },
                    if marked.contains(&i) { " hit" } else { "" },
                    if current.as_ref().is_some_and(|c| c.contains(&i)) { " cur" } else { "" },
                    if w.fixed { " fixed" } else { "" },
                );
                view! { <span class=class data-i=i>{w.text.clone()}</span>" " }
            }).collect_view();
            let label = match l.label {
                Label::Time(t) => view! { <span class="at">{spoken::clock(t)}</span> }.into_any(),
                Label::Cut { by_claude } => view! {
                    <span class="at cutline">{by_claude.then(|| view! { <ClaudeMark/> })}{if by_claude { " cut" } else { "cut" }}</span>
                }.into_any(),
                Label::Blank => view! { <span class="at"></span> }.into_any(),
            };
            view! {
                <div class="said" class:now=said>
                    {label}
                    <span class="text">{words}</span>
                    {bring_back.map(|clip| view! {
                        <button class="back" on:click=move |_| e.edit("Bring back", vec![Command::BringBack { clips: vec![clip] }])>"Bring back"</button>
                    })}
                </div>
            }.into_any()
        }}
    }
}
