//! Files dragged over the window, dropped, picked or pasted. In the app the engine sees them and sends
//! events, with real paths. In a browser the page sees them, and uploads a copy. Both end up in
//! `Editor::files_over` and `Request::Import`, so no other part needs to know the difference.

use editor_core::{Refused, refused};
use editor_messages::{ImportTo, Request, address};
use gloo_net::http;
use leptos::ev;
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use crate::Editor;

/// Files in the air above the window, in page pixels.
///
/// Whoever lies under them shows where they will land and writes that in `Editor::landing`: the timeline
/// for its lanes, the preview for an overlay, the media list for `ImportTo::List`.
#[derive(Clone, Debug, PartialEq)]
pub struct DropSpot {
    pub x: f64,
    pub y: f64,
    pub names: Vec<String>,
}

/// The files were let go.
pub async fn drop_files(editor: Editor, x: f64, y: f64, paths: Vec<String>) {
    editor.files_over.update(|over| {
        let names = over.take().map(|o| o.names).unwrap_or_default();
        *over = Some(DropSpot { x, y, names });
    });
    // One moment for the part under the mouse to write `landing` for this last place.
    gloo_timers::future::TimeoutFuture::new(0).await;
    let anywhere = ImportTo::Smart {
        timeline: editor.open_timeline.get_untracked(),
    };
    let to = editor.landing.get_untracked().unwrap_or(anywhere);
    editor.files_over.set(None);
    editor.landing.set(None);
    editor.send(Request::Import { paths, to });
}

/// Store bytes as a file in the project. Gives its path, for `Request::Import`.
pub async fn upload(name: &str, bytes: web_sys::Blob) -> Result<String, Refused> {
    let lost =
        |e: gloo_net::Error| refused("no_engine", format!("The editor does not answer: {e}"));
    let request = http::Request::post(address::UPLOAD)
        .query([("name", name)])
        .body(bytes)
        .map_err(lost)?;
    request
        .send()
        .await
        .map_err(lost)?
        .json::<Result<String, Refused>>()
        .await
        .map_err(lost)?
}

/// Ask for files to add: the Windows file window in the app, the browser's own in a browser.
pub fn add_files(editor: Editor, to: ImportTo) {
    if editor.has_window.get_untracked() {
        editor.send(Request::PickFiles { to });
        return;
    }
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Ok(field) = document.create_element("input") else {
        return;
    };
    let Ok(field) = field.dyn_into::<web_sys::HtmlInputElement>() else {
        return;
    };
    field.set_type("file");
    field.set_multiple(true);
    field.set_accept("video/*,image/*,audio/*,.mkv,.mov,.m4a");
    let chosen = field.clone();
    // The field lives only as long as this closure, which the browser keeps until the person chooses.
    let on_change = Closure::once_into_js(move || {
        if let Some(files) = chosen.files() {
            spawn_local(import_browser_files(editor, files_of(&files), to));
        }
    });
    field.set_onchange(Some(on_change.unchecked_ref()));
    field.click();
}

fn files_of(list: &web_sys::FileList) -> Vec<web_sys::File> {
    (0..list.length()).filter_map(|i| list.get(i)).collect()
}

/// Upload what a browser gives us, one after the other, then import the copies.
async fn import_browser_files(editor: Editor, files: Vec<web_sys::File>, to: ImportTo) {
    let paths = upload_all(editor, files).await;
    if !paths.is_empty() {
        editor.send(Request::Import { paths, to });
    }
}

async fn upload_all(editor: Editor, files: Vec<web_sys::File>) -> Vec<String> {
    let mut paths = Vec::new();
    for file in files {
        match upload(&file.name(), file.into()).await {
            Ok(path) => paths.push(path),
            Err(problem) => editor.tell(&problem.message, false),
        }
    }
    paths
}

/// Listen to the page's own drag and paste events. Only a browser needs this: in the app the window
/// takes files away from the page before it sees them, and the engine reads the clipboard.
pub(crate) fn install(editor: Editor) {
    window_event_listener(ev::dragenter, move |e: web_sys::DragEvent| over(editor, &e));
    window_event_listener(ev::dragover, move |e: web_sys::DragEvent| over(editor, &e));
    window_event_listener(ev::dragleave, move |e: web_sys::DragEvent| {
        // Leaving a part of the page into another one is not leaving the window.
        if e.related_target().is_none() && editor.files_over.get_untracked().is_some() {
            editor.files_over.set(None);
            editor.landing.set(None);
        }
    });
    window_event_listener(ev::drop, move |e: web_sys::DragEvent| {
        let Some(files) = e
            .data_transfer()
            .filter(has_files)
            .and_then(|t| t.files())
            .map(|l| files_of(&l))
        else {
            return;
        };
        e.prevent_default();
        let (x, y) = (f64::from(e.client_x()), f64::from(e.client_y()));
        spawn_local(async move {
            let paths = upload_all(editor, files).await;
            if !paths.is_empty() {
                drop_files(editor, x, y, paths).await;
            }
        });
    });
    window_event_listener(ev::paste, move |e: web_sys::ClipboardEvent| {
        // In the app Ctrl+V asks the engine, which reads the Windows clipboard and knows the paths.
        if editor.has_window.get_untracked() || typing_in_a_field(&e) {
            return;
        }
        let Some(files) = e
            .clipboard_data()
            .and_then(|c| c.files())
            .map(|l| files_of(&l))
            .filter(|f| !f.is_empty())
        else {
            return;
        };
        e.prevent_default();
        let on_the_timeline = ImportTo::Lane {
            timeline: editor.open_timeline.get_untracked(),
            lane: editor_core::LaneKind::Overlay,
            at: editor.playhead.get_untracked(),
        };
        let to = editor.landing.get_untracked().unwrap_or(on_the_timeline);
        spawn_local(import_browser_files(editor, files, to));
    });
}

fn has_files(transfer: &web_sys::DataTransfer) -> bool {
    let types = transfer.types();
    (0..types.length()).any(|i| types.get(i).as_string().as_deref() == Some("Files"))
}

fn over(editor: Editor, e: &web_sys::DragEvent) {
    let Some(transfer) = e.data_transfer().filter(has_files) else {
        return;
    };
    // Without this the browser would open the file instead of letting it be dropped.
    e.prevent_default();
    // The names are secret until the drop. The kinds are not.
    let items = transfer.items();
    let names = (0..items.length())
        .map(|i| {
            items
                .get(i)
                .map(|item| item.type_())
                .unwrap_or_default()
                .split('/')
                .next()
                .unwrap_or("file")
                .to_string()
        })
        .collect();
    editor.files_over.set(Some(DropSpot {
        x: f64::from(e.client_x()),
        y: f64::from(e.client_y()),
        names,
    }));
}

fn typing_in_a_field(e: &web_sys::ClipboardEvent) -> bool {
    let Some(target) = e
        .target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return false;
    };
    let tag = target.tag_name().to_lowercase();
    tag == "input" || tag == "textarea" || target.is_content_editable()
}
