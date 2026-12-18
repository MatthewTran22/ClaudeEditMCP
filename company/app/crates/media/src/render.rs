//! Draws one frame of a timeline from the list `layers_at` gives. This is the plain Rust drawer, on the
//! processor: ENGINE.md section 8 wants one description and several drawers, and this one is the one
//! that always works. ffmpeg decodes the pictures; words come from `editor_playback::text::draw`.

use std::collections::HashMap;
use std::io::Read;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};

use editor_core::layers::{Layer, LayerKey, Paint};
use editor_core::{Frames, MediaId, MediaKind, Project, Rate, Refused, Ticks, refused};
use editor_messages::TextPicture;
use tiny_skia::{
    FillRule, FilterQuality, IntRect, Mask, Paint as Brush, PathBuilder, Pixmap, PixmapPaint, Rect,
    Transform,
};

use crate::work::Shared;

/// Microseconds spent waiting for ffmpeg's pictures, for the trace line of an export.
pub static WAITED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub struct Renderer {
    shared: Arc<Shared>,
    project: Arc<Project>,
    pub width: u32,
    pub height: u32,
    rate: Rate,
    decoders: HashMap<LayerKey, Decoder>,
    held: HashMap<(MediaId, Ticks), Arc<Pixmap>>,
    words: HashMap<String, Arc<Pixmap>>,
    /// Layers of one frame that share a decoder (cells of one video at one moment), and the size it decodes at.
    shared_by: HashMap<LayerKey, (LayerKey, (u32, u32))>,
}

/// A running ffmpeg that gives the frames of one stretch of one file, one after the other.
struct Decoder {
    media: MediaId,
    speed: u32,
    process: u32,
    frames: Receiver<Option<Pixmap>>,
    /// Where in the file the next frame is expected.
    next: Ticks,
    last: Option<(Ticks, Arc<Pixmap>)>,
    size: (u32, u32),
    shared: Arc<Shared>,
}

impl Drop for Decoder {
    fn drop(&mut self) {
        crate::procs::kill(self.process);
        self.shared.procs.finished(self.process);
    }
}

impl Renderer {
    pub fn new(
        shared: Arc<Shared>,
        project: Arc<Project>,
        rate: Rate,
        width: u32,
        height: u32,
    ) -> Renderer {
        Renderer {
            shared,
            project,
            width,
            height,
            rate,
            decoders: HashMap::new(),
            held: HashMap::new(),
            words: HashMap::new(),
            shared_by: HashMap::new(),
        }
    }

    /// How many pixels a layer's picture is decoded at: as large as it is drawn, so that the common case
    /// (a video filling the frame) is copied, not scaled, here. A crop shows a part of the picture, so the
    /// whole picture is that much larger. Never more than twice the frame. Cells that share a decoder
    /// use the largest of their sizes.
    fn target(&self, l: &Layer) -> (u32, u32) {
        self.shared_by
            .get(&l.key)
            .map_or_else(|| self.own_target(l), |(_, size)| *size)
    }

    fn own_target(&self, l: &Layer) -> (u32, u32) {
        let c = l.crop;
        let (kept_w, kept_h) = (
            (1.0 - c.left - c.right).max(0.05),
            (1.0 - c.top - c.bottom).max(0.05),
        );
        let (mut w, mut h) = (
            l.width * self.width as f32 / kept_w,
            l.height * self.height as f32 / kept_h,
        );
        let over = (w / (2.0 * self.width as f32))
            .max(h / (2.0 * self.height as f32))
            .max(1.0);
        (w, h) = (w / over, h / over);
        // Not decoded larger than the file is: the drawing scales it (the preview scales the same
        // pixels the same way), and ffmpeg's enlarging would shift the picture by half a pixel.
        let from_file = match &l.paint {
            Paint::Video { media, .. } | Paint::Frozen { media, .. } | Paint::Loop { media, .. } => {
                self.project.media(*media).and_then(|m| m.kind.size())
            }
            _ => None,
        };
        if let Some((fw, fh)) = from_file {
            let less = (fw as f32 / w).min(fh as f32 / h).min(1.0);
            (w, h) = (w * less, h * less);
        }
        (
            (w.round() as u32).max(2) & !1,
            (h.round() as u32).max(2) & !1,
        )
    }

    /// The decoder a layer uses.
    fn decoder_of(&self, l: &Layer) -> LayerKey {
        self.shared_by
            .get(&l.key)
            .map_or_else(|| decoder_key(l.key), |(key, _)| *key)
    }

    /// Cells that show the same video at the same moment share one decoder, decoded once at the size the
    /// largest needs, and each is cut from it.
    fn group(&mut self, layers: &[&Layer]) {
        self.shared_by.clear();
        let mut firsts: Vec<(&Layer, LayerKey)> = Vec::new();
        for l in layers {
            let is_cell = matches!(l.key, LayerKey::Cell(..) | LayerKey::CellBehind(..));
            let Paint::Video { media, at, speed_percent } = with_speed(&l.paint) else {
                continue;
            };
            if !is_cell {
                continue;
            }
            let same = firsts.iter().find(|(f, _)| {
                matches!(with_speed(&f.paint), Paint::Video { media: m, at: a, speed_percent: p }
                    if m == media && a == at && p == speed_percent)
            });
            let key = match same {
                Some((_, key)) => *key,
                None => {
                    let key = decoder_key(l.key);
                    firsts.push((l, key));
                    key
                }
            };
            let size = self.own_target(l);
            let entry = self.shared_by.entry(l.key).or_insert((key, size));
            entry.1 = size;
        }
        // Every layer of a group decodes at the largest size in it.
        let mut biggest: HashMap<LayerKey, (u32, u32)> = HashMap::new();
        for (key, size) in self.shared_by.values() {
            let b = biggest.entry(*key).or_insert(*size);
            b.0 = b.0.max(size.0);
            b.1 = b.1.max(size.1);
        }
        for (key, size) in self.shared_by.values_mut() {
            if let Some(b) = biggest.get(key) {
                *size = *b;
            }
        }
    }

    /// Start the decoders that the next frames will need, and let go of those that are not needed.
    pub fn prepare(&mut self, now: &[Layer], soon: &[Layer]) {
        let all: Vec<&Layer> = now.iter().chain(soon).collect();
        self.group(&all);
        let needed: Vec<LayerKey> = all.iter().map(|l| self.decoder_of(l)).collect();
        self.decoders.retain(|key, _| needed.contains(key));
        for layer in soon {
            let key = self.decoder_of(layer);
            if let Paint::Video {
                media,
                at,
                speed_percent,
            } = with_speed(&layer.paint)
                && !self.decoders.contains_key(&key)
                && let Ok(decoder) = Decoder::start(
                    &self.shared,
                    &self.project,
                    media,
                    at,
                    speed_percent,
                    self.rate,
                    self.target(layer),
                )
            {
                self.decoders.insert(key, decoder);
            }
        }
    }

    pub fn draw(&mut self, layers: &[Layer]) -> Result<Pixmap, Refused> {
        let mut canvas = Pixmap::new(self.width, self.height)
            .ok_or_else(|| refused("too_large", "The video is too large to draw."))?;
        canvas.fill(tiny_skia::Color::BLACK);
        self.group(&layers.iter().collect::<Vec<_>>());
        for layer in layers {
            self.draw_layer(&mut canvas, layer)?;
        }
        Ok(canvas)
    }

    /// For a look at the edit, not an export: a picture or video that cannot be read is left out and the
    /// rest is drawn. Words that cannot be drawn still stop it.
    pub fn draw_without_unreadable(&mut self, layers: &[Layer]) -> Result<Pixmap, Refused> {
        let mut canvas = Pixmap::new(self.width, self.height)
            .ok_or_else(|| refused("too_large", "The video is too large to draw."))?;
        canvas.fill(tiny_skia::Color::BLACK);
        self.group(&layers.iter().collect::<Vec<_>>());
        for layer in layers {
            let from_file = matches!(
                layer.paint,
                Paint::Image { .. }
                    | Paint::Frozen { .. }
                    | Paint::Video { .. }
                    | Paint::Loop { .. }
            );
            match self.draw_layer(&mut canvas, layer) {
                Err(_) if from_file => {}
                other => other?,
            }
        }
        Ok(canvas)
    }

    fn draw_layer(&mut self, canvas: &mut Pixmap, l: &Layer) -> Result<(), Refused> {
        let (w, h) = (self.width as f32, self.height as f32);
        let mask = window_mask(l, self.width, self.height);
        match &l.paint {
            Paint::Colour { colour } => {
                let (r, g, b, a) = parse_colour_alpha(colour);
                let mut brush = Brush {
                    anti_alias: true,
                    ..Brush::default()
                };
                brush.set_color_rgba8(
                    r,
                    g,
                    b,
                    (l.opacity.clamp(0.0, 1.0) * f32::from(a)) as u8,
                );
                // Inside its own box (a full frame colour has the whole frame for a box).
                let (bw, bh) = (l.width * w, l.height * h);
                if let Some(rect) = Rect::from_xywh(l.x * w - bw / 2.0, l.y * h - bh / 2.0, bw, bh) {
                    canvas.fill_rect(rect, &brush, Transform::identity(), mask.as_ref());
                }
            }
            // Characters and props are drawn from slice P2 on; until then nothing.
            // Characters, props, speech bubbles and a face over a picture: one drawer, `editor_draw`, which
            // the page uses too. A box of this many pixels, then placed like any picture.
            Paint::Figure { .. }
            | Paint::Prop { .. }
            | Paint::Bubble { .. }
            | Paint::Decor { .. } => {
                let (pw, ph) = (
                    (l.width * w).round().max(2.0) as u32,
                    (l.height * h).round().max(2.0) as u32,
                );
                let under = self.figure_picture(&l.paint, pw, ph)?;
                if let Some(pix) =
                    editor_draw::draw_layer(&l.paint, &self.project.figures, pw, ph, under.as_ref())
                {
                    place(
                        canvas,
                        &pix,
                        l,
                        (l.x * w, l.y * h),
                        (pw as f32, ph as f32),
                        l.opacity,
                        false,
                        mask.as_ref(),
                    );
                }
            }
            Paint::BlurBox => {
                let (bw, bh) = (l.width * w, l.height * h);
                let rect = IntRect::from_xywh(
                    (l.x * w - bw / 2.0) as i32,
                    (l.y * h - bh / 2.0) as i32,
                    bw.max(1.0) as u32,
                    bh.max(1.0) as u32,
                );
                if let Some(rect) = rect {
                    blur_region(canvas, rect, (l.blur * h) as usize);
                }
            }
            Paint::Text {
                text,
                look,
                highlight,
                lead,
                one_line,
                round,
            } => {
                let asked = TextPicture {
                    text: text.clone(),
                    look: look.clone(),
                    highlight: highlight.clone(),
                    widest: l.width,
                    frame_width: self.width,
                    frame_height: self.height,
                    lead: lead.clone(),
                    one_line: *one_line,
                    round: *round,
                };
                let key = serde_json::to_string(&asked).unwrap_or_default();
                if !self.words.contains_key(&key) {
                    // A title that cannot be drawn stops the export: a video without it would be wrong, and silent.
                    let drawn = editor_playback::text::draw(&asked)
                        .and_then(|p| {
                            to_pixmap(&p.pixels, p.width, p.height)
                                .ok_or_else(|| refused("cannot_draw", "Empty words picture."))
                        })
                        .map_err(|problem| {
                            refused(
                                &problem.code,
                                format!("{} The words were: \"{}\"", problem.message, text),
                            )
                        })?;
                    if self.words.len() > 200 {
                        self.words.clear();
                    }
                    self.words.insert(key.clone(), Arc::new(drawn));
                }
                if let Some(picture) = self.words.get(&key) {
                    let (pw, ph) = (picture.width() as f32, picture.height() as f32);
                    place(
                        canvas,
                        picture,
                        l,
                        (l.x * w, l.y * h),
                        (pw * l.scale, ph * l.scale),
                        l.opacity,
                        false,
                        mask.as_ref(),
                    );
                }
            }
            Paint::Image { media } => {
                let picture = self.image(*media)?;
                self.put(canvas, &picture, l, false, mask.as_ref())?;
            }
            Paint::Frozen { media, at } => {
                let picture = self.frozen(*media, *at)?;
                self.put(canvas, &picture, l, false, mask.as_ref())?;
            }
            Paint::Video {
                media,
                at,
                speed_percent,
            } => {
                let picture = self.moving(l, *media, *at, *speed_percent)?;
                self.put(canvas, &picture, l, true, mask.as_ref())?;
            }
            Paint::Loop { media, at } => {
                let picture = self.moving(l, *media, *at, 100)?;
                self.put(canvas, &picture, l, true, mask.as_ref())?;
            }
        }
        Ok(())
    }

    /// The person's own picture behind a character that has one, scaled to the box.
    fn figure_picture(
        &mut self,
        paint: &Paint,
        width: u32,
        height: u32,
    ) -> Result<Option<Pixmap>, Refused> {
        let Paint::Figure { figure, .. } = paint else {
            return Ok(None);
        };
        let Some(media) = self
            .project
            .figures
            .iter()
            .find(|f| f.id == *figure)
            .and_then(|f| f.picture)
        else {
            return Ok(None);
        };
        let picture = self.image(media)?;
        let Some(mut scaled) = Pixmap::new(width, height) else {
            return Ok(None);
        };
        let transform = Transform::from_scale(
            width as f32 / picture.width() as f32,
            height as f32 / picture.height() as f32,
        );
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        scaled.draw_pixmap(0, 0, picture.as_ref().as_ref(), &paint, transform, None);
        Ok(Some(scaled))
    }

    /// Draws a picture where the layer says, and blurs the whole canvas if it is the blurred copy behind.
    fn put(
        &self,
        canvas: &mut Pixmap,
        picture: &Pixmap,
        l: &Layer,
        opaque: bool,
        mask: Option<&Mask>,
    ) -> Result<(), Refused> {
        let (w, h) = (self.width as f32, self.height as f32);
        let grey;
        let picture = if l.grey {
            grey = greyed(picture);
            &grey
        } else {
            picture
        };
        place(
            canvas,
            picture,
            l,
            (l.x * w, l.y * h),
            (l.width * w, l.height * h),
            l.opacity,
            opaque,
            mask,
        );
        if matches!(l.key, LayerKey::Behind(_) | LayerKey::CellBehind(..))
            && let Some(all) = IntRect::from_xywh(0, 0, self.width, self.height)
        {
            blur_region(canvas, all, (l.blur * h) as usize);
        }
        Ok(())
    }

    fn moving(
        &mut self,
        l: &Layer,
        media: MediaId,
        at: Ticks,
        speed: u32,
    ) -> Result<Arc<Pixmap>, Refused> {
        let key = self.decoder_of(l);
        if !self.decoders.contains_key(&key) {
            let started = Decoder::start(
                &self.shared,
                &self.project,
                media,
                at,
                speed,
                self.rate,
                self.target(l),
            )?;
            self.decoders.insert(key, started);
        }
        let (shared, project, rate, target) = (
            self.shared.clone(),
            self.project.clone(),
            self.rate,
            self.target(l),
        );
        let Some(decoder) = self.decoders.get_mut(&key) else {
            return Err(refused("decoder", "No decoder."));
        };
        if decoder.media != media || decoder.speed != speed {
            *decoder = Decoder::start(&shared, &project, media, at, speed, rate, target)?;
        }
        decoder.frame(at, speed, &shared, &project, rate)
    }

    fn image(&mut self, media: MediaId) -> Result<Arc<Pixmap>, Refused> {
        self.frozen(media, Ticks::ZERO)
    }

    /// One picture of a file, kept for the next frames. For stills and freeze frames.
    fn frozen(&mut self, media: MediaId, at: Ticks) -> Result<Arc<Pixmap>, Refused> {
        if let Some(found) = self.held.get(&(media, at)) {
            return Ok(found.clone());
        }
        let file = self.project.media(media).ok_or_else(|| {
            refused(
                "no_such_media",
                "A file used in this edit is not in the project.",
            )
        })?;
        let (fw, fh) = decode_size(&file.kind, self.width);
        let mut command = self.shared.tools.ffmpeg();
        crate::tools::seek(
            &mut command,
            at.seconds(),
            matches!(file.kind, MediaKind::Image { .. }),
        );
        command.arg("-i").arg(&file.path);
        command.args([
            "-frames:v",
            "1",
            "-vf",
            &format!("{}scale={fw}:{fh}:flags=lanczos,format=rgba", hd_matrix(&file.kind)),
            "-f",
            "rawvideo",
            "-",
        ]);
        let bytes = self.shared.procs.run_ok(command)?;
        let pixmap = to_pixmap(&bytes, fw, fh).ok_or_else(|| {
            refused(
                "cannot_read",
                format!("Could not read a picture from {}.", file.name),
            )
        })?;
        if self.held.len() > 12 {
            self.held.clear();
        }
        let pixmap = Arc::new(pixmap);
        self.held.insert((media, at), pixmap.clone());
        Ok(pixmap)
    }
}

/// The blurred copy behind a clip shares the clip's decoder.
fn decoder_key(key: LayerKey) -> LayerKey {
    match key {
        LayerKey::Behind(clip) => LayerKey::Clip(clip),
        LayerKey::CellBehind(split, n) => LayerKey::Cell(split, n),
        other => other,
    }
}

fn with_speed(paint: &Paint) -> Paint {
    match paint {
        Paint::Loop { media, at } => Paint::Video {
            media: *media,
            at: *at,
            speed_percent: 100,
        },
        other => other.clone(),
    }
}

impl Decoder {
    fn start(
        shared: &Arc<Shared>,
        project: &Project,
        media: MediaId,
        at: Ticks,
        speed: u32,
        rate: Rate,
        size: (u32, u32),
    ) -> Result<Decoder, Refused> {
        let file = project.media(media).ok_or_else(|| {
            refused(
                "no_such_media",
                "A file used in this edit is not in the project.",
            )
        })?;
        let (width, height) = size;
        // One frame for each frame of the edit: the filter picks the nearest frame of the file for each
        // moment, so speed changes need nothing else.
        let rate_out = rate.frames as f64 / rate.seconds as f64 * 100.0 / f64::from(speed.max(1));
        let mut command = shared.tools.ffmpeg();
        crate::tools::seek(
            &mut command,
            at.seconds(),
            matches!(file.kind, MediaKind::Image { .. }),
        );
        command.arg("-i").arg(&file.path);
        command.args([
            "-an",
            "-vf",
            &format!("fps={rate_out:.6},{}scale={width}:{height}:flags=lanczos,format=rgba", hd_matrix(&file.kind)),
            "-f",
            "rawvideo",
            "-",
        ]);
        command.stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = shared.procs.spawn(&mut command)?;
        let process = child.id();
        let mut out = child
            .stdout
            .take()
            .ok_or_else(|| refused("decoder", "No pipe from ffmpeg."))?;
        let (send, frames) = sync_channel(6);
        let bytes_each = (width * height * 4) as usize;
        std::thread::spawn(move || {
            loop {
                let mut bytes = vec![0u8; bytes_each];
                if out.read_exact(&mut bytes).is_err() {
                    let _ = send.send(None);
                    break;
                }
                // A video has no see-through parts, so nothing needs multiplying.
                let Some(pixmap) = tiny_skia::IntSize::from_wh(width, height)
                    .and_then(|size| Pixmap::from_vec(bytes, size))
                else {
                    break;
                };
                if send.send(Some(pixmap)).is_err() {
                    break;
                }
            }
            // Wait is needed so that the program does not stay as a zombie.
            let _ = child.wait();
        });
        Ok(Decoder {
            media,
            speed,
            process,
            frames,
            next: at,
            last: None,
            size,
            shared: shared.clone(),
        })
    }

    /// The picture at this moment of the file. Starts again if it is not the one that comes next.
    fn frame(
        &mut self,
        at: Ticks,
        speed: u32,
        shared: &Arc<Shared>,
        project: &Project,
        rate: Rate,
    ) -> Result<Arc<Pixmap>, Refused> {
        if let Some((last_at, picture)) = &self.last
            && *last_at == at
        {
            return Ok(picture.clone());
        }
        let step = rate.footage(Frames(1), speed);
        if (at.0 - self.next.0).abs() > step.0 / 2 + 1 {
            *self = Decoder::start(shared, project, self.media, at, speed, rate, self.size)?;
        }
        let began = std::time::Instant::now();
        let received = self.frames.recv();
        WAITED.fetch_add(
            began.elapsed().as_micros() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
        let picture = match received {
            Ok(Some(picture)) => Arc::new(picture),
            // The file ended a frame early: hold the last picture. If nothing came at all, say so.
            _ => match &self.last {
                Some((_, held)) => held.clone(),
                None => {
                    return Err(refused(
                        "cannot_read",
                        "A video file gave no pictures. Is it damaged?",
                    ));
                }
            },
        };
        self.last = Some((at, picture.clone()));
        self.next = at + step;
        Ok(picture)
    }
}

/// Pictures are not decoded larger than twice the frame: nothing shows more than that.
/// A video of 720 lines or more that does not say which colour matrix it uses is BT.709 for the page's
/// player and BT.601 for ffmpeg, so the export's colours would differ from what was seen. This reads every
/// such video as BT.709, like the page. (It sets the matrix whatever the file says: a rare HD video that
/// says BT.601 is then read wrongly here. Pictures are left alone: a JPEG is BT.601 for both.)
fn hd_matrix(kind: &MediaKind) -> &'static str {
    match kind {
        MediaKind::Video { height, .. } if *height >= 720 => {
            "setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709,"
        }
        _ => "",
    }
}

fn decode_size(kind: &MediaKind, frame_width: u32) -> (u32, u32) {
    let (w, h) = kind.size().unwrap_or((frame_width, frame_width));
    let limit = frame_width * 2;
    let (w, h) = if w > limit {
        (
            limit,
            (u64::from(h) * u64::from(limit) / u64::from(w)) as u32,
        )
    } else {
        (w, h)
    };
    (w.max(2) & !1, h.max(2) & !1)
}

/// Premultiplies. `bytes` are red, green, blue and see-through for each pixel.
pub fn to_pixmap(bytes: &[u8], width: u32, height: u32) -> Option<Pixmap> {
    if bytes.len() != (width * height * 4) as usize {
        return None;
    }
    let mut pixmap = Pixmap::new(width, height)?;
    for (to, from) in pixmap
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(bytes.as_chunks::<4>().0.iter())
    {
        let a = u32::from(from[3]);
        to[0] = (u32::from(from[0]) * a / 255) as u8;
        to[1] = (u32::from(from[1]) * a / 255) as u8;
        to[2] = (u32::from(from[2]) * a / 255) as u8;
        to[3] = from[3];
    }
    Some(pixmap)
}

#[allow(clippy::too_many_arguments)]
/// Draw a picture centred at `at`, `size` pixels large, turned by the layer's angle and cut by its crop.
fn place(
    canvas: &mut Pixmap,
    picture: &Pixmap,
    l: &Layer,
    at: (f32, f32),
    size: (f32, f32),
    opacity: f32,
    opaque: bool,
    mask: Option<&Mask>,
) {
    let (mut sw, mut sh) = (picture.width() as f32, picture.height() as f32);
    let c = l.crop;
    let (left, top) = (at.0 - size.0 / 2.0, at.1 - size.1 / 2.0);
    let in_place = (size.0 - sw).abs() < 0.01
        && (size.1 - sh).abs() < 0.01
        && (left - left.round()).abs() < 0.01
        && (top - top.round()).abs() < 0.01;
    if opaque
        && in_place
        && l.turn == 0.0
        && opacity >= 0.999
        && mask.is_none()
        && c.left + c.top + c.right + c.bottom == 0.0
    {
        // The usual case, a video filling the frame: no drawing needed, only copying.
        copy_rows(canvas, picture, left.round() as i32, top.round() as i32);
        return;
    }
    let cropped;
    let mut source = picture;
    if c.left + c.top + c.right + c.bottom > 0.0 {
        let (x, y) = ((c.left * sw) as i32, (c.top * sh) as i32);
        let (cw, ch) = (
            ((1.0 - c.left - c.right) * sw) as u32,
            ((1.0 - c.top - c.bottom) * sh) as u32,
        );
        if let Some(part) =
            IntRect::from_xywh(x, y, cw.max(1), ch.max(1)).and_then(|r| picture.clone_rect(r))
        {
            cropped = part;
            source = &cropped;
            (sw, sh) = (source.width() as f32, source.height() as f32);
        }
    }
    // A crop shows less, so the same share of the size is kept: the visible part is `size` large.
    let transform = Transform::from_translate(at.0, at.1)
        .pre_rotate(l.turn)
        .pre_scale(size.0 / sw.max(1.0), size.1 / sh.max(1.0))
        .pre_translate(-sw / 2.0, -sh / 2.0);
    let paint = PixmapPaint {
        opacity: opacity.clamp(0.0, 1.0),
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    canvas.draw_pixmap(0, 0, source.as_ref(), &paint, transform, mask);
}

/// Copy a picture onto the canvas with its top left at `x`, `y`, as far as it fits.
fn copy_rows(canvas: &mut Pixmap, picture: &Pixmap, x: i32, y: i32) {
    let (cw, ch) = (canvas.width() as i32, canvas.height() as i32);
    let (pw, ph) = (picture.width() as i32, picture.height() as i32);
    let (x0, x1) = (x.max(0), (x + pw).min(cw));
    if x1 <= x0 {
        return;
    }
    let width = (x1 - x0) as usize * 4;
    for row in y.max(0)..(y + ph).min(ch) {
        let from = ((row - y) * pw + (x0 - x)) as usize * 4;
        let to = (row * cw + x0) as usize * 4;
        canvas.data_mut()[to..to + width].copy_from_slice(&picture.data()[from..from + width]);
    }
}

fn greyed(picture: &Pixmap) -> Pixmap {
    let mut out = picture.clone();
    for p in out.data_mut().as_chunks_mut::<4>().0.iter_mut() {
        let y = ((u32::from(p[0]) * 77 + u32::from(p[1]) * 150 + u32::from(p[2]) * 29) >> 8) as u8;
        p[0] = y;
        p[1] = y;
        p[2] = y;
    }
    out
}

/// "#rrggbb" or "#rrggbbaa": the colour and how see-through-not it is.
pub fn parse_colour_alpha(text: &str) -> (u8, u8, u8, u8) {
    let hex = text.trim_start_matches('#');
    let (r, g, b) = parse_colour(text);
    let a = hex
        .get(6..8)
        .and_then(|h| u8::from_str_radix(h, 16).ok())
        .unwrap_or(255);
    (r, g, b, a)
}

/// The part of the frame a layer may draw in: its window, with rounded corners. None: all of it.
fn window_mask(l: &Layer, width: u32, height: u32) -> Option<Mask> {
    let win = l.window?;
    let (w, h) = (width as f32, height as f32);
    let path = rounded_path(
        win.x * w,
        win.y * h,
        win.width * w,
        win.height * h,
        l.round * h,
    )?;
    let mut mask = Mask::new(width, height)?;
    mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
    Some(mask)
}

/// A rectangle with circular corners of radius `r`, as a CSS `border-radius` draws it.
fn rounded_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.max(0.0).min(w / 2.0).min(h / 2.0);
    let mut b = PathBuilder::new();
    if r < 0.5 {
        b.push_rect(Rect::from_xywh(x, y, w, h)?);
        return b.finish();
    }
    let k = r * 0.552_284_8;
    b.move_to(x + r, y);
    b.line_to(x + w - r, y);
    b.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    b.line_to(x + w, y + h - r);
    b.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    b.line_to(x + r, y + h);
    b.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    b.line_to(x, y + r);
    b.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    b.close();
    b.finish()
}

pub fn parse_colour(text: &str) -> (u8, u8, u8) {
    let hex = text.trim_start_matches('#');
    let part = |i: usize| {
        hex.get(i..i + 2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
            .unwrap_or(0)
    };
    (part(0), part(2), part(4))
}

/// A soft blur of one box of the canvas: three passes of a sliding average each way.
fn blur_region(canvas: &mut Pixmap, rect: IntRect, radius: usize) {
    let (cw, ch) = (canvas.width() as i32, canvas.height() as i32);
    let (x0, y0) = (rect.x().max(0), rect.y().max(0));
    let (x1, y1) = (
        (rect.x() + rect.width() as i32).min(cw),
        (rect.y() + rect.height() as i32).min(ch),
    );
    if x1 <= x0 || y1 <= y0 || radius == 0 {
        return;
    }
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let stride = cw as usize * 4;
    let data = canvas.data_mut();
    let mut region = vec![0u8; w * h * 4];
    for y in 0..h {
        let from = (y + y0 as usize) * stride + x0 as usize * 4;
        region[y * w * 4..(y + 1) * w * 4].copy_from_slice(&data[from..from + w * 4]);
    }
    for _ in 0..3 {
        box_pass(&mut region, w, h, radius.min(w / 2).max(1), true);
        box_pass(&mut region, w, h, radius.min(h / 2).max(1), false);
    }
    for y in 0..h {
        let to = (y + y0 as usize) * stride + x0 as usize * 4;
        data[to..to + w * 4].copy_from_slice(&region[y * w * 4..(y + 1) * w * 4]);
    }
}

/// One sliding average along rows (`across`) or columns.
fn box_pass(pixels: &mut [u8], w: usize, h: usize, radius: usize, across: bool) {
    let (lines, length, step, jump) = if across {
        (h, w, 4, w * 4)
    } else {
        (w, h, w * 4, 4)
    };
    let mut line = vec![[0u8; 4]; length];
    for n in 0..lines {
        let base = n * jump;
        for (i, px) in line.iter_mut().enumerate() {
            px.copy_from_slice(&pixels[base + i * step..base + i * step + 4]);
        }
        let mut sum = [0u32; 4];
        let window = |i: isize| line[i.clamp(0, length as isize - 1) as usize];
        for i in -(radius as isize)..=(radius as isize) {
            for (s, v) in sum.iter_mut().zip(window(i)) {
                *s += u32::from(v);
            }
        }
        let count = (2 * radius + 1) as u32;
        for i in 0..length {
            for c in 0..4 {
                pixels[base + i * step + c] = (sum[c] / count) as u8;
            }
            let (leaving, entering) = (
                window(i as isize - radius as isize),
                window(i as isize + radius as isize + 1),
            );
            for c in 0..4 {
                sum[c] = sum[c] + u32::from(entering[c]) - u32::from(leaving[c]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read() {
        assert_eq!(parse_colour("#ff8000"), (255, 128, 0));
        assert_eq!(parse_colour("nonsense"), (0, 0, 0));
    }

    #[test]
    fn blurring_spreads_a_dot_and_keeps_the_rest() {
        let mut canvas = Pixmap::new(40, 40).unwrap_or_else(|| unreachable!());
        canvas.fill(tiny_skia::Color::BLACK);
        let i = (20 * 40 + 20) * 4;
        canvas.data_mut()[i..i + 3].copy_from_slice(&[255, 255, 255]);
        blur_region(
            &mut canvas,
            IntRect::from_xywh(0, 0, 20, 40).unwrap_or_else(|| unreachable!()),
            3,
        );
        // The dot is in the half that was not blurred.
        assert_eq!(canvas.data()[i], 255);
        let j = (20 * 40 + 10) * 4;
        blur_region(
            &mut canvas,
            IntRect::from_xywh(0, 0, 40, 40).unwrap_or_else(|| unreachable!()),
            3,
        );
        assert!(canvas.data()[i] < 255 && canvas.data()[i] > 0);
        assert!(canvas.data()[j] < 255);
    }

    #[test]
    fn premultiplying_keeps_opaque_pixels() {
        let p =
            to_pixmap(&[10, 20, 30, 255, 200, 200, 200, 0], 2, 1).unwrap_or_else(|| unreachable!());
        assert_eq!(&p.data()[..4], &[10, 20, 30, 255]);
        assert_eq!(&p.data()[4..], &[0, 0, 0, 0]);
    }
}

#[cfg(test)]
mod speed {
    use super::*;

    /// `cargo test --release -p editor-media how_fast -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn how_fast_is_a_full_frame() {
        let (w, h) = (1920, 1080);
        let mut canvas = Pixmap::new(w, h).unwrap_or_else(|| unreachable!());
        let picture = Pixmap::new(w, h).unwrap_or_else(|| unreachable!());
        let layer = Layer {
            key: LayerKey::Caption,
            paint: Paint::BlurBox,
            x: 0.5,
            y: 0.5,
            width: 1.0,
            height: 1.0,
            scale: 1.0,
            turn: 0.0,
            opacity: 1.0,
            crop: Default::default(),
            blur: 0.0,
            grey: false,
            window: None,
            round: 0.0,
        };
        for (name, opaque) in [("copied", true), ("blended", false)] {
            let began = std::time::Instant::now();
            for _ in 0..20 {
                place(
                    &mut canvas,
                    &picture,
                    &layer,
                    (960.0, 540.0),
                    (1920.0, 1080.0),
                    1.0,
                    opaque,
                    None,
                );
            }
            eprintln!(
                "full frame, {name}: {:.1} ms",
                began.elapsed().as_secs_f64() * 50.0
            );
        }
        let began = std::time::Instant::now();
        for _ in 0..20 {
            place(
                &mut canvas,
                &picture,
                &layer,
                (960.0, 540.0),
                (1940.0, 1091.0),
                1.0,
                true,
                None,
            );
        }
        eprintln!(
            "full frame, scaled a little: {:.1} ms",
            began.elapsed().as_secs_f64() * 50.0
        );
    }

    #[test]
    fn an_opaque_picture_in_place_is_copied_exactly() {
        let mut canvas = Pixmap::new(8, 6).unwrap_or_else(|| unreachable!());
        let mut picture = Pixmap::new(4, 4).unwrap_or_else(|| unreachable!());
        picture.fill(tiny_skia::Color::from_rgba8(10, 20, 30, 255));
        let layer = Layer {
            key: LayerKey::Caption,
            paint: Paint::BlurBox,
            x: 0.5,
            y: 0.5,
            width: 1.0,
            height: 1.0,
            scale: 1.0,
            turn: 0.0,
            opacity: 1.0,
            crop: Default::default(),
            blur: 0.0,
            grey: false,
            window: None,
            round: 0.0,
        };
        place(
            &mut canvas,
            &picture,
            &layer,
            (4.0, 3.0),
            (4.0, 4.0),
            1.0,
            true,
            None,
        );
        // Its top left is at 2, 1; the bottom row falls off the canvas.
        let at = |x: usize, y: usize| canvas.data()[(y * 8 + x) * 4..(y * 8 + x) * 4 + 4].to_vec();
        assert_eq!(at(2, 1), [10, 20, 30, 255]);
        assert_eq!(at(5, 4), [10, 20, 30, 255]);
        assert_eq!(at(1, 1), [0, 0, 0, 0]);
        assert_eq!(at(6, 1), [0, 0, 0, 0]);
    }
}
