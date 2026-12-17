//! Files dragged over the window, dropped or pasted. In the app the engine sees them and sends events,
//! with real paths. In a browser the page sees them, and uploads a copy. Both end up in
//! `Editor::files_over` and `Request::Import`, so no other part needs to know the difference.

use editor_core::{Refused, refused};
use editor_messages::{ImportTo, Request, address};
use gloo_net::http;
use leptos::prelude::*;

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
    let anywhere = ImportTo::Smart { timeline: editor.open_timeline.get_untracked() };
    let to = editor.landing.get_untracked().unwrap_or(anywhere);
    editor.files_over.set(None);
    editor.landing.set(None);
    editor.send(Request::Import { paths, to });
}

/// Store bytes as a file in the project. Gives its path, for `Request::Import`.
pub async fn upload(name: &str, bytes: web_sys::Blob) -> Result<String, Refused> {
    let lost = |e: gloo_net::Error| refused("no_engine", format!("The editor does not answer: {e}"));
    let request = http::Request::post(address::UPLOAD).query([("name", name)]).body(bytes).map_err(lost)?;
    request.send().await.map_err(lost)?.json::<Result<String, Refused>>().await.map_err(lost)?
}
