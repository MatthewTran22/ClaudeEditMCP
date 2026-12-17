use editor_messages::{ImportTo, Request};
use editor_ui_state::editor;
use leptos::prelude::*;

/// For the interface engineer: only the list of names is here.
#[component]
pub fn LeftPanel() -> impl IntoView {
    let e = editor();
    let files = move || {
        e.project
            .read()
            .media
            .iter()
            .map(|m| (m.id, m.name.clone()))
            .collect::<Vec<_>>()
    };
    let add = move |_| {
        e.send(Request::PickFiles {
            to: ImportTo::Smart {
                timeline: e.open_timeline.get_untracked(),
            },
        })
    };
    view! {
        <aside id="left" class="panel">
            <div class="tabs" role="tablist"><button role="tab" aria-selected="true">"Media"</button></div>
            <div class="bar"><button class="b box" on:click=add>"Add files"</button></div>
            <div class="scroll">
                <Show when=move || files().is_empty()><p class="none">"No files yet"</p></Show>
                <For each=files key=|(id, name)| (*id, name.clone()) let((_, name))>
                    <div class="file"><div class="pic"></div><div class="what"><div class="name">{name}</div></div></div>
                </For>
            </div>
        </aside>
    }
}

/// For the interface engineer.
#[component]
pub fn RightPanel() -> impl IntoView {
    view! {
        <aside id="right" class="panel">
            <div class="tabs" role="tablist"><button role="tab" aria-selected="true">"Details"</button></div>
            <div class="scroll"></div>
        </aside>
    }
}
