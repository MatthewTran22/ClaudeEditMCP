//! The elements on the stage. One for each layer, kept from frame to frame so that a video is not
//! reloaded at every step. A clip that is about to start gets its element early, already at its first
//! picture, so that a cut shows no gap.

use std::collections::{HashMap, HashSet};

use editor_core::layers::{Layer, LayerKey, Paint};
use editor_core::{MediaId, Project, Ticks};
use editor_messages::{MediaStatus, PlayFrom, address};
use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use web_sys::{
    CanvasRenderingContext2d, HtmlCanvasElement, HtmlElement, HtmlImageElement, HtmlVideoElement,
};

use crate::pure::{
    SPARE_VIDEOS, inside_window, layer_css, needs_seek, opens_in_windows, source_of, video_trouble,
    window_css,
};
use crate::text;

thread_local! {
    /// Files whose windows did not work (the engine could not make one): they are opened as a whole.
    static NO_WINDOWS: std::cell::RefCell<HashSet<MediaId>> = std::cell::RefCell::new(HashSet::new());
}

thread_local! {
    /// The windows the page asked the engine to make ahead of time, the latest few. The engine keeps
    /// `KEPT` windows of a file, so this list is as short.
    static WARMED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Asks the engine to make the windows of videos that start soon, so that a cut finds its picture ready:
/// a window is made on the first ask, which takes about a second. Only a header comes back.
pub fn warm(layers: &[Layer], what: &Show) {
    for layer in layers {
        let Paint::Video { media, at, .. } = &layer.paint else {
            continue;
        };
        let plays = what.media.get(media).map(|s| s.plays.clone()).unwrap_or_default();
        let (url, _) = source_of(*media, &plays, *at, in_windows(what.project, *media));
        if !url.contains("/window/") {
            continue;
        }
        let new = WARMED.with(|w| {
            let mut w = w.borrow_mut();
            if w.contains(&url) {
                return false;
            }
            w.push(url.clone());
            if w.len() > 6 {
                w.remove(0);
            }
            true
        });
        if new {
            wasm_bindgen_futures::spawn_local(async move {
                let _ = gloo_net::http::Request::get(&url)
                    .method(gloo_net::http::Method::HEAD)
                    .send()
                    .await;
            });
        }
    }
}

/// Whether a file is opened through windows now.
fn in_windows(project: &Project, media: MediaId) -> bool {
    let file = project.media(media);
    let failed = NO_WINDOWS.with(|n| n.borrow().contains(&media));
    opens_in_windows(
        file.and_then(|m| m.kind.length()),
        file.is_some_and(|m| m.kind.size().is_some()),
        failed,
    )
}

/// How long before a cut the next video starts running, hidden, in seconds.
const PREROLL: f64 = 0.1;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Video,
    Image,
    Text,
    Box,
    /// Characters, props, bubbles and decor: drawn by `editor_draw`, the export's drawer, into a canvas.
    Canvas,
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
    /// The boxes that cut off what lies outside a split's cell, one for each windowed layer.
    windows: HashMap<LayerKey, HtmlElement>,
    /// The clock runs: videos are playing, not standing at exact places.
    moving: bool,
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
            windows: HashMap::new(),
            moving: false,
        }
    }

    pub fn show(&mut self, what: &Show) -> Seen {
        self.moving = what.running;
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
        let dropped: Vec<LayerKey> = self
            .windows
            .keys()
            .filter(|k| !wanted.contains(k))
            .copied()
            .collect();
        for key in dropped {
            self.leave_window(key);
        }
        seen
    }

    /// A windowed layer sits in a box of the window's size that cuts off the rest; one that has no window
    /// any more goes back to the stage.
    fn sit_in_window(&mut self, layer: &Layer, z: usize, height: f64) {
        let Some(el) = self.entries.get(&layer.key).map(|e| e.el.clone()) else {
            return;
        };
        let Some(css) = window_css(layer, height) else {
            self.leave_window(layer.key);
            if !is_child_of(&el, &self.root) {
                self.root.append_child(&el).ok();
            }
            return;
        };
        let wrapper = match self.windows.get(&layer.key) {
            Some(wrapper) => wrapper.clone(),
            None => {
                let made = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.create_element("div").ok())
                    .and_then(|e| e.dyn_into::<HtmlElement>().ok());
                let Some(made) = made else { return };
                made.set_class_name("layer cell-box");
                self.windows.insert(layer.key, made.clone());
                made
            }
        };
        wrapper.style().set_css_text(&css);
        wrapper.style().set_property("z-index", &z.to_string()).ok();
        if !is_child_of(&el, &wrapper) {
            wrapper.append_child(&el).ok();
        }
        if !is_child_of(&wrapper, &self.root) {
            self.root.append_child(&wrapper).ok();
        }
    }

    /// Takes the box away, and puts what was in it back on the stage.
    fn leave_window(&mut self, key: LayerKey) {
        if let Some(wrapper) = self.windows.remove(&key) {
            while let Some(child) = wrapper.first_child() {
                self.root.append_child(&child).ok();
            }
            wrapper.remove();
        }
    }

    fn place(&mut self, layer: &Layer, z: usize, visible: bool, what: &Show, seen: &mut Seen) {
        let kind = match &layer.paint {
            Paint::Video { .. } => Kind::Video,
            Paint::Image { .. } | Paint::Loop { .. } | Paint::Frozen { .. } => Kind::Image,
            Paint::Text { .. } => Kind::Text,
            // Characters and props are drawn from slice P2 on: an empty box until then.
            Paint::Colour { .. } | Paint::BlurBox => Kind::Box,
            Paint::Figure { .. }
            | Paint::Prop { .. }
            | Paint::Bubble { .. }
            | Paint::Decor { .. } => Kind::Canvas,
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
                    source_of(*media, &plays, *at, in_windows(what.project, *media)).0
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
        let windowed = layer.window.is_some();
        let style = entry.el.style();
        style.set_css_text(&layer_css(&inside_window(layer), height));
        style
            .set_property("z-index", &if windowed { 0 } else { z }.to_string())
            .ok();
        self.sit_in_window(layer, z, height);
        let Some(entry) = self.entries.get_mut(&layer.key) else {
            return;
        };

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
                    let (url, seconds) = source_of(*media, &plays, *at, in_windows(what.project, *media));
                    if entry.url != url {
                        video.set_src(&url);
                        entry.url = url;
                    }
                    // A window that could not be made: from now on this file is opened as a whole.
                    if video.error().is_some() && entry.url.contains("/window/") {
                        NO_WINDOWS.with(|n| n.borrow_mut().insert(*media));
                        entry.url.clear();
                        what.redraw.update(|n| *n += 1);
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
                lead,
                one_line,
                round,
            } => {
                let url = text::picture(
                    text,
                    look,
                    highlight,
                    (lead, *one_line, *round),
                    layer.width,
                    what.frame,
                    what.redraw,
                );
                match (url, entry.el.clone().dyn_into::<HtmlImageElement>()) {
                    (Some(url), Ok(img)) => {
                        if entry.url != url {
                            img.set_src(&url);
                            entry.url = url;
                        }
                        // Its picture is as wide as it is, as a part of the frame the words were drawn for.
                        let mut wide = img.natural_width() as f64 / what.frame.0.max(1) as f64;
                        if let Some(win) = layer.window {
                            wide /= f64::from(win.width.max(1e-4));
                        }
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
            Paint::BlurBox => {}
            Paint::Figure { .. }
            | Paint::Prop { .. }
            | Paint::Bubble { .. }
            | Paint::Decor { .. } => {
                let stage = (f64::from(self.root.client_width()), height);
                draw_canvas(entry, layer, what, stage);
            }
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
            Ok(video) if self.spare.len() < SPARE_VIDEOS => {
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
            Kind::Canvas => "canvas",
        };
        let el = document.create_element(name).ok()?;
        el.set_class_name("layer");
        let el: HtmlElement = el.dyn_into().ok()?;
        match kind {
            Kind::Video => {
                let video: HtmlVideoElement = el.clone().dyn_into().ok()?;
                // The sound is the sound of the whole edit, from the engine. A video makes none.
                video.set_muted(true);
                self.draw_again_on(&video, &["loadeddata", "canplay", "seeked", "error"]);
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

    /// Lets go of the videos kept for the next jump. Each one of a long recording holds about 190 MB.
    /// Does nothing while playing.
    pub fn release_idle(&mut self) {
        if !self.moving {
            self.drop_spares();
        }
    }

    fn drop_spares(&mut self) {
        for (_, video) in self.spare.drain(..) {
            free(&Entry {
                el: video.unchecked_into(),
                kind: Kind::Video,
                url: String::new(),
            });
        }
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
        self.moving = what.running;
        for (_, entry) in self.entries.drain() {
            free(&entry);
        }
        for (_, wrapper) in self.windows.drain() {
            wrapper.remove();
        }
        // The file plays in the element below: the videos kept for the reel would only hold memory.
        self.drop_spares();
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
            self.draw_again_on(&video, &["loadeddata", "canplay", "seeked", "error"]);
            video.set_preload("auto");
            video.set_attribute("playsinline", "").ok();
            self.root.append_child(&video).ok();
            self.direct = Some((video, String::new()));
        }
        if let Some((video, url)) = &mut self.direct {
            let (address, seconds) = source_of(media, &plays, at, in_windows(what.project, media));
            if *url != address {
                video.set_src(&address);
                *url = address;
            }
            // A window that could not be made: from now on this file is opened as a whole.
            if video.error().is_some() && url.contains("/window/") {
                NO_WINDOWS.with(|n| n.borrow_mut().insert(media));
                url.clear();
                what.redraw.update(|n| *n += 1);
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
        // A window begins somewhere in the file: its seconds are counted from there.
        self.direct
            .as_ref()
            .map(|(v, url)| (crate::pure::start_of(url) + v.current_time(), v.ended()))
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

/// Whether `el` sits directly in `parent`.
fn is_child_of(el: &HtmlElement, parent: &HtmlElement) -> bool {
    let parent: &web_sys::Node = parent.as_ref();
    el.parent_element()
        .is_some_and(|p| p.is_same_node(Some(parent)))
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

/// Redraws a character, prop, bubble or decor into its canvas with `editor_draw`, the drawer of the export, at
/// the size it is shown at (times the screen's pixel ratio). Only when the pose or the size changed: a
/// character at rest costs nothing after its first frame.
fn draw_canvas(entry: &mut Entry, layer: &Layer, what: &Show, stage: (f64, f64)) {
    let Ok(canvas) = entry.el.clone().dyn_into::<HtmlCanvasElement>() else {
        return;
    };
    let dpr = web_sys::window().map_or(1.0, |w| w.device_pixel_ratio());
    let (pw, ph) = (
        (f64::from(layer.width) * stage.0 * dpr).round().max(2.0) as u32,
        (f64::from(layer.height) * stage.1 * dpr).round().max(2.0) as u32,
    );
    let picture = match &layer.paint {
        Paint::Figure { figure, .. } => what
            .project
            .figures
            .iter()
            .find(|f| f.id == *figure)
            .and_then(|f| f.picture)
            .and_then(|m| picture_of(m, what.redraw)),
        _ => None,
    };
    let key = format!(
        "{pw}x{ph}|{}|{}",
        picture.is_some(),
        serde_json::to_string(&layer.paint).unwrap_or_default()
    );
    if entry.url == key {
        return;
    }
    entry.url = key;
    let Some(pix) = editor_draw::draw_layer(&layer.paint, &what.project.figures, pw, ph, None)
    else {
        return;
    };
    // Setting the size clears the canvas.
    canvas.set_width(pw);
    canvas.set_height(ph);
    let Some(ctx) = context_of(&canvas) else {
        return;
    };
    let straight = editor_draw::straight_rgba(&pix);
    let Ok(data) = web_sys::ImageData::new_with_u8_clamped_array_and_sh(
        wasm_bindgen::Clamped(&straight),
        pw,
        ph,
    ) else {
        return;
    };
    match picture {
        // The person's picture first, the shapes over it.
        Some(img) => {
            ctx.draw_image_with_html_image_element_and_dw_and_dh(
                &img,
                0.0,
                0.0,
                f64::from(pw),
                f64::from(ph),
            )
            .ok();
            let shapes = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.create_element("canvas").ok())
                .and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok());
            if let Some(shapes) = shapes {
                shapes.set_width(pw);
                shapes.set_height(ph);
                if let Some(over) = context_of(&shapes) {
                    over.put_image_data(&data, 0.0, 0.0).ok();
                    ctx.draw_image_with_html_canvas_element(&shapes, 0.0, 0.0)
                        .ok();
                }
            }
        }
        None => {
            ctx.put_image_data(&data, 0.0, 0.0).ok();
        }
    }
}

fn context_of(canvas: &HtmlCanvasElement) -> Option<CanvasRenderingContext2d> {
    canvas
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|c| c.dyn_into::<CanvasRenderingContext2d>().ok())
}

thread_local! {
    /// The pictures that characters are made of, by file.
    static PICTURES: std::cell::RefCell<HashMap<MediaId, HtmlImageElement>> =
        std::cell::RefCell::new(HashMap::new());
}

/// The person's picture, once it has loaded. The page draws again when it arrives.
fn picture_of(media: MediaId, redraw: RwSignal<u32>) -> Option<HtmlImageElement> {
    PICTURES.with(|all| {
        let mut all = all.borrow_mut();
        let img = all.entry(media).or_insert_with(|| {
            let img = HtmlImageElement::new().expect("image");
            let again =
                Closure::<dyn FnMut()>::new(move || redraw.update(|n| *n += 1)).into_js_value();
            img.add_event_listener_with_callback("load", again.unchecked_ref())
                .ok();
            img.set_src(&address::original(media));
            img
        });
        (img.complete() && img.natural_width() > 0).then(|| img.clone())
    })
}
