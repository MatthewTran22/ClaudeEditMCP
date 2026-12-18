//! Finds out whether the window can jump around in a file itself, so that no copy has to be made.

use std::cell::RefCell;
use std::collections::HashSet;

use editor_core::MediaId;
use editor_messages::{Plays, Request, address};
use editor_ui_state::editor;
use futures_util::future::{Either, select};
use gloo_timers::future::TimeoutFuture;
use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::HtmlVideoElement;

thread_local! {
    static TRIED: RefCell<HashSet<MediaId>> = RefCell::new(HashSet::new());
}

/// Tries the file once and tells the engine. Jumps under this many milliseconds are good. (The play copy of
/// an 8 hour recording jumps in 110 ms at the median and 200 ms at the slowest, a busy computer more: a
/// verdict of "slowly" makes the engine encode a second, smaller copy of the whole file in pieces of 10
/// seconds, which stops the picture at every piece, so only a file that really jumps slowly gets it.)
const GOOD_JUMP_MS: f64 = 250.0;

pub fn check(media: MediaId) {
    if !TRIED.with(|t| t.borrow_mut().insert(media)) {
        return;
    }
    // The editor is taken here, inside the page's reactive owner. After an `await` there is no owner any
    // more, and asking for it then panicked: the answer never reached the engine, and the page was left
    // in pieces (every closure after it "invoked after being dropped").
    let e = editor();
    // A long video is played as its play copy, so that is what is tried.
    let address = {
        let project = e.project.get_untracked();
        let file = project.media(media);
        if crate::pure::opens_as_copy(
            file.and_then(|m| m.kind.length()),
            file.is_some_and(|m| m.kind.size().is_some()),
        ) {
            address::play(media)
        } else {
            address::original(media)
        }
    };
    wasm_bindgen_futures::spawn_local(async move {
        let how = try_file(&address).await;
        e.send(Request::OriginalPlays { media, how });
    });
}

async fn try_file(address: &str) -> Plays {
    let Some(video) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.create_element("video").ok())
        .and_then(|e| e.dyn_into::<HtmlVideoElement>().ok())
    else {
        return Plays::Not;
    };
    video.set_muted(true);
    video.set_preload("auto");
    video.set_src(address);
    let how = jumps(&video).await;
    video.remove_attribute("src").ok();
    video.load();
    how
}

async fn jumps(video: &HtmlVideoElement) -> Plays {
    if !happened(video, "loadedmetadata").await {
        return Plays::Not;
    }
    let length = video.duration();
    if !length.is_finite() || length <= 0.0 {
        return Plays::Not;
    }
    let now = || {
        web_sys::window()
            .and_then(|w| w.performance())
            .map_or(0.0, |p| p.now())
    };
    let mut took = Vec::new();
    // The first jump also waits for the file to open, so it is not counted.
    for (i, part) in [0.1, 0.4, 0.7, 0.25, 0.85].into_iter().enumerate() {
        let start = now();
        video.set_current_time(length * part);
        if !happened(video, "seeked").await {
            return Plays::Not;
        }
        if i > 0 {
            took.push(now() - start);
        }
    }
    took.sort_by(f64::total_cmp);
    if took[took.len() / 2] < GOOD_JUMP_MS {
        Plays::Well
    } else {
        Plays::Slowly
    }
}

/// True when the event comes, false on an error or after ten seconds.
async fn happened(video: &HtmlVideoElement, event: &str) -> bool {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let yes = resolve.clone();
        let ok = Closure::once_into_js(move || {
            yes.call1(&JsValue::NULL, &JsValue::TRUE).ok();
        });
        let no = Closure::once_into_js(move || {
            resolve.call1(&JsValue::NULL, &JsValue::FALSE).ok();
        });
        // Each listener is heard once. A closure made with `once_into_js` that is called a second time (the
        // next "seeked" of the same file) throws "closure invoked ... after being dropped".
        let once = web_sys::AddEventListenerOptions::new();
        once.set_once(true);
        video
            .add_event_listener_with_callback_and_add_event_listener_options(
                event,
                ok.unchecked_ref(),
                &once,
            )
            .ok();
        video
            .add_event_listener_with_callback_and_add_event_listener_options(
                "error",
                no.unchecked_ref(),
                &once,
            )
            .ok();
    });
    let answer = Box::pin(JsFuture::from(promise));
    match select(answer, Box::pin(TimeoutFuture::new(10_000))).await {
        Either::Left((value, _)) => value.is_ok_and(|v| v.is_truthy()),
        Either::Right(_) => false,
    }
}
