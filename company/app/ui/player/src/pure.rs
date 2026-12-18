//! What the picture decides, kept apart from the page so that it can be tested.

use editor_core::layers::{Layer, Paint};
use editor_core::{Frames, MediaId, Rate, Ticks, Timeline};
use editor_messages::{PIECE_SECONDS, PlayFrom, address};

/// A stretch of sound fetched at once: two seconds, in whole frames so that chunks join exactly.
pub fn chunk_frames(rate: Rate) -> Frames {
    Frames::from_seconds(2.0, rate).max(Frames(1))
}

/// The sample a frame starts at. Chunk lengths are differences of this, so any way of cutting a
/// stretch into chunks adds up to the same number of samples.
pub fn sample_at(frame: Frames, rate: Rate) -> i64 {
    (frame.seconds(rate) * address::SAMPLE_RATE as f64).round() as i64
}

/// The file to give a player for this moment, and the second in that file.
pub fn source_of(media: MediaId, plays: &PlayFrom, at: Ticks) -> (String, f64) {
    let seconds = at.seconds().max(0.0);
    if let PlayFrom::Pieces {
        ready,
        original_plays,
    } = plays
    {
        let number = (seconds / PIECE_SECONDS as f64) as u32;
        // A piece that is not made yet is 404, so the original is better if it plays at all.
        if ready.contains(&number) || !original_plays {
            let into = seconds - number as f64 * PIECE_SECONDS as f64;
            return (address::piece(media, number), into);
        }
    }
    (address::original(media), seconds)
}

/// Play with nothing in the reel but raw footage on the timeline: where in the recording to start, so that
/// Play shows the recording instead of a black stage. None when the reel has something to play.
pub fn raw_to_play(t: &Timeline, reel_length: Frames) -> Option<(MediaId, Ticks)> {
    if reel_length > Frames::ZERO {
        return None;
    }
    t.raw
        .iter()
        .find(|r| r.span.to > r.span.from)
        .map(|r| (r.media, r.span.from))
}

/// What to say instead of a black picture, when a video cannot be shown yet or at all. `code` is the
/// browser's `MediaError.code` (1 stopped, 2 the network, 3 could not decode, 4 cannot play this kind of
/// file), `ready` its `readyState` (below 2: no picture yet). None when it shows.
pub fn video_trouble(name: &str, code: Option<u16>, ready: u32) -> Option<String> {
    match code {
        Some(4) => Some(format!(
            "{name} cannot be shown here: this window cannot play its kind of video. Cutting and exporting still work."
        )),
        Some(3) => Some(format!(
            "{name} cannot be shown at this spot: the window could not decode the picture."
        )),
        Some(2) => Some(format!(
            "{name} could not be read from the disk. Is the drive still there?"
        )),
        Some(_) => Some(format!("{name} stopped loading.")),
        None if ready < 2 => Some(format!("Opening {name}...")),
        None => None,
    }
}

/// Whether a player must jump to be at `target`. While running it is left alone unless it drifted:
/// every jump is a stutter. While stopped it must be exactly there.
pub fn needs_seek(shown: f64, target: f64, running: bool) -> bool {
    let allowed = if running { 0.12 } else { 0.004 };
    (shown - target).abs() > allowed
}

/// A layer with a window, placed inside the window: its place and size as parts of the window, for an
/// element that sits in a box of the window's size.
pub fn inside_window(layer: &Layer) -> Layer {
    let mut inside = layer.clone();
    if let Some(win) = layer.window {
        let (w, h) = (win.width.max(1e-4), win.height.max(1e-4));
        inside.x = (layer.x - win.x) / w;
        inside.y = (layer.y - win.y) / h;
        inside.width = layer.width / w;
        inside.height = layer.height / h;
        inside.window = None;
    }
    inside
}

/// The box that holds a windowed layer: the window's place in the frame, cutting off what lies outside,
/// with round corners (a part of the frame's height, as pixels here).
pub fn window_css(layer: &Layer, frame_height: f64) -> Option<String> {
    let win = layer.window?;
    Some(format!(
        "position:absolute;left:{:.4}%;top:{:.4}%;width:{:.4}%;height:{:.4}%;overflow:hidden;border-radius:{:.2}px;pointer-events:none;",
        win.x * 100.0,
        win.y * 100.0,
        win.width * 100.0,
        win.height * 100.0,
        layer.round as f64 * frame_height
    ))
}

/// The style of one layer: where it is, how big, and what is done to it. Text is as big as its
/// picture, which the page sizes once it has loaded.
pub fn layer_css(layer: &Layer, frame_height: f64) -> String {
    let is_text = matches!(layer.paint, Paint::Text { .. });
    let mut css = format!(
        "left:{:.4}%;top:{:.4}%;opacity:{:.3};transform:translate(-50%,-50%) rotate({:.3}deg) scale({:.4});",
        layer.x * 100.0,
        layer.y * 100.0,
        layer.opacity.clamp(0.0, 1.0),
        layer.turn,
        layer.scale,
    );
    if !is_text {
        css += &format!(
            "width:{:.4}%;height:{:.4}%;",
            layer.width * 100.0,
            layer.height * 100.0
        );
    }
    let blur = format!("blur({:.2}px)", layer.blur as f64 * frame_height);
    let mut filters = Vec::new();
    if layer.blur > 0.0 && !matches!(layer.paint, Paint::BlurBox) {
        filters.push(blur.clone());
    }
    if layer.grey {
        filters.push("grayscale(1)".to_string());
    }
    if !filters.is_empty() {
        css += &format!("filter:{};", filters.join(" "));
    }
    // A box that blurs what lies under it.
    if matches!(layer.paint, Paint::BlurBox) {
        css += &format!("backdrop-filter:{blur};");
    }
    // The crop is the part of the picture that is shown, and that part fills the layer's box, which has
    // its shape (so nothing is stretched). `object-view-box` does that; the export cuts it out and places it.
    let c = layer.crop;
    if (c.left > 0.0 || c.top > 0.0 || c.right > 0.0 || c.bottom > 0.0)
        && matches!(
            layer.paint,
            Paint::Video { .. } | Paint::Image { .. } | Paint::Loop { .. } | Paint::Frozen { .. }
        )
    {
        css += &format!(
            "object-fit:fill;object-view-box:inset({:.3}% {:.3}% {:.3}% {:.3}%);",
            c.top * 100.0,
            c.right * 100.0,
            c.bottom * 100.0,
            c.left * 100.0
        );
    }
    css
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::layers::LayerKey;
    use editor_core::{ClipId, Crop, ItemId};

    fn layer(paint: Paint) -> Layer {
        Layer {
            key: LayerKey::Item(ItemId(1)),
            paint,
            x: 0.5,
            y: 0.25,
            width: 0.5,
            height: 0.4,
            scale: 1.0,
            turn: 0.0,
            opacity: 1.0,
            crop: Crop::default(),
            blur: 0.0,
            grey: false,
            window: None,
            round: 0.0,
        }
    }

    fn colour() -> Paint {
        Paint::Colour {
            colour: "#fff".into(),
        }
    }

    #[test]
    fn a_layer_is_placed_by_its_middle_in_parts_of_the_frame() {
        let css = layer_css(&layer(colour()), 1000.0);
        assert!(css.contains("left:50.0000%;top:25.0000%"));
        assert!(css.contains("width:50.0000%;height:40.0000%"));
    }

    #[test]
    fn text_gets_no_width_because_its_picture_has_one() {
        let text = Paint::Text {
            text: "hi".into(),
            look: Default::default(),
            highlight: None,
            lead: None,
            one_line: false,
            round: 0.0,
        };
        assert!(!layer_css(&layer(text), 1000.0).contains("width:"));
    }

    #[test]
    fn blur_is_a_part_of_the_frame_height_and_a_blur_box_blurs_what_is_under_it() {
        let mut l = layer(colour());
        l.blur = 0.04;
        assert!(layer_css(&l, 500.0).contains("filter:blur(20.00px)"));
        l.paint = Paint::BlurBox;
        let css = layer_css(&l, 500.0);
        assert!(css.contains("backdrop-filter:blur(20.00px)"));
        assert!(!css.contains(";filter:") && !css.starts_with("filter:"));
    }

    #[test]
    fn crop_and_grey_are_applied() {
        let mut l = layer(Paint::Video {
            media: MediaId(1),
            at: Ticks::ZERO,
            speed_percent: 100,
        });
        l.grey = true;
        l.crop.left = 0.1;
        let css = layer_css(&l, 500.0);
        assert!(css.contains("grayscale(1)"));
        // The crop is the part shown, and it fills the box: the view box, not a clip that hides the edges.
        assert!(css.contains("object-view-box:inset(0.000% 0.000% 0.000% 10.000%)"));
        assert!(css.contains("object-fit:fill"));
        assert!(!css.contains("clip-path"));
        // Something that is not a picture has no crop.
        let mut c = layer(colour());
        c.crop.left = 0.1;
        assert!(!layer_css(&c, 500.0).contains("object-view-box"));
    }

    #[test]
    fn a_window_is_a_box_that_cuts_off_the_rest_and_the_layer_sits_inside_it() {
        let mut l = layer(colour());
        l.x = 0.75;
        l.y = 0.5;
        l.width = 0.5;
        l.height = 1.0;
        l.round = 0.05;
        l.window = Some(editor_core::Rect::new(0.5, 0.0, 0.5, 1.0));
        let css = window_css(&l, 720.0).expect("a window");
        assert!(css.contains("left:50.0000%") && css.contains("width:50.0000%"));
        assert!(css.contains("overflow:hidden") && css.contains("border-radius:36.00px"));
        // Inside the window, the layer fills it.
        let inside = inside_window(&l);
        assert!((inside.x - 0.5).abs() < 1e-6 && (inside.width - 1.0).abs() < 1e-6);
        assert!((inside.height - 1.0).abs() < 1e-6 && inside.window.is_none());
        // No window: nothing changes.
        let mut free = layer(colour());
        free.window = None;
        assert!(window_css(&free, 720.0).is_none());
        assert_eq!(inside_window(&free), free);
    }

    #[test]
    fn the_original_is_used_unless_a_piece_is_ready_or_the_original_does_not_play() {
        let m = MediaId(7);
        let at = Ticks::from_seconds(25.5);
        let (url, s) = source_of(m, &PlayFrom::Original, at);
        assert_eq!((url, s), (address::original(m), 25.5));
        let pieces = |ready: Vec<u32>, original_plays| PlayFrom::Pieces {
            ready,
            original_plays,
        };
        let (url, s) = source_of(m, &pieces(vec![2], true), at);
        assert_eq!(url, address::piece(m, 2));
        assert!((s - 5.5).abs() < 1e-9);
        assert_eq!(
            source_of(m, &pieces(vec![], true), at).0,
            address::original(m)
        );
        assert_eq!(
            source_of(m, &pieces(vec![], false), at).0,
            address::piece(m, 2)
        );
    }

    #[test]
    fn a_running_player_is_left_alone_unless_it_drifts_and_a_stopped_one_is_exact() {
        assert!(!needs_seek(10.05, 10.0, true));
        assert!(needs_seek(10.3, 10.0, true));
        assert!(needs_seek(10.05, 10.0, false));
        assert!(!needs_seek(10.001, 10.0, false));
    }

    #[test]
    fn chunks_of_sound_add_up_to_the_same_samples_however_they_are_cut() {
        for rate in [
            Rate::THIRTY,
            Rate {
                frames: 30000,
                seconds: 1001,
            },
        ] {
            let whole = sample_at(Frames(900), rate) - sample_at(Frames(0), rate);
            let n = chunk_frames(rate).0;
            let mut sum = 0;
            let mut from = 0;
            while from < 900 {
                let to = (from + n).min(900);
                sum += sample_at(Frames(to), rate) - sample_at(Frames(from), rate);
                from = to;
            }
            assert_eq!(sum, whole);
        }
        let _ = ClipId(0);
    }

    #[test]
    fn play_with_an_empty_reel_starts_the_recording() {
        let mut t = Timeline::new(editor_core::TimelineId(1), "Edit");
        // Nothing on the reel and no raw footage: nothing to play.
        assert_eq!(raw_to_play(&t, Frames::ZERO), None);
        t.raw.push(editor_core::RawPart {
            media: MediaId(2),
            span: editor_core::Span {
                from: Ticks::from_seconds(5.0),
                to: Ticks::from_seconds(30_000.0),
            },
        });
        assert_eq!(
            raw_to_play(&t, Frames::ZERO),
            Some((MediaId(2), Ticks::from_seconds(5.0)))
        );
        // A reel with something in it plays the reel.
        assert_eq!(raw_to_play(&t, Frames(300)), None);
    }

    #[test]
    fn a_video_that_cannot_show_says_why() {
        assert_eq!(video_trouble("a.mp4", None, 4), None);
        assert_eq!(
            video_trouble("a.mp4", None, 0).as_deref(),
            Some("Opening a.mp4...")
        );
        assert!(video_trouble("a.mp4", Some(4), 0).unwrap().contains("kind of video"));
        assert!(video_trouble("a.mp4", Some(3), 1).unwrap().contains("decode"));
        assert!(video_trouble("a.mp4", Some(2), 0).unwrap().contains("disk"));
    }
}
