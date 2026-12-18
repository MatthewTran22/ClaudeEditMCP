//! Words on the picture are drawn by the engine, with the same code as the export, and come as PNGs.

use std::cell::RefCell;
use std::collections::HashMap;

use editor_core::TextLook;
use editor_core::layers::Highlight;
use editor_messages::{TextPicture, address::TEXT};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

thread_local! {
    /// The address of a finished picture, or None while it is being drawn.
    static PICTURES: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
}

/// The picture of these words, or None until the engine has drawn it. `redraw` goes up when it has.
pub fn picture(
    text: &str,
    look: &TextLook,
    highlight: &Option<Highlight>,
    chat: (&Option<(String, String)>, bool, f32),
    widest: f32,
    frame: (u32, u32),
    redraw: RwSignal<u32>,
) -> Option<String> {
    let what = TextPicture {
        text: text.to_string(),
        look: look.clone(),
        highlight: highlight.clone(),
        widest,
        frame_width: frame.0,
        frame_height: frame.1,
        lead: chat.0.clone(),
        one_line: chat.1,
        round: chat.2,
    };
    let key = serde_json::to_string(&what).unwrap_or_default();
    let known = PICTURES.with(|p| p.borrow().get(&key).cloned());
    if let Some(done) = known {
        return done;
    }
    PICTURES.with(|p| {
        let mut all = p.borrow_mut();
        // Words change as they are typed; do not keep every version.
        if all.len() > 64 {
            all.clear();
        }
        all.insert(key.clone(), None)
    });
    wasm_bindgen_futures::spawn_local(async move {
        let address = fetch(&what).await;
        PICTURES.with(|p| p.borrow_mut().insert(key, address));
        redraw.update(|n| *n += 1);
    });
    None
}

async fn fetch(what: &TextPicture) -> Option<String> {
    let response = gloo_net::http::Request::post(TEXT)
        .json(what)
        .ok()?
        .send()
        .await
        .ok()?;
    if !response.ok() {
        return None;
    }
    let bytes = response.binary().await.ok()?;
    let array = js_sys::Uint8Array::from(bytes.as_slice());
    let parts = js_sys::Array::of1(&array);
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("image/png");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).ok()?;
    web_sys::Url::create_object_url_with_blob(blob.unchecked_ref()).ok()
}
