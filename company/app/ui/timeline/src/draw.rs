//! Painting the lanes, the ruler and the thin line of stretches on canvases. Only what is in view is
//! painted. Small pictures and waves come from the engine as they are made; what is not there yet is
//! left out, and painted when it arrives.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use editor_core::{Frames, LaneKind, MediaId, Rate, Ticks};
use editor_messages::{MediaStatus, address};
use editor_ui_state::{Selection, View};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlImageElement};

use crate::ruler::Tick;
use crate::scene::{Block, Kind, Scene, Target};

const FONT: &str = "11px \"Segoe UI Variable Small\", \"Segoe UI\", sans-serif";
const NUM: &str = "11px Bahnschrift, \"Segoe UI\", sans-serif";

/// What the mouse is doing right now, as places of the strip.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    /// A line where an edge or a clip will land.
    pub catch: Option<f64>,
    /// A stretch of raw footage being chosen by dragging.
    pub picking: Option<(f64, f64)>,
}

pub struct Frame<'a> {
    pub scene: &'a Scene,
    pub view: View,
    pub strip: &'a editor_core::Strip,
    pub selection: &'a Selection,
    pub statuses: &'a HashMap<MediaId, MediaStatus>,
    pub overlay: &'a Overlay,
    pub rate: Rate,
    pub small: bool,
}

// ---- Colours: read once from the page's variables, so that DESIGN.md stays the one source ----

struct Palette(HashMap<&'static str, String>);

thread_local! {
    static PALETTE: RefCell<Option<Rc<Palette>>> = const { RefCell::new(None) };
    static IMAGES: RefCell<HashMap<String, Loaded<HtmlImageElement>>> = RefCell::new(HashMap::new());
    /// Sheets in the order they arrived, so that the oldest go first when there are too many.
    static SHEET_ORDER: RefCell<std::collections::VecDeque<String>> = const { RefCell::new(std::collections::VecDeque::new()) };
    static WAVES: RefCell<HashMap<WaveKey, Loaded<Rc<Vec<u8>>>>> = RefCell::new(HashMap::new());
    /// Bumped when a picture or a wave arrives, so that the lanes are painted again.
    pub static ARRIVED: RefCell<Option<RwSignal<u32>>> = const { RefCell::new(None) };
}

/// A file, a level of detail, and how much of it was ready.
type WaveKey = (MediaId, u32, u8);

enum Loaded<T> {
    Waiting,
    Ready(T),
}

const NAMES: [&str; 17] = [
    "--video",
    "--video-ink",
    "--video-strip",
    "--video-wave",
    "--image",
    "--image-ink",
    "--words",
    "--words-ink",
    "--words-quiet",
    "--sound",
    "--sound-ink",
    "--sound-wave",
    "--effect",
    "--effect-ink",
    "--claude",
    "--select",
    "--text-2",
];

fn palette() -> Rc<Palette> {
    PALETTE.with(|p| {
        p.borrow_mut()
            .get_or_insert_with(|| {
                let window = web_sys::window().expect("window");
                let root = window.document().and_then(|d| d.document_element());
                let style = root.and_then(|r| window.get_computed_style(&r).ok().flatten());
                let mut all: HashMap<&'static str, String> = NAMES
                    .iter()
                    .map(|n| {
                        let v = style
                            .as_ref()
                            .and_then(|s| s.get_property_value(n).ok())
                            .unwrap_or_default();
                        (*n, v.trim().to_string())
                    })
                    .collect();
                all.insert("--ink-line", "#161616".into());
                all.insert("--text-3", "#9d9d9d".into());
                Rc::new(Palette(all))
            })
            .clone()
    })
}

impl Palette {
    fn get(&self, name: &str) -> &str {
        self.0.get(name).map_or("#888", String::as_str)
    }
}

fn arrived() {
    ARRIVED.with(|a| {
        if let Some(signal) = *a.borrow() {
            signal.update(|n| *n += 1);
        }
    });
}

/// A sheet of small pictures, if it is here. Starts fetching it when it is not.
fn image(url: &str) -> Option<HtmlImageElement> {
    let known = IMAGES.with(|all| match all.borrow().get(url) {
        Some(Loaded::Ready(img)) => Some(Some(img.clone())),
        Some(Loaded::Waiting) => Some(None),
        None => None,
    });
    if let Some(found) = known {
        return found;
    }
    start_image(url, 0);
    None
}

/// How many decoded sheets the page keeps: about 100 MB.
const MOST_SHEETS: usize = 250;

fn start_image(url: &str, tries: u32) {
    let img = HtmlImageElement::new().expect("image");
    IMAGES.with(|all| all.borrow_mut().insert(url.into(), Loaded::Waiting));
    let key = url.to_string();
    let loaded = img.clone();
    let on_load = wasm_bindgen::closure::Closure::once_into_js(move || {
        IMAGES.with(|all| all.borrow_mut().insert(key.clone(), Loaded::Ready(loaded)));
        // A sheet is 1920x54 pixels, about 0.4 MB once decoded. Zoomed out over 8 hours the strip shows
        // 300 of them: keep the newest few hundred, ask again for one that was let go.
        SHEET_ORDER.with(|order| {
            let mut order = order.borrow_mut();
            order.push_back(key);
            while order.len() > MOST_SHEETS {
                if let Some(old) = order.pop_front() {
                    IMAGES.with(|all| all.borrow_mut().remove(&old));
                }
            }
        });
        arrived();
    });
    let key = url.to_string();
    let on_error = wasm_bindgen::closure::Closure::once_into_js(move || {
        // 404 until the engine has made it: ask again in a few seconds.
        spawn_local(async move {
            gloo_timers::future::TimeoutFuture::new(3000).await;
            if tries < 100 {
                start_image(&key, tries + 1);
            }
        });
    });
    img.set_onload(Some(on_load.unchecked_ref()));
    img.set_onerror(Some(on_error.unchecked_ref()));
    img.set_src(url);
}

/// The wave of a file at a level of detail, if it is here. Starts fetching it when it is not. `ready`
/// is part of the key because the wave grows while the engine still makes it.
fn wave(key: WaveKey) -> Option<Rc<Vec<u8>>> {
    let known = WAVES.with(|all| match all.borrow().get(&key) {
        Some(Loaded::Ready(bytes)) => Some(Some(bytes.clone())),
        Some(Loaded::Waiting) => Some(None),
        None => None,
    });
    if let Some(found) = known {
        return found;
    }
    start_wave(key, 0);
    None
}

fn start_wave(key: WaveKey, tries: u32) {
    WAVES.with(|all| all.borrow_mut().insert(key, Loaded::Waiting));
    spawn_local(async move {
        let url = address::wave(key.0, key.1);
        let bytes = match gloo_net::http::Request::get(&url).send().await {
            Ok(r) if r.ok() => r.binary().await.ok(),
            _ => None,
        };
        match bytes {
            Some(bytes) => {
                WAVES.with(|all| {
                    let mut all = all.borrow_mut();
                    // The wave grows while it is made, and each step has its own key: the steps before
                    // this one are of no use any more.
                    all.retain(|k, v| {
                        !(k.0 == key.0 && k.1 == key.1 && k.2 < key.2 && matches!(v, Loaded::Ready(_)))
                    });
                    all.insert(key, Loaded::Ready(Rc::new(bytes)));
                });
                arrived();
            }
            None if tries < 100 => {
                gloo_timers::future::TimeoutFuture::new(3000).await;
                start_wave(key, tries + 1);
            }
            None => {}
        }
    });
}

// ---- Canvases ----

/// The context of a canvas that fills its parent, in CSS pixels. Returns the size too.
fn context(canvas: &HtmlCanvasElement) -> Option<(CanvasRenderingContext2d, f64, f64)> {
    let parent = canvas.parent_element()?;
    let (w, h) = (parent.client_width() as f64, parent.client_height() as f64);
    if w < 1.0 || h < 1.0 {
        return None;
    }
    let dpr = web_sys::window()?.device_pixel_ratio();
    let (pw, ph) = ((w * dpr).round() as u32, (h * dpr).round() as u32);
    if canvas.width() != pw || canvas.height() != ph {
        canvas.set_width(pw);
        canvas.set_height(ph);
    }
    let ctx = canvas
        .get_context("2d")
        .ok()??
        .dyn_into::<CanvasRenderingContext2d>()
        .ok()?;
    ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0).ok()?;
    ctx.clear_rect(0.0, 0.0, w, h);
    Some((ctx, w, h))
}

fn fit_text(ctx: &CanvasRenderingContext2d, text: &str, room: f64) -> Option<String> {
    let width = |s: &str| ctx.measure_text(s).map_or(0.0, |m| m.width());
    if width(text) <= room {
        return Some(text.to_string());
    }
    // 34 px is the least that is worth an ellipsis (DESIGN.md 5).
    if room < 34.0 {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut low, mut high) = (0, chars.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        let tried: String = chars[..mid].iter().collect::<String>() + "…";
        if width(&tried) <= room {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    (low > 0).then(|| chars[..low].iter().collect::<String>() + "…")
}

fn stripes(ctx: &CanvasRenderingContext2d, x: f64, y: f64, w: f64, h: f64, back: &str, line: &str) {
    ctx.set_fill_style_str(back);
    ctx.fill_rect(x, y, w, h);
    ctx.save();
    ctx.begin_path();
    ctx.rect(x, y, w, h);
    ctx.clip();
    ctx.set_stroke_style_str(line);
    ctx.set_line_width(1.0);
    ctx.begin_path();
    let mut at = x - h;
    while at < x + w {
        ctx.move_to(at, y + h);
        ctx.line_to(at + h, y);
        at += 6.0;
    }
    ctx.stroke();
    ctx.restore();
}

/// Where the lanes begin to show in a canvas: places `from` to `to`.
fn range(f: &Frame) -> (f64, f64) {
    (f.view.from, f.view.place(f.view.width))
}

pub fn lane(canvas: &HtmlCanvasElement, lane: LaneKind, f: &Frame) {
    let Some((ctx, width, height)) = context(canvas) else {
        return;
    };
    let colors = palette();
    let (from, to) = range(f);
    ctx.set_font(FONT);
    ctx.set_text_baseline("top");
    let rows = f.scene.rows_of(lane) as f64;
    let row_height = height / rows;
    let blocks: Vec<&Block> = f.scene.visible(lane, from, to).collect();
    // Captions closer than 48 px on average give way to one quiet band (decided in `scene`, which
    // the mouse asks too).
    let band = lane == LaneKind::Captions
        && f.scene
            .captions_are_a_band(from, to, f.view.pixels_per_frame);
    for block in blocks {
        let x0 = f.view.x_of(block.from);
        let x1 = f.view.x_of(block.to);
        let (y, h) = (
            height - (block.row as f64 + 1.0) * row_height + 1.0,
            row_height - 2.0,
        );
        let w = x1 - x0;
        if x1 < 0.0 || x0 > width {
            continue;
        }
        let chosen = is_chosen(f.selection, block)
            || f.selection.whole == Some(editor_ui_state::Whole::Lane(lane));
        if w < 3.0 && block.kind != Kind::Raw {
            // Too thin to read: a mark in the colour of its kind, or in the colour of a choice.
            ctx.set_fill_style_str(colors.get(if chosen {
                "--select"
            } else {
                match block.kind {
                    Kind::Caption => "--words-quiet",
                    Kind::Text => "--words",
                    Kind::Image => "--image",
                    Kind::Sound => "--sound",
                    Kind::Effect => "--effect",
                    _ => "--video",
                }
            }));
            // A chosen one is wider and one pixel each side, so that it can be found at any zoom.
            if chosen {
                chosen_mark(&ctx, x0, w, y, h);
            } else {
                ctx.fill_rect(x0, y, w.max(1.0), h);
            }
            continue;
        }
        let dim = block.kind == Kind::Raw;
        ctx.set_global_alpha(if dim { 0.55 } else { 1.0 });
        let missing = lane != LaneKind::Main
            && block
                .media
                .and_then(|m| f.statuses.get(&m))
                .is_some_and(|s| s.missing);
        if missing {
            missing_block(&ctx, &colors, x0, w, y, h);
        }
        match block.kind {
            _ if missing => {}
            Kind::Image if lane != LaneKind::Main => {
                picture_block(&ctx, &colors, block, x0, w, y, h)
            }
            Kind::Video | Kind::Image | Kind::Raw => {
                main_block(&ctx, &colors, f, block, x0, w, y, h)
            }
            Kind::Gap => {
                stripes(&ctx, x0, y, w, h, "#1b1b1b", "#303030");
                label(
                    &ctx,
                    &block.label,
                    x0,
                    w,
                    y,
                    h,
                    colors.get("--text-2"),
                    false,
                );
            }
            Kind::Caption if band => {
                ctx.set_global_alpha(if chosen { 1.0 } else { 0.6 });
                ctx.set_fill_style_str(colors.get(if chosen {
                    "--select"
                } else {
                    "--words-quiet"
                }));
                if chosen {
                    chosen_mark(&ctx, x0, w, y, h);
                } else {
                    ctx.fill_rect(x0, y + h / 2.0 - 4.0, w.max(1.0), 8.0);
                }
            }
            Kind::Caption => {
                ctx.set_fill_style_str(colors.get("--words-quiet"));
                ctx.fill_rect(x0, y, w, h);
                label(
                    &ctx,
                    &block.label,
                    x0,
                    w,
                    y,
                    h,
                    colors.get("--words-ink"),
                    true,
                );
            }
            Kind::Text => {
                pill(&ctx, x0, y, w, h, colors.get("--words"));
                label(
                    &ctx,
                    &block.label,
                    x0,
                    w,
                    y,
                    h,
                    colors.get("--words-ink"),
                    true,
                );
            }
            Kind::Sound => sound_block(&ctx, &colors, f, block, lane, x0, w, y, h),
            Kind::Effect => {
                pill(&ctx, x0, y, w, h, colors.get("--effect"));
                label(
                    &ctx,
                    &block.label,
                    x0,
                    w,
                    y,
                    h,
                    colors.get("--effect-ink"),
                    true,
                );
            }
            Kind::Stretch => {}
        }
        ctx.set_global_alpha(1.0);
        if dim {
            ctx.set_stroke_style_str(colors.get("--text-2"));
            let dash = js_sys::Array::of2(&JsValue::from(4.0), &JsValue::from(3.0));
            let _ = ctx.set_line_dash(&dash);
            ctx.stroke_rect(x0 + 0.5, y + 0.5, w - 1.0, h - 1.0);
            let _ = ctx.set_line_dash(&js_sys::Array::new());
        }
        if block.claude {
            claude_tab(
                &ctx,
                &colors,
                x0,
                y,
                w,
                if lane == LaneKind::Main {
                    strip_height(f)
                } else {
                    4.0
                },
            );
        }
        // A band of captions shows a choice by its colour; its pieces are too small for an outline.
        if chosen && !(band && block.kind == Kind::Caption) {
            outline(&ctx, &colors, x0, y, w, h);
        }
    }
    if lane == LaneKind::Main {
        main_extras(&ctx, &colors, f, width, height);
    }
    highlight(&ctx, &colors, f, width, height, false);
    if let Some(at) = f.overlay.catch {
        ctx.set_fill_style_str(colors.get("--select"));
        ctx.fill_rect(f.view.x_of(at), 0.0, 1.0, height);
    }
}

/// The highlighted stretch: a band over the whole height of a lane, with a line at each end. The
/// ruler also writes the times (`label`).
fn highlight(
    ctx: &web_sys::CanvasRenderingContext2d,
    colors: &Palette,
    f: &Frame,
    width: f64,
    height: f64,
    label: bool,
) {
    let Some((from, to)) = f.selection.highlight() else {
        return;
    };
    let (x0, x1) = (f.view.x_of(from.0 as f64), f.view.x_of(to.0 as f64));
    if x1 < 0.0 || x0 > width {
        return;
    }
    let (a, b) = (x0.max(0.0), x1.min(width));
    ctx.save();
    ctx.set_fill_style_str(colors.get("--select"));
    ctx.set_global_alpha(if label { 0.35 } else { 0.22 });
    ctx.fill_rect(a, 0.0, b - a, height);
    ctx.set_global_alpha(1.0);
    if x0 >= 0.0 {
        ctx.fill_rect(x0.round(), 0.0, 1.0, height);
    }
    if x1 <= width {
        ctx.fill_rect(x1.round() - 1.0, 0.0, 1.0, height);
    }
    if label {
        let text = crate::range::describe(from, to, f.rate);
        ctx.set_font(NUM);
        ctx.set_text_baseline("top");
        let w = ctx.measure_text(&text).map_or(0.0, |m| m.width());
        // Inside the band when it fits, else just to the right of it (or left, at the edge).
        let at = if b - a >= w + 8.0 {
            a + 4.0
        } else if b + 4.0 + w <= width {
            b + 4.0
        } else {
            (a - 4.0 - w).max(0.0)
        };
        ctx.set_fill_style_str("#ffffff");
        let _ = ctx.fill_text(&text, at, 3.0);
    }
    ctx.restore();
}

fn strip_height(f: &Frame) -> f64 {
    if f.small { 14.0 } else { 15.0 }
}

fn wave_height(f: &Frame) -> f64 {
    if f.small { 15.0 } else { 21.0 }
}

fn is_chosen(selection: &Selection, block: &Block) -> bool {
    use crate::scene::Target;
    match &block.target {
        Target::Clip(id) => selection.clips.contains(id),
        Target::Item(id) => selection.items.contains(id),
        Target::Stretch(id) => selection.slice == Some(*id),
        Target::Caption(clip, first, _) => selection
            .caption
            .is_some_and(|(c, f, _)| c == *clip && f == *first),
        Target::Raw(index) => selection.whole == Some(editor_ui_state::Whole::Raw(*index)),
    }
}

#[allow(clippy::too_many_arguments)]
fn label(
    ctx: &CanvasRenderingContext2d,
    text: &str,
    x0: f64,
    w: f64,
    y: f64,
    h: f64,
    ink: &str,
    middle: bool,
) {
    // The name stays in view while the start of its clip is scrolled away.
    let left = x0.max(0.0);
    let room = (x0 + w - left) - 10.0;
    if let Some(text) = fit_text(ctx, text, room) {
        ctx.set_fill_style_str(ink);
        let top = if middle {
            y + (h - 11.0) / 2.0
        } else {
            y + 2.0
        };
        let _ = ctx.fill_text(&text, left + 5.0, top);
    }
}

/// The chosen one of many thin blocks: a bright bar with a dark edge on both sides, so that it can
/// be seen among its neighbours even when it is one pixel wide.
fn chosen_mark(ctx: &CanvasRenderingContext2d, x0: f64, w: f64, y: f64, h: f64) {
    let w = w.max(3.0);
    ctx.set_global_alpha(1.0);
    ctx.set_fill_style_str("#000000");
    ctx.fill_rect(x0 - 2.0, y, w + 4.0, h);
    ctx.set_fill_style_str("#ffffff");
    ctx.fill_rect(x0, y, w, h);
}

/// A filled block with rounded corners, the one look of Text, Effects and Overlay (and the mock's
/// captions). Too narrow for corners, it is a plain bar.
fn pill(ctx: &CanvasRenderingContext2d, x: f64, y: f64, w: f64, h: f64, fill: &str) {
    ctx.set_fill_style_str(fill);
    round_path(ctx, x, y, w, h);
    ctx.fill();
}

fn round_path(ctx: &CanvasRenderingContext2d, x: f64, y: f64, w: f64, h: f64) {
    ctx.begin_path();
    let r = if w < 8.0 { 0.0 } else { 3.0_f64.min(h / 2.0) };
    if r == 0.0 {
        ctx.rect(x, y, w.max(0.5), h);
        return;
    }
    ctx.move_to(x + r, y);
    let _ = ctx.arc_to(x + w, y, x + w, y + h, r);
    let _ = ctx.arc_to(x + w, y + h, x, y + h, r);
    let _ = ctx.arc_to(x, y + h, x, y, r);
    let _ = ctx.arc_to(x, y, x + w, y, r);
    ctx.close_path();
}

/// A block whose file is gone: dark stripes, a dashed outline and its plain name.
fn missing_block(
    ctx: &CanvasRenderingContext2d,
    colors: &Palette,
    x0: f64,
    w: f64,
    y: f64,
    h: f64,
) {
    stripes(ctx, x0, y, w, h, "#2b2121", "#4a2f2d");
    ctx.set_stroke_style_str(colors.get("--text-2"));
    let dash = js_sys::Array::of2(&JsValue::from(4.0), &JsValue::from(3.0));
    let _ = ctx.set_line_dash(&dash);
    ctx.stroke_rect(x0 + 0.5, y + 0.5, (w - 1.0).max(0.0), h - 1.0);
    let _ = ctx.set_line_dash(&js_sys::Array::new());
    label(
        ctx,
        "File missing",
        x0,
        w,
        y,
        h,
        colors.get("--text-2"),
        true,
    );
}

/// A picture on Overlay, as in the mock: its small picture at the start, its name beside it.
#[allow(clippy::too_many_arguments)]
fn picture_block(
    ctx: &CanvasRenderingContext2d,
    colors: &Palette,
    block: &Block,
    x0: f64,
    w: f64,
    y: f64,
    h: f64,
) {
    pill(ctx, x0, y, w, h, colors.get("--image"));
    // Like its name, the small picture stays in view while the start of the block is scrolled away.
    let end = x0 + w;
    let x0 = x0.max(0.0);
    let w = (end - x0).max(0.0);
    let whole = h * address::THUMB_WIDTH as f64 / address::THUMB_HEIGHT as f64;
    let tile = whole.min(w);
    // A picture has one small picture: the first of its first sheet. A narrow block shows its left part.
    if let Some(img) = block.media.and_then(|m| image(&address::thumbs(m, 0))) {
        let _ = ctx.draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
            &img,
            0.0,
            0.0,
            address::THUMB_WIDTH as f64 * tile / whole,
            address::THUMB_HEIGHT as f64,
            x0,
            y,
            tile,
            h,
        );
    }
    label(
        ctx,
        &block.label,
        x0 + tile,
        w - tile,
        y,
        h,
        colors.get("--image-ink"),
        true,
    );
}

#[allow(clippy::too_many_arguments)]
fn main_block(
    ctx: &CanvasRenderingContext2d,
    colors: &Palette,
    f: &Frame,
    block: &Block,
    x0: f64,
    w: f64,
    y: f64,
    h: f64,
) {
    let strip = strip_height(f);
    let missing = block
        .media
        .and_then(|m| f.statuses.get(&m))
        .is_some_and(|s| s.missing);
    if missing {
        stripes(ctx, x0, y, w, h, "#2b2121", "#4a2f2d");
    } else {
        ctx.set_fill_style_str(colors.get(if block.kind == Kind::Image {
            "--image"
        } else {
            "--video"
        }));
        ctx.fill_rect(x0, y, w, h);
        ctx.set_fill_style_str(colors.get("--video-strip"));
        ctx.fill_rect(x0, y, w, strip);
        let (shown_from, shown_to) = (x0.max(0.0), (x0 + w).min(f.view.width));
        if let Some(media) = block.media {
            // Even a narrow clip shows a slice of its picture, so the reel at Fit looks like footage.
            if w >= 12.0 {
                pictures(
                    ctx,
                    f,
                    block,
                    media,
                    shown_from,
                    shown_to,
                    y + strip,
                    h - strip - wave_height(f),
                );
            }
            draw_wave(
                ctx,
                colors,
                f,
                block,
                media,
                shown_from,
                shown_to,
                y + h,
                wave_height(f),
                "--video-wave",
            );
        }
    }
    let ink = if block.kind == Kind::Raw {
        "--text-2"
    } else {
        "--video-ink"
    };
    let pad = if block.claude { 10.0 } else { 0.0 };
    label(
        ctx,
        &block.label,
        x0 + pad,
        w - pad,
        y,
        strip,
        colors.get(ink),
        false,
    );
    // A dark line where one clip meets the next, so short clips can be told apart.
    if block.kind != Kind::Raw {
        ctx.set_fill_style_str(colors.get("--ink-line"));
        ctx.fill_rect(x0, y, 1.0, h);
    }
}

/// Seconds of the file at a place inside a block.
fn file_seconds(f: &Frame, block: &Block, place: f64) -> f64 {
    let frame_seconds = f.rate.seconds as f64 / f.rate.frames as f64;
    block.start.seconds()
        + (place - block.from) * frame_seconds * block.speed_percent as f64 / 100.0
}

#[allow(clippy::too_many_arguments)]
fn pictures(
    ctx: &CanvasRenderingContext2d,
    f: &Frame,
    block: &Block,
    media: MediaId,
    from: f64,
    to: f64,
    y: f64,
    h: f64,
) {
    if h < 8.0 {
        return;
    }
    let tile = h * address::THUMB_WIDTH as f64 / address::THUMB_HEIGHT as f64;
    ctx.save();
    ctx.begin_path();
    ctx.rect(from, y, to - from, h);
    ctx.clip();
    let seconds_per_sheet = (address::THUMB_SECONDS * address::SHEET) as f64;
    let mut x = from - ((from - f.view.x_of(block.from)).rem_euclid(tile));
    while x < to {
        let place = f.view.place(x + tile / 2.0).max(block.from);
        let seconds = file_seconds(f, block, place).max(0.0);
        let sheet = (seconds / seconds_per_sheet) as u32;
        let index = ((seconds / address::THUMB_SECONDS as f64) as u32) % address::SHEET;
        if let Some(img) = image(&address::thumbs(media, sheet)) {
            let _ = ctx
                .draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
                    &img,
                    (index * address::THUMB_WIDTH) as f64,
                    0.0,
                    address::THUMB_WIDTH as f64,
                    address::THUMB_HEIGHT as f64,
                    x,
                    y,
                    tile,
                    h,
                );
        }
        x += tile;
    }
    ctx.restore();
}

#[allow(clippy::too_many_arguments)]
fn draw_wave(
    ctx: &CanvasRenderingContext2d,
    colors: &Palette,
    f: &Frame,
    block: &Block,
    media: MediaId,
    from: f64,
    to: f64,
    bottom: f64,
    height: f64,
    color: &str,
) {
    let frame_seconds = f.rate.seconds as f64 / f.rate.frames as f64;
    let per_pixel = frame_seconds * block.speed_percent as f64 / 100.0 / f.view.pixels_per_frame;
    // The most detailed level whose samples are not finer than a pixel.
    let level = (0..address::WAVE_LEVELS)
        .rev()
        .find(|l| 0.01 * 4f64.powi(*l as i32) <= per_pixel)
        .unwrap_or(0);
    let ready = f.statuses.get(&media).map_or(0, |s| s.ready);
    let key = (media, level, ready);
    let Some(bytes) = wave(key) else {
        return;
    };
    let sample = 0.01 * 4f64.powi(level as i32);
    ctx.set_fill_style_str(colors.get(color));
    let mut x = from.floor();
    while x < to {
        let a = file_seconds(f, block, f.view.place(x).max(block.from)) / sample;
        let b = file_seconds(f, block, f.view.place(x + 1.0).min(block.to)) / sample;
        let (a, b) = (
            a.max(0.0) as usize,
            (b.max(a) as usize).max(a.max(0.0) as usize),
        );
        let peak = (a..=b.min(a + 64)).filter_map(|i| bytes.get(i)).max();
        if let Some(peak) = peak {
            let bar = (*peak as f64 / 255.0 * height).max(if *peak > 0 { 1.0 } else { 0.0 });
            ctx.fill_rect(x, bottom - bar, 1.0, bar);
        }
        x += 1.0;
    }
}

#[allow(clippy::too_many_arguments)]
fn sound_block(
    ctx: &CanvasRenderingContext2d,
    colors: &Palette,
    f: &Frame,
    block: &Block,
    lane: LaneKind,
    x0: f64,
    w: f64,
    y: f64,
    h: f64,
) {
    ctx.set_fill_style_str(colors.get("--sound"));
    ctx.fill_rect(x0, y, w, h);
    if let Some(media) = block.media {
        let (from, to) = (x0.max(0.0), (x0 + w).min(f.view.width));
        draw_wave(
            ctx,
            colors,
            f,
            block,
            media,
            from,
            to,
            y + h,
            h * 0.8,
            "--sound-wave",
        );
    }
    let _ = lane;
    label(
        ctx,
        &block.label,
        x0,
        w,
        y,
        h,
        colors.get("--sound-ink"),
        false,
    );
}

fn claude_tab(
    ctx: &CanvasRenderingContext2d,
    colors: &Palette,
    x0: f64,
    y: f64,
    w: f64,
    strip: f64,
) {
    ctx.set_fill_style_str(colors.get("--ink-line"));
    ctx.fill_rect(x0, y, 11.0_f64.min(w), strip);
    ctx.set_fill_style_str(colors.get("--claude"));
    ctx.fill_rect(x0, y, 10.0_f64.min(w), strip - 1.0);
    ctx.fill_rect(x0, y, w, 3.0);
}

fn outline(ctx: &CanvasRenderingContext2d, colors: &Palette, x0: f64, y: f64, w: f64, h: f64) {
    ctx.set_stroke_style_str("rgba(0,0,0,.7)");
    ctx.set_line_width(1.0);
    ctx.stroke_rect(x0 + 2.5, y + 2.5, w - 5.0, h - 5.0);
    ctx.set_stroke_style_str(colors.get("--select"));
    ctx.set_line_width(2.0);
    ctx.stroke_rect(x0 + 1.0, y + 1.0, w - 2.0, h - 2.0);
    ctx.set_fill_style_str(colors.get("--select"));
    ctx.fill_rect(x0 + 4.0, y + h / 2.0 - 6.0, 2.0, 12.0);
    ctx.fill_rect(x0 + w - 6.0, y + h / 2.0 - 6.0, 2.0, 12.0);
}

/// On Main: the quiet edge between the reel and the raw footage, cut marks and what is being chosen.
fn main_extras(
    ctx: &CanvasRenderingContext2d,
    colors: &Palette,
    f: &Frame,
    width: f64,
    height: f64,
) {
    let strip = strip_height(f);
    if let Some(first) = f.strip.raw.first() {
        let x = f.view.x_of(first.from);
        if (-4.0..width).contains(&x) {
            ctx.set_fill_style_str(colors.get("--text-2"));
            ctx.set_global_alpha(0.6);
            ctx.fill_rect(x - 2.0, 0.0, 1.0, height);
            ctx.set_global_alpha(1.0);
        }
    }
    let (from, to) = range(f);
    for cut in f.scene.cuts.iter().filter(|c| c.at >= from && c.at <= to) {
        let x = f.view.x_of(cut.at);
        let chosen = cut.pieces.iter().any(|p| f.selection.cuts.contains(p));
        ctx.begin_path();
        ctx.move_to(x - 5.5, 1.0);
        ctx.line_to(x + 5.5, 1.0);
        if cut.claude {
            ctx.line_to(x + 5.5, strip);
            ctx.line_to(x - 5.5, strip);
        } else {
            ctx.line_to(x, strip - 5.0);
        }
        ctx.close_path();
        ctx.set_fill_style_str(if cut.claude {
            colors.get("--claude")
        } else if chosen {
            "#ffffff"
        } else {
            colors.get("--text-2")
        });
        ctx.fill();
        if chosen {
            ctx.set_stroke_style_str(colors.get("--select"));
            ctx.set_line_width(2.0);
            ctx.stroke();
        }
    }
    let chosen_raw = f.overlay.picking.or_else(|| {
        f.selection.raw.and_then(|(media, span)| {
            Some((
                f.strip.place_of(media, span.from)?,
                f.strip
                    .place_of(media, Ticks((span.to.0 - 1).max(span.from.0)))?,
            ))
        })
    });
    if let Some((a, b)) = chosen_raw {
        let (x0, x1) = (f.view.x_of(a.min(b)), f.view.x_of(a.max(b)));
        ctx.set_fill_style_str("rgba(255,255,255,.28)");
        ctx.fill_rect(x0, 0.0, (x1 - x0).max(2.0), height);
        ctx.set_stroke_style_str(colors.get("--select"));
        ctx.set_line_width(1.0);
        ctx.stroke_rect(x0 + 0.5, 0.5, (x1 - x0).max(2.0) - 1.0, height - 1.0);
    }
}

/// The thin line of stretches above Main.
pub fn stretches(canvas: &HtmlCanvasElement, f: &Frame) {
    let Some((ctx, width, height)) = context(canvas) else {
        return;
    };
    let colors = palette();
    ctx.set_font(FONT);
    ctx.set_text_baseline("top");
    let (from, to) = range(f);
    for block in f
        .scene
        .stretches
        .iter()
        .filter(|b| b.to >= from && b.from <= to)
    {
        let (x0, x1) = (f.view.x_of(block.from), f.view.x_of(block.to));
        if x1 < 0.0 || x0 > width {
            continue;
        }
        let w = (x1 - x0).max(2.0);
        let chosen = is_chosen(f.selection, block);
        ctx.set_fill_style_str(if chosen { "#555" } else { "#3a3a3a" });
        ctx.fill_rect(x0 + 0.5, 1.0, w - 1.0, height - 2.0);
        let name = if block.good {
            format!("\u{2713} {}", block.label)
        } else {
            block.label.clone()
        };
        label(
            &ctx,
            &name,
            x0,
            w,
            1.0,
            height - 2.0,
            colors.get("--text-2"),
            true,
        );
    }
    highlight(&ctx, &colors, f, width, height, false);
}

pub fn ruler(canvas: &HtmlCanvasElement, ticks: &[Tick], f: &Frame, playhead: Option<f64>) {
    let Some((ctx, width, height)) = context(canvas) else {
        return;
    };
    let colors = palette();
    ctx.set_font(NUM);
    ctx.set_text_baseline("top");
    let with_label = crate::ruler::labelled(ticks, |text| {
        ctx.measure_text(text).map_or(0.0, |m| m.width())
    });
    for (tick, label) in ticks.iter().zip(with_label) {
        if tick.x < -1.0 || tick.x > width {
            continue;
        }
        ctx.set_fill_style_str(if tick.raw { "#6a6a6a" } else { "#8a8a8a" });
        ctx.fill_rect(tick.x.round(), height - 7.0, 1.0, 7.0);
        if !label {
            continue;
        }
        ctx.set_fill_style_str(if tick.raw {
            colors.get("--text-3")
        } else {
            colors.get("--text-2")
        });
        let _ = ctx.fill_text(&tick.text, tick.x + 4.0, 3.0);
    }
    if let Some(first) = f.strip.raw.first() {
        let x = f.view.x_of(first.from).round();
        ctx.set_fill_style_str("#555");
        ctx.fill_rect(x - 1.0, 0.0, 1.0, height);
    }
    let _ = (playhead, Frames::ZERO);
    highlight(&ctx, &colors, f, width, height, true);
}

/// The whole edit at Fit, whatever the zoom: the reel, then the raw footage dimmed, then where the
/// playhead is. The box that shows what is in view is a page element over it.
pub fn overview(canvas: &HtmlCanvasElement, f: &Frame) {
    let Some((ctx, _, height)) = context(canvas) else {
        return;
    };
    let colors = palette();
    let fit_strip = crate::mouse::fit_strip(f.strip, &f.view);
    let fit = f.view.fit(f.strip);
    ctx.set_fill_style_str(colors.get("--video"));
    ctx.set_global_alpha(0.45);
    ctx.fill_rect(
        0.0,
        6.0,
        fit.x_of(fit_strip.reel_end.0 as f64),
        height - 12.0,
    );
    ctx.set_global_alpha(0.2);
    for part in &fit_strip.raw {
        ctx.fill_rect(
            fit.x_of(part.from),
            6.0,
            fit.x_of(part.to) - fit.x_of(part.from),
            height - 12.0,
        );
    }
    ctx.set_global_alpha(1.0);
    // The sound of all of it, as in the mock: the loud parts can be found at a glance.
    let whole = Frame { view: fit, ..*f };
    let (shown_from, shown_to) = (0.0, fit.width);
    for block in f.scene.main.iter().filter(|b| b.kind != Kind::Gap) {
        let Some(media) = block.media else { continue };
        let block = match block.target {
            Target::Raw(index) => {
                let Some(part) = fit_strip.raw.iter().find(|p| p.index == index) else {
                    continue;
                };
                Block {
                    from: part.from,
                    to: part.to,
                    speed_percent: (100.0 * fit_strip.squeeze).round() as u32,
                    ..block.clone()
                }
            }
            _ => block.clone(),
        };
        let (a, b) = (fit.x_of(block.from), fit.x_of(block.to));
        draw_wave(
            &ctx,
            &colors,
            &whole,
            &block,
            media,
            a.max(shown_from),
            b.min(shown_to),
            height - 6.0,
            height - 12.0,
            "--text-3",
        );
    }
    ctx.set_fill_style_str(colors.get("--claude"));
    for cut in f.scene.cuts.iter().filter(|c| c.claude) {
        ctx.fill_rect(fit.x_of(cut.at), 2.0, 1.0, 4.0);
    }
}
