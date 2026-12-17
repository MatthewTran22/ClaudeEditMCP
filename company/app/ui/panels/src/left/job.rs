//! The line at the bottom of the panel, while something runs in the background.

use editor_messages::{JobState, Request};
use editor_ui_kit::Entry;
use editor_ui_state::editor;
use leptos::prelude::*;

use super::Local;
use super::say;

#[component]
pub fn JobLine() -> impl IntoView {
    let e = editor();
    let local = expect_context::<Local>();
    let job = move || say::shown_job(&e.jobs.read()).cloned();
    // Click for the whole list, with a way to stop each one.
    let list = move |ev: web_sys::MouseEvent| {
        let mut entries = Vec::new();
        for job in e.jobs.get_untracked().iter().filter(|j| {
            matches!(
                j.state,
                JobState::Running | JobState::Waiting | JobState::Paused
            )
        }) {
            let (short, long) = say::job_line(job);
            entries.push(Entry::Say(format!("{short}{}", long.unwrap_or_default())));
            let id = job.id;
            entries.push(Entry::item("Stop this", move || {
                editor().send(Request::CancelJob { job: id })
            }));
        }
        if !entries.is_empty() {
            let rect = ev
                .current_target()
                .and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok())
                .map(|el| el.get_bounding_client_rect());
            let (x, y) = rect.map_or((0.0, 0.0), |r| {
                (r.left(), r.top() - 8.0 - 30.0 * entries.len() as f64)
            });
            local.menus.open_at(x, y.max(4.0), entries);
        }
    };
    view! {
        {move || job().map(|job| {
            let (short, long) = say::job_line(&job);
            // The name of the file may be long and is the part that gives way: the percent stays.
            let rest = short.strip_prefix(job.title.as_str()).unwrap_or_default().to_string();
            let paused = job.state == JobState::Paused;
            view! {
                <div id="job" style=format!("--done:{}%", job.percent)>
                    <button class="text" on:click=list title="Show everything that is running">
                        <span class="what">{job.title.clone()}</span><span class="rest">{rest}<span class="long">{long}</span></span>
                    </button>
                    <button class="b" on:click=move |_| e.send(Request::PauseJobs { paused: !paused })>
                        {if paused { "Resume" } else { "Pause" }}
                    </button>
                </div>
            }
        })}
    }
}
