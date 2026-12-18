//! The elements on the stage. One for each layer, kept from frame to frame so that a video is not
//! reloaded at every step. A clip that is about to start gets its element early, already at its first
//! picture, so that a cut shows no gap.

use std::collections::{HashMap, HashSet};

use editor_core::layers::{Layer, LayerKey, Paint};
use editor_core::{MediaId, Project, Ticks};
use editor_messages::{MediaStatus, PlayFrom, address};
use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use web_sys::{HtmlElement, HtmlImageElement, HtmlVideoElement};

use crate::pure::{layer_css, needs_seek, source_of, video_trouble};
use crate::text;

/// How long before a cut the next video starts running, hidden, in seconds.
const PREROLL: f64 = 0.1;
/// How many unused videos are kept open.
const SPARE: usize = 4;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Video,
    Image,
    Text,
    Box,
}

struct Entry {
    el: HtmlElement,
    kind: Kind,
    url: String,
}

/// What the stage needs to know to show one moment.
pub struct Show<'a> {
    pub layers: &'a [Layer],
    /// Videos that start soon. They are made ready but not shown.
    pub coming: &'a [Layer],
    /// Seconds until they start.
    pub coming_in: f64,
    /// The sound clock runs, so videos run too instead of being put at exact places.
    pub running: bool,
    /// Speed of the whole preview; only 1 lets videos run on their own.
    pub speed: f64,
    pub project: &'a Project,
    pub media: &'a HashMap<MediaId, MediaStatus>,
    /// Frame in pixels as the engine draws words for it.
    pub frame: (u32, u32),
    pub redraw: RwSignal<u32>,
}

/// What the stage found out while showing.
#[derive(Default)]
pub struct Seen {
    /// Name of a file that is gone or cannot be played.
    pub missing: Option<String>,
    /// What to say over a picture that is not there yet, or cannot be: "Opening ...", or why not.
    pub note: Option<String>,
    /// Files whose way of playing is not known yet.
    pub to_try: Vec<MediaId>,
}

pub struct Scene {
    root: HtmlElement,
    entries: HashMap<LayerKey, Entry>,
    /// A file played as it is: raw footage, or the source view. It has sound.
    direct: Option<(HtmlVideoElement, String)>,
    /// Videos no layer uses now, with the file they have open. A jump takes one that already has the
    /// right file, so that only a seek is left to do.
    spare: Vec<(String, HtmlVideoElement)>,
    on_load: Closure<dyn FnMut()>,
    redraw: RwSignal<u32>,
}

impl Scene {
    pub fn new(root: HtmlElement, redraw: RwSignal<u32>) -> Scene {
        Scene {
            root,
            entries: HashMap::new(),
            direct: None,
            spare: Vec::new(),
            // Words get their size from their picture, which is not known until it has loaded.
            on_load: Closure::new(move || redraw.update(|n| *n += 1)),
            redraw,
        }
    }

    pub fn show(&mut self, what: &Show) -> Seen {
        self.stop_direct();
        let mut seen = Seen::default();
        let mut wanted = HashSet::new();
        for (z, layer) in what.layers.iter().enumerate() {
            wanted.insert(layer.key);
            self.place(layer, z, true, what, &mut seen);
        }
        for layer in what.coming {
            if wanted.insert(layer.key) {
                self.place(layer, 0, false, what, &mut seen);
            }
        }
        let gone: Vec<LayerKey> = self
            .entries
            .keys()
            .filter(|k| !wanted.contains(k))
            .copied()
            .collect();
        for key in gone {
            if let Some(entry) = self.entries.remove(&key) {
                self.put_away(entry);
            }
        }
        seen
    }

    fn place(&mut self, layer: &Layer, z: usize, visible: bool, what: &Show, seen: &mut Seen) {
        let kind = match &layer.paint {
            Paint::Video { .. } => Kind::Video,
            Paint::Image { .. } | Paint::Loop { .. } | Paint::Frozen { .. } => Kind::Image,
            Paint::Text { .. } => Kind::Text,
            // Characters and props are drawn from slice P2 on: an empty box until then.
            Paint::Colour { .. }
            | Paint::BlurBox
            | Paint::Figure { .. }
            | Paint::Prop { .. }
            | Paint::Bubble { .. }
            | Paint::Decor { .. } => Kind::Box,
        };
        if self.entries.get(&layer.key).is_some_and(|e| e.kind != kind)
            && let Some(old) = self.entries.remove(&layer.key)
        {
            self.put_away(old);
        }
        if !self.entries.contains_key(&layer.key) {
            let want = match &layer.paint {
                Paint::Video { media, at, .. } => {
                    let plays = what
                        .media
                        .get(media)
                        .map(|s| s.plays.clone())
                        .unwrap_or_default();
                    source_of(*media, &plays, *at).0
                }
                _ => String::new(),
            };
            let entry = match self.take_spare(kind, &want) {
                Some(entry) => entry,
                None => {
                    let Some(el) = self.make(kind) else { return };
                    Entry {
                        el,
                        kind,
                        url: String::new(),
                    }
                }
            };
            self.entries.insert(layer.key, entry);
        }
        let Some(entry) = self.entries.get_mut(&layer.key) else {
            return;
        };
        let height = self.root.client_height() as f64;
        let mut shown = visible;
        let style = entry.el.style();
        style.set_css_text(&layer_css(layer, height));
        style.set_property("z-index", &z.to_string()).ok();

        match &layer.paint {
            Paint::Video {
                media,
                at,
                speed_percent,
            } => {
                let status = what.media.get(media);
                if let Some(problem) = problem_with(*media, status, what.project) {
                    seen.missing.get_or_insert(problem);
                    shown = false;
                }
                let plays = status.map(|s| s.plays.clone()).unwrap_or_default();
                if matches!(plays, PlayFrom::Unknown) && !seen.to_try.contains(media) {
                    seen.to_try.push(*media);
                }
                if let Ok(video) = entry.el.clone().dyn_into::<HtmlVideoElement>() {
                    let (url, seconds) = source_of(*media, &plays, *at);
                    if entry.url != url {
                        video.set_src(&url);
                        entry.url = url;
                    }
                    let rate = *speed_percent as f64 / 100.0;
                    let free = what.running && what.speed == 1.0;
                    if visible {
                        let name = what
                            .project
                            .media(*media)
                            .map_or("This file".to_string(), |m| m.name.clone());
                        if let Some(note) = video_trouble(
                            &name,
                            video.error().map(|e| e.code()),
                            video.ready_state().into(),
                        ) {
                            seen.note.get_or_insert(note);
                        }
                        drive(&video, seconds, free, rate);
                    } else if free && what.coming_in <= PREROLL {
                        // Already running, so that its first picture is there on time.
                        drive(&video, seconds - what.coming_in * rate, true, rate);
                    } else {
                        // Waiting a little before its first picture: a video that has just been started
                        // needs a moment to show anything.
                        drive(&video, (seconds - PREROLL * rate).max(0.0), false, rate);
                    }
                }
            }
            Paint::Image { media } | Paint::Loop { media, .. } => {
                if let Some(problem) = problem_with(*media, what.media.get(media), what.project) {
                    seen.missing.get_or_insert(problem);
                    shown = false;
                }
                set_image(entry, address::original(*media));
            }
            Paint::Frozen { media, at } => {
                set_image(entry, address::still(*media, *at, 1280));
            }
            Paint::Text {
                text,
                look,
                highlight,
                ..
            } => {
                let url =
                    text::picture(text, look, highlight, layer.width, what.frame, what.redraw);
                match (url, entry.el.clone().dyn_into::<HtmlImageElement>()) {
                    (Some(url), Ok(img)) => {
                        if entry.url != url {
                            img.set_src(&url);
                            entry.url = url;
                        }
                        // Its picture is as wide as it is, as a part of the frame the words were drawn for.
                        let wide = img.natural_width() as f64 / what.frame.0.max(1) as f64;
                        if wide > 0.0 {
                            entry
                                .el
                                .style()
                                .set_property("width", &format!("{:.4}%", wide * 100.0))
                                .ok();
                        } else {
                            shown = false;
                        }
                    }
                    _ => shown = false,
                }
            }
            Paint::Colour { colour } => {
                entry.el.style().set_property("background", colour).ok();
            }
            Paint::BlurBox
            | Paint::Figure { .. }
            | Paint::Prop { .. }
            | Paint::Bubble { .. }
            | Paint::Decor { .. } => {}
        }
        entry
            .el
            .style()
            .set_property("visibility", if shown { "visible" } else { "hidden" })
            .ok();
    }

    fn take_spare(&mut self, kind: Kind, url: &str) -> Option<Entry> {
        if kind != Kind::Video {
            return None;
        }
        let at = self
            .spare
            .iter()
            .position(|(u, _)| u == url)
            .or(if self.spare.is_empty() { None } else { Some(0) })?;
        let (url, video) = self.spare.remove(at);
        Some(Entry {
            el: video.unchecked_into(),
            kind,
            url,
        })
    }

    /// A video that is not wanted now is kept for the next jump, up to a few.
    fn put_away(&mut self, entry: Entry) {
        match entry.el.clone().dyn_into::<HtmlVideoElement>() {
            Ok(video) if self.spare.len() < SPARE => {
                video.pause().ok();
                entry.el.style().set_property("visibility", "hidden").ok();
                self.spare.push((entry.url, video));
            }
            _ => free(&entry),
        }
    }

    /// The stage draws again when one of these events comes, so that "Opening ..." and the reason a video
    /// cannot be shown appear and go away by themselves. One closure for each video, kept for as long as
    /// the page lives: a closure shared with the scene was "invoked after being dropped".
    fn draw_again_on(&self, video: &HtmlVideoElement, events: &[&str]) {
        let redraw = self.redraw;
        let again = Closure::<dyn FnMut()>::new(move || redraw.update(|n| *n += 1)).into_js_value();
        for event in events {
            video
                .add_event_listener_with_callback(event, again.unchecked_ref())
                .ok();
        }
    }

    fn make(&self, kind: Kind) -> Option<HtmlElement> {
        let document = web_sys::window()?.document()?;
        let name = match kind {
            Kind::Video => "video",
            Kind::Image | Kind::Text => "img",
            Kind::Box => "div",
        };
        let el = document.create_element(name).ok()?;
        el.set_class_name("layer");
        let el: HtmlElement = el.dyn_into().ok()?;
        match kind {
            Kind::Video => {
                let video: HtmlVideoElement = el.clone().dyn_into().ok()?;
                // The sound is the sound of the whole edit, from the engine. A video makes none.
                video.set_muted(true);
                self.draw_again_on(&video, &["loadeddata", "error"]);
                video.set_preload("auto");
                video.set_attribute("playsinline", "").ok();
            }
            Kind::Text => {
                el.add_event_listener_with_callback("load", self.on_load.as_ref().unchecked_ref())
                    .ok();
            }
            _ => {}
        }
        self.root.append_child(&el).ok()?;
        Some(el)
    }

    /// Shows a file as it is, with its own sound, for raw footage and the source view.
    pub fn show_direct(
        &mut self,
        media: MediaId,
        at: Ticks,
        running: bool,
        volume: f64,
        what: &Show,
    ) -> Seen {
        let mut seen = Seen::default();
        for (_, entry) in self.entries.drain() {
            free(&entry);
        }
        let status = what.media.get(&media);
        seen.missing = problem_with(media, status, what.project);
        let plays = status.map(|s| s.plays.clone()).unwrap_or_default();
        if matches!(plays, PlayFrom::Unknown) {
            seen.to_try.push(media);
        }
        if self.direct.is_none() {
            let made = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.create_element("video").ok())
                .and_then(|e| e.dyn_into::<HtmlVideoElement>().ok());
            let Some(video) = made else { return seen };
            video.set_class_name("layer direct");
            // The page draws again when the picture arrives or the file turns out not to play, so that
            // "Opening ..." or the reason is shown, and goes away.
            self.draw_again_on(&video, &["loadeddata", "error"]);
            video.set_preload("auto");
            video.set_attribute("playsinline", "").ok();
            self.root.append_child(&video).ok();
            self.direct = Some((video, String::new()));
        }
        if let Some((video, url)) = &mut self.direct {
            let (address, seconds) = source_of(media, &plays, at);
            if *url != address {
                video.set_src(&address);
                *url = address;
            }
            video.set_volume(volume.clamp(0.0, 1.0));
            video.set_muted(false);
            let el: &HtmlElement = video.as_ref();
            el.style()
                .set_property(
                    "visibility",
                    if seen.missing.is_some() {
                        "hidden"
                    } else {
                        "visible"
                    },
                )
                .ok();
            drive(video, seconds, running, 1.0);
            let name = what
                .project
                .media(media)
                .map_or("This file".to_string(), |m| m.name.clone());
            seen.note = video_trouble(&name, video.error().map(|e| e.code()), video.ready_state().into());
        }
        seen
    }

    /// Where the file shown with `show_direct` is, and whether it came to its end.
    pub fn direct_position(&self) -> Option<(f64, bool)> {
        self.direct
            .as_ref()
            .map(|(v, _)| (v.current_time(), v.ended()))
    }

    pub fn stop_direct(&mut self) {
        if let Some((video, _)) = self.direct.take() {
            video.pause().ok();
            video.remove_attribute("src").ok();
            video.load();
            video.remove();
        }
    }

    /// Makes everything stand still, for Pause.
    pub fn pause_all(&mut self) {
        for entry in self.entries.values() {
            if let Ok(video) = entry.el.clone().dyn_into::<HtmlVideoElement>() {
                video.pause().ok();
            }
        }
        if let Some((video, _)) = &self.direct {
            video.pause().ok();
        }
    }
}

/// Runs a video, or puts it exactly at a place.
fn drive(video: &HtmlVideoElement, seconds: f64, run: bool, rate: f64) {
    if run {
        video.set_playback_rate(rate.clamp(0.0625, 16.0));
        if video.paused() {
            // Playing has begun with a press, so this is allowed.
            let _ = video.play();
        }
        if needs_seek(video.current_time(), seconds, true) {
            video.set_current_time(seconds);
        }
    } else {
        if !video.paused() {
            video.pause().ok();
        }
        if needs_seek(video.current_time(), seconds, false) {
            video.set_current_time(seconds);
        }
    }
}

fn set_image(entry: &mut Entry, url: String) {
    if entry.url != url
        && let Ok(img) = entry.el.clone().dyn_into::<HtmlImageElement>()
    {
        img.set_src(&url);
        entry.url = url;
    }
}

fn free(entry: &Entry) {
    if let Ok(video) = entry.el.clone().dyn_into::<HtmlVideoElement>() {
        video.pause().ok();
        video.remove_attribute("src").ok();
        video.load();
    }
    entry.el.remove();
}

fn problem_with(media: MediaId, status: Option<&MediaStatus>, project: &Project) -> Option<String> {
    let name = || {
        project
            .media(media)
            .map_or("a file".to_string(), |m| m.name.clone())
    };
    match status {
        Some(s) if s.missing => Some(format!("Missing: {}", name())),
        _ => None,
    }
}
