//! The two lines to the engine: requests over HTTP, events over a web socket.

use editor_core::{Refused, refused};
use editor_messages::{Event, Reply, Request, address};
use futures_util::StreamExt;
use gloo_net::http;
use gloo_net::websocket::{Message, futures::WebSocket};
use leptos::task::spawn_local;

use crate::Editor;

/// Ask the engine and wait for the answer.
pub async fn ask(request: Request) -> Result<Reply, Refused> {
    let lost =
        |e: gloo_net::Error| refused("no_engine", format!("The editor does not answer: {e}"));
    let response = http::Request::post(address::API)
        .json(&request)
        .map_err(lost)?
        .send()
        .await
        .map_err(lost)?;
    response
        .json::<Result<Reply, Refused>>()
        .await
        .map_err(lost)?
}

/// Listen for as long as the page lives. After a break, ask for everything again.
pub fn listen(editor: Editor) {
    spawn_local(async move {
        loop {
            if let Ok(mut socket) = WebSocket::open(&events_address()) {
                // The first event is `Reopened`, which loads everything. It comes only once the engine is
                // listening for changes, so nothing falls between the two.
                while let Some(Ok(message)) = socket.next().await {
                    let Message::Text(text) = message else {
                        continue;
                    };
                    match serde_json::from_str::<Event>(&text) {
                        Ok(event) => editor.take_event(event).await,
                        Err(error) => leptos::logging::error!("unreadable event: {error}"),
                    }
                }
            }
            editor.lost_engine();
            gloo_timers::future::TimeoutFuture::new(500).await;
        }
    });
}

fn events_address() -> String {
    let host = web_sys::window()
        .and_then(|w| w.location().host().ok())
        .unwrap_or_default();
    format!("ws://{host}{}", address::EVENTS)
}
