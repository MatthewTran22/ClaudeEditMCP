//! C1 of CREATIVE.md: crop and split screen. Boxes are always `[left, top, right, bottom]` as parts of the
//! frame (0 to 1), as `t.zoom({box})` already is. Core does the maths (`SplitLayout::boxes`, `layers_at`);
//! this file only turns what a script says into `Crop`, `Cell` and `What::Split`.

use editor_core::{Cell, CellSource, Corner, Rect, SplitLayout, SplitMove};

use super::*;

/// `[l, t, r, b]`, the part of the picture that is shown. Refused when it is not a box inside the frame.
fn box_of(v: &Value, what: &str) -> Res<[f32; 4]> {
    let n: Vec<f64> = v
        .as_array()
        .map(|l| l.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    let words = format!(
        "{what}: a box is [left, top, right, bottom] as parts of the frame, from 0 to 1, for example [0, 0, 0.27, 0.36] for the top left corner. look(t, [\"time\"], {{grid:true}}) shows where things are."
    );
    if n.len() != 4 || n.iter().any(|x| !(0.0..=1.0).contains(x)) || n[2] <= n[0] || n[3] <= n[1] {
        return Err(bad(words));
    }
    if (n[2] - n[0]) < 0.02 || (n[3] - n[1]) < 0.02 {
        return Err(bad(format!(
            "{what}: a box under 2% of the picture across or down is too small to show."
        )));
    }
    Ok([n[0] as f32, n[1] as f32, n[2] as f32, n[3] as f32])
}

/// The part shown, as how much is hidden at each side (core's `Crop`).
fn crop_of(b: [f32; 4]) -> Crop {
    Crop {
        left: b[0],
        top: b[1],
        right: 1.0 - b[2],
        bottom: 1.0 - b[3],
    }
}

/// And back, to say it to Claude.
fn box_text(c: &Crop) -> String {
    let r = |x: f32| (x * 1000.0).round() / 1000.0;
    format!(
        "[{}, {}, {}, {}]",
        r(c.left),
        r(c.top),
        r(1.0 - c.right),
        r(1.0 - c.bottom)
    )
}

/// `"i40.1"`: cell 1 of the split i40.
pub(super) fn parse_cell_ref(s: &str) -> Option<(ItemId, u8)> {
    let (a, b) = s.strip_prefix('i')?.split_once('.')?;
    Some((ItemId(a.parse().ok()?), b.parse().ok()?))
}

/// What a layout calls its cells, in order.
fn names_of(layout: SplitLayout) -> &'static [&'static str] {
    match layout {
        SplitLayout::LeftRight => &["left", "right"],
        SplitLayout::TopBottom => &["top", "bottom"],
        SplitLayout::PictureInPicture { .. } => &["main", "small"],
        SplitLayout::Thirds => &["left", "middle", "right"],
        SplitLayout::Free => &["cell0", "cell1", "cell2", "cell3"],
    }
}

fn layout_text(layout: SplitLayout) -> &'static str {
    match layout {
        SplitLayout::LeftRight => "left_right",
        SplitLayout::TopBottom => "top_bottom",
        SplitLayout::PictureInPicture { .. } => "pip",
        SplitLayout::Thirds => "thirds",
        SplitLayout::Free => "free",
    }
}

fn motion_of(o: &Value, key: &str, default: SplitMove) -> Res<SplitMove> {
    match o.get(key).and_then(Value::as_str) {
        None => Ok(default),
        Some("cut") => Ok(SplitMove::Cut),
        Some("slide") => Ok(SplitMove::Slide),
        Some("fade") => Ok(SplitMove::Fade),
        Some("grow") => Ok(SplitMove::Grow),
        Some(other) => Err(bad(format!(
            "{key}: \"{other}\" is not known. Use cut, slide, fade or grow."
        ))),
    }
}

impl Session {
    /// `t.crop(clips, [l, t, r, b])`: the part of the video that is used. It fills the picture, so the
    /// face cam of a stream can be made big. No box takes the crop away. No clips: all that play.
    ///
    /// `t.crop(null, box, {from, until})` crops only that time of the edit (seconds, or words said on it):
    /// the clip is split at both points first, and the middle piece is cropped.
    pub(super) fn crop(
        &mut self,
        tid: TimelineId,
        clips: &Value,
        b: &Value,
        range: &Value,
    ) -> Res<Value> {
        if range.get("from").is_some() || range.get("until").is_some() {
            return self.crop_range(tid, b, range);
        }
        let t = self.timeline(tid)?;
        let mut skipped: Vec<u32> = Vec::new();
        let ids = if clips.is_null() {
            // All that play, but not those of a good slice: those are the person's, and only open_again
            // lets Claude change them.
            let mut ids = Vec::new();
            for c in t.main.iter().filter(|c| c.is_live()) {
                let good = c
                    .slice
                    .and_then(|s| t.slice(s))
                    .filter(|s| s.state == editor_core::SliceState::Good);
                match good {
                    Some(s) => {
                        if !skipped.contains(&s.id.0) {
                            skipped.push(s.id.0);
                        }
                    }
                    None => ids.push(c.id),
                }
            }
            ids
        } else {
            playing(&t, clip_list(clips)?)?
        };
        let left = if skipped.is_empty() {
            String::new()
        } else {
            let names: Vec<String> = skipped.iter().map(|n| format!("s{n}")).collect();
            format!(
                " Left as they are, because they are good: {}. If the person asked for a change in chat, open it again first (t.open_again(\"s{}\")), then change it.",
                names.join(", "),
                skipped[0]
            )
        };
        if ids.is_empty() {
            return Err(bad(format!(
                "There are no clips to crop.{left} t.clips() lists the clips."
            )));
        }
        let crop = if b.is_null() {
            Crop::default()
        } else {
            crop_of(box_of(b, "t.crop")?)
        };
        let count = ids.len();
        self.apply(Command::ChangeClips {
            clips: ids,
            to: ClipChange {
                crop: Some(crop),
                ..ClipChange::default()
            },
        })?;
        Ok(json!(if b.is_null() {
            format!("crop taken away from {count} clip(s).{left}")
        } else {
            format!(
                "{count} clip(s) cropped to {}: that part fills the picture. look(t, [\"time\"]) shows it.{left}",
                box_text(&crop)
            )
        }))
    }

    /// A crop for a stretch inside a clip: split at its start and its end, crop the piece between.
    fn crop_range(&mut self, tid: TimelineId, b: &Value, range: &Value) -> Res<Value> {
        let (Some(from), Some(until)) = (range.get("from"), range.get("until")) else {
            return Err(bad("t.crop(undefined, box, {from, until}): give both, as seconds on the edit or words said on it."));
        };
        let crop = if b.is_null() {
            Crop::default()
        } else {
            crop_of(box_of(b, "t.crop")?)
        };
        let first = self.when(tid, from, &Pick::default(), None)?;
        let last = self.when(tid, until, &Pick::default(), Some(first.frame + Frames(1)))?;
        if first.clip != last.clip {
            return Err(bad(
                "from and until are in different clips. Crop each clip with t.crop(\"c12\", box) (t.clips() lists them), or give a range inside one clip.",
            ));
        }
        let from_at = first.at;
        let to_at = if matches!(until, Value::String(s) if !looks_like_time(s)) {
            last.end
        } else {
            last.at
        };
        if to_at <= from_at {
            return Err(bad("until is not after from."));
        }
        let t = self.timeline(tid)?;
        let whole = t
            .clip(first.clip)
            .cloned()
            .ok_or_else(|| refused("no_such_clip", "The clip is gone."))?;
        let near = Ticks::from_seconds(0.05);
        let mut mid = whole.id;
        if from_at > whole.start + near {
            self.apply(Command::Split {
                clip: whole.id,
                at: from_at,
            })?;
        }
        // The piece that starts at from, and then the one that ends at until.
        let find = |s: &Self, at: Ticks| -> Option<ClipId> {
            let t = s.draft.project.timeline(tid)?;
            t.main
                .iter()
                .find(|c| {
                    c.is_live()
                        && c.media() == whole.media()
                        && c.start <= at + near
                        && c.start + near >= at
                })
                .map(|c| c.id)
        };
        if from_at > whole.start + near {
            mid = find(self, from_at)
                .ok_or_else(|| refused("not_made", "The clip was not split."))?;
        }
        let piece = self
            .timeline(tid)?
            .clip(mid)
            .cloned()
            .ok_or_else(|| refused("no_such_clip", "The clip is gone."))?;
        if to_at + near < piece.end(t.rate) {
            self.apply(Command::Split {
                clip: mid,
                at: to_at,
            })?;
            mid = find(self, from_at.max(piece.start))
                .ok_or_else(|| refused("not_made", "The clip was not split."))?;
        }
        self.apply(Command::ChangeClips {
            clips: vec![mid],
            to: ClipChange {
                crop: Some(crop),
                ..ClipChange::default()
            },
        })?;
        Ok(json!(format!(
            "c{} (from {} to {} of the footage) cropped to {}: the clip was split at those points first, so only that stretch is cropped.",
            mid.0,
            clock(from_at),
            clock(to_at),
            box_text(&crop)
        )))
    }

    /// One cell from what a script says: `{}` the main video whole, `{crop}`, `{media|file, from, crop}`,
    /// `{colour}`; also `fit:"whole"`, `round`, and `box` to put it somewhere else.
    fn cell_from(
        project: &editor_core::Project,
        spec: &Value,
        base: Rect,
        what: &str,
    ) -> Res<Cell> {
        if !spec.is_null() && !spec.is_object() {
            return Err(bad(format!(
                "{what}: a cell is an object: {{}} (the video), {{crop:[l,t,r,b]}}, {{media:\"m4\"}} or {{colour:\"#1d1b2e\"}}."
            )));
        }
        for gone in ["chat"] {
            if spec.get(gone).is_some() {
                return Err(bad(format!(
                    "{what}: {gone} in a cell is not built yet. Make the split with a colour panel now; guide(\"creative\") says what exists."
                )));
            }
        }
        let box_ = match spec.get("box") {
            Some(v) => {
                let b = box_of(v, &format!("{what}.box"))?;
                Rect::new(b[0], b[1], b[2] - b[0], b[3] - b[1])
            }
            None => base,
        };
        let source = if let Some(c) = spec.get("colour").or_else(|| spec.get("color")) {
            let text = c.as_str().unwrap_or("");
            check_colour(what, text)?;
            CellSource::Colour(text.to_string())
        } else if let Some(m) = spec.get("media").or_else(|| spec.get("file")) {
            let media = media_id(m)?;
            let found = project.media(media).ok_or_else(|| {
                refused(
                    "no_such_media",
                    format!(
                        "{what}: there is no file m{}. project() lists them.",
                        media.0
                    ),
                )
            })?;
            if found.kind.size().is_none() {
                return Err(bad(format!(
                    "{what}: a sound has no picture. Use a video or a picture."
                )));
            }
            let from = spec
                .get("from")
                .map(ticks)
                .transpose()?
                .unwrap_or(Ticks::ZERO);
            CellSource::Media { media, from }
        } else {
            CellSource::Main
        };
        let mut cell = Cell::new(box_, source);
        if let Some(v) = spec.get("crop") {
            cell.crop = crop_of(box_of(v, &format!("{what}.crop"))?);
        }
        match spec.get("fit").and_then(Value::as_str) {
            None | Some("fill") => {}
            Some("whole") => cell.fit = editor_core::Fit::Whole,
            Some(other) => {
                return Err(bad(format!(
                    "{what}.fit: use fill or whole, not \"{other}\"."
                )));
            }
        }
        cell.round = seconds(spec, "round").unwrap_or(0.0).clamp(0.0, 0.5) as f32;
        Ok(cell)
    }

    /// `t.split({at, until, layout, left, right, ...})`: the stream in cells for a while.
    pub(super) fn split_screen(&mut self, tid: TimelineId, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let name = o
            .get("layout")
            .and_then(Value::as_str)
            .unwrap_or("left_right");
        let corner = match o
            .get("corner")
            .and_then(Value::as_str)
            .unwrap_or("bottom_right")
        {
            "top_left" => Corner::TopLeft,
            "top_right" => Corner::TopRight,
            "bottom_left" => Corner::BottomLeft,
            "bottom_right" => Corner::BottomRight,
            other => {
                return Err(bad(format!(
                    "corner: \"{other}\" is not known. Use top_left, top_right, bottom_left or bottom_right."
                )));
            }
        };
        // face_big is a top and bottom split whose top is the cropped face cam.
        let (layout, face_big) = match name {
            "left_right" => (SplitLayout::LeftRight, false),
            "top_bottom" => (SplitLayout::TopBottom, false),
            "face_big" => (SplitLayout::TopBottom, true),
            "pip" | "picture_in_picture" => (SplitLayout::PictureInPicture { corner }, false),
            "thirds" => (SplitLayout::Thirds, false),
            "free" => (SplitLayout::Free, false),
            other => {
                return Err(bad(format!(
                    "layout: \"{other}\" is not known. Use left_right, top_bottom, pip, thirds, face_big or free."
                )));
            }
        };
        let gap =
            seconds(o, "gap").unwrap_or(if matches!(layout, SplitLayout::PictureInPicture { .. }) {
                0.0
            } else {
                0.01
            }) as f32;
        let names = names_of(layout);
        let starting = if layout == SplitLayout::Free {
            // Free: the cells come as a list, each with its own box.
            Vec::new()
        } else {
            layout.starting_cells(gap)
        };
        let mut cells = Vec::new();
        // A character that stands in a cell is made after the split: (cell number, what was said).
        let mut standing: Vec<(usize, Value)> = Vec::new();
        if layout == SplitLayout::Free {
            let list = o.get("cells").and_then(Value::as_array).ok_or_else(|| {
                bad("layout:\"free\" needs cells: [{box:[l,t,r,b], ...}], each with its own box.")
            })?;
            for (n, spec) in list.iter().enumerate() {
                if spec.get("box").is_none() {
                    return Err(bad(format!("cells[{n}] needs a box:[l,t,r,b].")));
                }
                if let Some(c) = spec.get("character") {
                    standing.push((n, c.clone()));
                }
                cells.push(Self::cell_from(
                    &self.draft.project,
                    spec,
                    Rect::FULL,
                    &format!("cells[{n}]"),
                )?);
            }
        } else {
            for (n, start) in starting.iter().enumerate() {
                let spec = o.get(names[n]).or_else(|| o.get(format!("cell{n}")));
                match spec {
                    // Not said: the first cell is the video, the others a dark panel.
                    None => cells.push(start.clone()),
                    Some(spec) => {
                        if let Some(c) = spec.get("character") {
                            standing.push((n, c.clone()));
                        }
                        cells.push(Self::cell_from(
                            &self.draft.project,
                            spec,
                            start.box_,
                            names[n],
                        )?)
                    }
                }
            }
            if face_big && !matches!(cells[0].source, CellSource::Main)
                || face_big && cells[0].crop == Crop::default()
            {
                return Err(bad(
                    "face_big needs top:{crop:[l,t,r,b]}: the face cam, cut out of the stream. look(t, [\"time\"], {grid:true}) shows where it is. The game is shown below it.",
                ));
            }
            if face_big && o.get("bottom").is_none() {
                cells[1] = Cell::new(starting[1].box_, CellSource::Main);
            }
        }
        if cells.is_empty() || cells.len() > 6 {
            return Err(bad("A split has 1 to 6 cells."));
        }
        let background = match o.get("background").and_then(Value::as_str) {
            Some(c) => {
                check_colour("background", c)?;
                c.to_string()
            }
            None => "#000000".to_string(),
        };
        let pip = matches!(layout, SplitLayout::PictureInPicture { .. });
        let default_move = if pip {
            SplitMove::Grow
        } else {
            SplitMove::Slide
        };
        let what = What::Split {
            layout,
            cells: cells.clone(),
            gap,
            background,
            enter: motion_of(o, "enter", default_move)?,
            leave: motion_of(o, "leave", default_move)?,
            length_in: frames(seconds(o, "enter_for").unwrap_or(0.4), &t).max(Frames(1)),
            length_out: frames(seconds(o, "leave_for").unwrap_or(0.4), &t).max(Frames(1)),
        };
        let (spot, end) = self.timing(tid, o, 5.0)?;
        let id = self.put_item(tid, LaneKind::Effects, what, spot.anchor(), end)?;
        let ids: Vec<String> = (0..cells.len()).map(|n| format!("i{}.{n}", id.0)).collect();
        let mut out = json!({ "id": format!("i{}", id.0), "cells": ids });
        // The characters of the cells stand for as long as the split, inside their cell.
        let mut made = Vec::new();
        for (n, spec) in standing {
            let mut c = match &spec {
                Value::String(who) => json!({ "who": who }),
                other => other.clone(),
            };
            for key in ["at", "until", "for", "near", "which"] {
                if c.get(key).is_none() && let Some(v) = o.get(key) {
                    c[key] = v.clone();
                }
            }
            c["in"] = json!(format!("i{}.{n}", id.0));
            made.push(self.character_put(tid, &c)?["item"].clone());
        }
        if !made.is_empty() {
            out["characters"] = json!(made);
        }
        let warn = self.creative_warnings(tid, id)?;
        if !warn.is_empty() {
            out["warn"] = json!(warn);
        }
        Ok(out)
    }

    /// `t.split("i40", {...})`: changes a split already made: way in and out, gap, background, and any
    /// cell by its name (the whole cell is then what is said, `{}` being the video whole).
    pub(super) fn change_split(&mut self, tid: TimelineId, id: &Value, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let id = item_id(id)?;
        let mut item = t.item(id).cloned().ok_or_else(|| {
            refused(
                "no_such_item",
                format!("There is no thing i{}. t.items() lists them.", id.0),
            )
        })?;
        let What::Split {
            layout,
            cells,
            gap,
            background,
            enter,
            leave,
            length_in,
            length_out,
        } = &mut item.what
        else {
            return Err(bad(format!(
                "i{} is not a split screen. t.items() lists them.",
                id.0
            )));
        };
        if o.get("layout").is_some() {
            return Err(bad(
                "A split keeps its layout. t.remove it and make a new one, or change a cell with box:[l,t,r,b].",
            ));
        }
        let names = names_of(*layout);
        for (n, cell) in cells.iter_mut().enumerate() {
            let spec = o
                .get(names.get(n).copied().unwrap_or(""))
                .or_else(|| o.get(format!("cell{n}")));
            if let Some(spec) = spec {
                *cell = Self::cell_from(
                    &self.draft.project,
                    spec,
                    cell.box_,
                    names.get(n).copied().unwrap_or("cell"),
                )?;
            }
        }
        if let Some(g) = seconds(o, "gap") {
            *gap = g as f32;
        }
        if let Some(c) = o.get("background").and_then(Value::as_str) {
            check_colour("background", c)?;
            *background = c.to_string();
        }
        *enter = motion_of(o, "enter", *enter)?;
        *leave = motion_of(o, "leave", *leave)?;
        if let Some(s) = seconds(o, "enter_for") {
            *length_in = frames(s, &t).max(Frames(1));
        }
        if let Some(s) = seconds(o, "leave_for") {
            *length_out = frames(s, &t).max(Frames(1));
        }
        self.apply(Command::ChangeItem { item })?;
        Ok(json!(format!("i{} changed. t.items() shows it.", id.0)))
    }

    /// The gentle warnings core has for what was just made, for this split and what stands in it.
    fn creative_warnings(&mut self, tid: TimelineId, id: ItemId) -> Res<Vec<String>> {
        let t = self.timeline(tid)?;
        let layout = lay_out(&t);
        Ok(
            editor_core::check::check(&self.draft.project, &self.draft.library, &t, &layout)
                .into_iter()
                .filter(|w| w.kind == editor_core::check::WarningKind::Creative)
                .filter(|w| w.item == Some(id))
                .map(|w| format!("{} {}", on_clock(&t, w.at), w.message))
                .collect(),
        )
    }

    /// `in:"i40.1"` on a thing: it stands inside that cell, its place counted inside the cell.
    pub(super) fn cell_of(&self, tid: TimelineId, o: &Value) -> Res<Option<(ItemId, u8)>> {
        let Some(text) = o.get("in").and_then(Value::as_str) else {
            return Ok(None);
        };
        let Some((split, cell)) = parse_cell_ref(text) else {
            return Ok(None);
        };
        let t = self.timeline(tid)?;
        match t.item(split).map(|i| &i.what) {
            Some(What::Split { cells, .. }) if usize::from(cell) < cells.len() => {
                Ok(Some((split, cell)))
            }
            Some(What::Split { cells, .. }) => Err(bad(format!(
                "i{} has {} cells: i{}.0 to i{}.{}.",
                split.0,
                cells.len(),
                split.0,
                split.0,
                cells.len() - 1
            ))),
            _ => Err(bad(format!(
                "{text}: there is no split screen i{}. t.items() lists them.",
                split.0
            ))),
        }
    }

    /// `crop:[l,t,r,b]` of a picture put on top.
    pub(super) fn crop_option(&self, o: &Value) -> Res<Crop> {
        match o.get("crop") {
            None | Some(Value::Null) => Ok(Crop::default()),
            Some(v) => Ok(crop_of(box_of(v, "crop")?)),
        }
    }
}

/// A split in words, for `t.items()`.
pub(super) fn describe_split(what: &What) -> String {
    let What::Split {
        layout,
        cells,
        enter,
        leave,
        ..
    } = what
    else {
        return String::new();
    };
    let names = names_of(*layout);
    let parts: Vec<String> = cells
        .iter()
        .enumerate()
        .map(|(n, c)| {
            let source = match &c.source {
                CellSource::Main => "video".to_string(),
                CellSource::Colour(x) => format!("colour {x}"),
                CellSource::Media { media, .. } => format!("m{}", media.0),
            };
            let crop = if c.crop == Crop::default() {
                String::new()
            } else {
                format!(" crop {}", box_text(&c.crop))
            };
            format!("{}={source}{crop}", names.get(n).copied().unwrap_or("cell"))
        })
        .collect();
    format!(
        "split screen {}, in {:?}, out {:?}: {}",
        layout_text(*layout),
        enter,
        leave,
        parts.join("; ")
    )
}
