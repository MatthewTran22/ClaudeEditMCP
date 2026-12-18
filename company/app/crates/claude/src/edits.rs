//! The functions of `t = timeline(...)`: what Claude does to an edit. Each one is a few `Command`s.
//! Rules about natural cuts are here, so that every way in follows them.

use editor_core::layout::runs_on;
use editor_core::words::{ShownWord, clock, ends_sentence};
use editor_core::{
    Anchor, Clip, ClipChange, ClipId, Command, Crop, Ease, Edge, End, Frames, Framing, InsertAt,
    Item, ItemId, LaneKind, Layout, Motion, MotionKind, NewPiece, Place, Source, Span, TextLook,
    Ticks, Timeline, TimelineId, What, lay_out, lay_out_main, refused,
};
use serde_json::{Value, json};

use crate::host::*;

mod animation;
mod characters;
mod creative;

/// Which of several matches the script means.
#[derive(Default)]
pub struct Pick {
    pub which: Option<usize>,
    /// A time on the edit, in seconds.
    pub near: Option<f64>,
    pub in_clip: Option<ClipId>,
}

fn pick(o: &Value) -> Res<Pick> {
    Ok(Pick {
        which: o.get("which").and_then(Value::as_u64).map(|n| n as usize),
        near: o
            .get("near")
            .map(|n| ticks(n).map(|t| t.seconds()))
            .transpose()?,
        // `in:"i40.1"` is a cell of a split, not a clip.
        in_clip: o
            .get("in")
            .filter(|v| v.as_str().is_none_or(|s| creative::parse_cell_ref(s).is_none()))
            .map(clip_id)
            .transpose()?,
    })
}

/// A moment on the edit: which clip shows it, and which moment of the footage.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub clip: ClipId,
    /// On the clip's own clock.
    pub at: Ticks,
    /// Where the words end, when the spot is found by words.
    pub end: Ticks,
    pub frame: Frames,
    pub first_key: editor_core::WordKey,
    pub last_key: editor_core::WordKey,
}

impl Spot {
    fn anchor(&self) -> Anchor {
        Anchor::Moment {
            clip: self.clip,
            at: self.at,
        }
    }
}

/// A slice's own place longer than this is a stretch to choose from, not a moment to put in whole.
const WHOLE_STRETCH: Ticks = Ticks(5 * 60 * editor_core::time::TICKS_PER_SECOND);

fn seconds(o: &Value, key: &str) -> Option<f64> {
    o.get(key).and_then(Value::as_f64)
}

fn frames(secs: f64, t: &Timeline) -> Frames {
    Frames::from_seconds(secs, t.rate)
}

fn on_clock(t: &Timeline, frame: Frames) -> String {
    clock(Ticks::from_seconds(frame.seconds(t.rate)))
}

/// The clips, if each one plays. A fade on a clip that a cut switched off would say ok and change
/// nothing that is heard, so name the clips of the same footage that play next to it or in its place.
fn playing(t: &Timeline, clips: Vec<ClipId>) -> Res<Vec<ClipId>> {
    for id in &clips {
        let Some(clip) = t.clip(*id).filter(|c| !c.is_live()) else {
            continue;
        };
        let (from, to) = (clip.start, clip.end(t.rate));
        let instead: Vec<String> = t
            .main
            .iter()
            .filter(|c| c.is_live() && c.source == clip.source)
            .filter(|c| c.start <= to && c.end(t.rate) >= from)
            .map(|c| format!("c{}", c.id.0))
            .collect();
        let hint = match instead.as_slice() {
            [] => "t.clips() lists the clips that play.".to_string(),
            some => format!("It plays as {} now.", some.join(", ")),
        };
        return Err(refused(
            "clip_is_cut",
            format!("c{} was cut, so it does not play. {hint}", id.0),
        ));
    }
    Ok(clips)
}

fn clip_list(v: &Value) -> Res<Vec<ClipId>> {
    match v {
        Value::Array(list) => list.iter().map(clip_id).collect(),
        one => Ok(vec![clip_id(one)?]),
    }
}

fn motion(o: &Value, key: &str, t: &Timeline) -> Res<Motion> {
    let kind = match o.get(key).and_then(Value::as_str).unwrap_or("none") {
        "none" | "cut" => MotionKind::None,
        "fade" => MotionKind::Fade,
        "pop" => MotionKind::Pop,
        "left" | "slide_left" => MotionKind::SlideLeft,
        "right" | "slide_right" => MotionKind::SlideRight,
        "up" | "slide_up" => MotionKind::SlideUp,
        "down" | "slide_down" => MotionKind::SlideDown,
        "shake" => MotionKind::Shake,
        other => {
            return Err(bad(format!(
                "Unknown way in or out \"{other}\". Use none (or cut), fade, pop, left, right, up, down or shake."
            )));
        }
    };
    let length =
        seconds(o, &format!("{key}_for")).map_or(Frames(8), |s| frames(s, t).max(Frames(1)));
    Ok(Motion { kind, length })
}

fn ease(o: &Value) -> Res<Ease> {
    match o.get("ease").and_then(Value::as_str).unwrap_or("soft") {
        "soft" => Ok(Ease::Soft),
        "straight" => Ok(Ease::Straight),
        "overshoot" => Ok(Ease::Overshoot),
        other => Err(bad(format!(
            "Unknown ease \"{other}\". Use soft, straight or overshoot."
        ))),
    }
}

/// A piece shorter than this feels like a stutter, so a pause is kept rather than leave one.
const SHORTEST_PIECE: f64 = 2.0;
/// A moment longer than this whose end was given by words gets a warning: the end may be a later
/// "maybe" than the one meant.
const FARTHEST_END: f64 = 120.0;
/// `t.check()` lists what is heard only for an edit of this many pieces or fewer.
const MOST_PIECES_HEARD: usize = 12;
/// A trim that leaves less than this is refused.
const SHORTEST_TRIM: f64 = 0.5;
/// Words of a trim are looked for in the clip's footage and this many seconds each side of it.
const TRIM_REACH: f64 = 60.0;
/// A pause this long ends a thought, whatever the punctuation says.
const PAUSE: f64 = 1.5;
/// A sentence longer than this many words is not looked for further: the words have no full stops.
const MOST_SENTENCE_WORDS: usize = 25;

impl Session {
    pub fn timeline_call(&mut self, method: &str, tid: TimelineId, args: &[Value]) -> Res<Value> {
        let arg = |n: usize| args.get(n).unwrap_or(&Value::Null);
        match method {
            "add" => self.add(tid, media_id(arg(0))?, arg(1)),
            "cut" => self.cut(tid, arg(0), arg(1)),
            "shorten_pauses" => {
                let clips = if arg(0).is_null() {
                    Vec::new()
                } else {
                    clip_list(arg(0))?
                };
                let strength = strength_of(arg(1))?;
                // The pieces that come out of the cuts are new ids: the ones that were not there before.
                let before: Vec<ClipId> = self.timeline(tid)?.main.iter().map(|c| c.id).collect();
                let made = self.apply(Command::ShortenPauses {
                    timeline: tid,
                    clips,
                    strength,
                })?;
                let mut notes = made.notes.clone();
                notes.extend(self.keep_alternating(tid, &before)?);
                // What the rule says it did (how many, how long, what it kept) goes to Claude with the answer.
                Ok(
                    json!({ "notes": notes, "new_clips": made.clips.iter().map(|c| format!("c{}", c.0)).collect::<Vec<_>>() }),
                )
            }
            "bring_back" => {
                let clips = clip_list(arg(0))?;
                self.apply(Command::BringBack { clips })?;
                Ok(json!("brought back"))
            }
            "remove" => self.remove(tid, arg(0), arg(1)),
            "hide_jumps" => self.reframe(
                tid,
                &Value::Null,
                &json!({ "scale": 1.25, "alternate": true }),
            ),
            "story" => self.story(tid, arg(0)),
            "character" => self.character_put(tid, arg(0)),
            "prop" => self.prop_put(tid, arg(0)),
            // t.animate(id, {property, keys}) is an animation over time; t.animate(id, {moves, face, says}) the rest.
            "animate" if arg(1).get("property").is_some() => self.animate_property(tid, arg(0), arg(1)),
            "animate" => self.animate(tid, arg(0), arg(1)),
            "push" => self.push(tid, arg(0), arg(1)),
            "animations" => self.animations_text(tid, arg(0)),
            "move" => self.move_clips(arg(0), arg(1)),
            "trim" => self.trim(arg(0), arg(1)),
            "crop" => self.crop(tid, arg(0), arg(1), arg(2)),
            // t.split({...}) makes a split screen, t.split("i40", {...}) changes one, t.split("c3", 12.5) splits a clip.
            "split" if arg(0).is_object() => self.split_screen(tid, arg(0)),
            "split" if arg(0).as_str().is_some_and(|s| s.starts_with('i')) => {
                self.change_split(tid, arg(0), arg(1))
            }
            "split" => {
                let (clip, at) = (clip_id(arg(0))?, ticks(arg(1))?);
                let made = self.apply(Command::Split { clip, at })?;
                Ok(
                    json!({ "clips": made.clips.iter().map(|c| format!("c{}", c.0)).collect::<Vec<_>>() }),
                )
            }
            "freeze" => {
                let t = self.timeline(tid)?;
                let (clip, at) = (clip_id(arg(0))?, ticks(arg(1))?);
                let length = frames(seconds(arg(2), "for").unwrap_or(1.0), &t).max(Frames(1));
                let made = self.apply(Command::Freeze { clip, at, length })?;
                Ok(json!({ "freeze": made.clips.first().map(|c| format!("c{}", c.0)) }))
            }
            "speed" => {
                // Refused here: the edit would otherwise quietly use 25% and grow four times.
                let speed = speed_percent(arg(1))?;
                self.change_clips(arg(0), |c, _| c.speed_percent = Some(speed), arg(1))
            }
            "volume" => self.change_clips(
                arg(0),
                |c, v| c.volume = Some(percent(v, false).min(200) as u16),
                arg(1),
            ),
            "sound_early" => {
                let t = self.timeline(tid)?;
                let early = frames(arg(1).as_f64().unwrap_or(0.2), &t);
                self.change_clips(
                    arg(0),
                    move |c, _| c.sound_early = Some(early),
                    &Value::Null,
                )
            }
            "fade" => self.fade(tid, arg(0), arg(1)),
            "reframe" => self.reframe(tid, arg(0), arg(1)),
            "zoom" => self.zoom(tid, arg(0)),
            "flash" => self.simple_effect(tid, arg(0), "flash"),
            "shake" => self.simple_effect(tid, arg(0), "shake"),
            "black" => self.simple_effect(tid, arg(0), "black"),
            "grey" => self.simple_effect(tid, arg(0), "grey"),
            "cover" => self.cover(tid, arg(0)),
            "text" => self.text(tid, arg(0), arg(1)),
            "sound" => self.sound(tid, arg(0), arg(1), false),
            "music" => self.sound(tid, arg(0), arg(1), true),
            "place" => self.place(tid, media_id(arg(0))?, arg(1)),
            "captions" | "settings" => {
                self.change_timeline(tid, arg(0))?;
                let t = self.timeline(tid)?;
                let covered = t.items.iter().any(|i| matches!(i.what, What::Cover { .. }));
                // The detector of burnt-in captions can miss them, so say it once when ours are put on.
                if method == "captions" && t.captions.on && !covered {
                    return Ok(json!(
                        "ok. Many streams print their own captions near the bottom, and ours would be drawn over them. Look at a frame with look(). If they are there, hide them with t.cover({at:0, for:<length of the edit>, box:[0,0.72,1,1]}) first."
                    ));
                }
                Ok(json!("ok"))
            }
            "hide_words" => self.hide_words(tid, arg(0), arg(1)),
            "check" => self.check(tid, arg(0)),
            "export" => {
                let t = self.timeline(tid)?;
                let name = arg(0)
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(&t.name)
                    .to_string();
                let upscale = arg(0).get("upscale").and_then(Value::as_bool) == Some(true);
                let (size, note) = export_size(
                    arg(0).get("size").and_then(Value::as_str),
                    upscale,
                    self.source_short_side(&t),
                )?;
                self.post.push(Post::Export {
                    timeline: tid,
                    name,
                    size,
                    upscale,
                });
                let mut said = String::from(
                    "The video is made after this script is saved. The answer names the job.",
                );
                if let Some(note) = note {
                    said.push(' ');
                    said.push_str(&note);
                }
                if !self.by.person_asked {
                    said.push_str(" Reminder: export only when the person asked for it in this chat; person_asked(true) at the top of the script says they did.");
                }
                Ok(json!(said))
            }
            "slices" | "keep" | "drop" | "good" | "open_again" | "order" | "show" | "look" => {
                self.slice_call(method, tid, args)
            }
            "stretch" | "done" => self.reel_call(method, tid, args),
            "clips" => self.clips_text(tid),
            "items" => self.items_text(tid),
            "rename" => {
                self.apply(Command::RenameTimeline {
                    timeline: tid,
                    name: arg(0).as_str().unwrap_or("").into(),
                })?;
                Ok(json!("ok"))
            }
            other => Err(refused(
                "no_such_command",
                format!("t.{other} does not exist. Use search to find the right one."),
            )),
        }
    }

    // ---- Finding places on the edit ----

    /// Every place a phrase is said in the clips that show on the edit, in playing order.
    fn found_on_edit(
        &mut self,
        t: &Timeline,
        layout: &Layout,
        phrase: &str,
        only: Option<ClipId>,
    ) -> Res<Vec<Spot>> {
        let wanted: Vec<String> = phrase
            .split_whitespace()
            .map(editor_core::words::plain)
            .filter(|w| !w.is_empty())
            .collect();
        if wanted.is_empty() {
            return Err(bad("Give some words to look for."));
        }
        let mut found = Vec::new();
        for placed in &layout.clips {
            let clip = &t.main[placed.index];
            let Source::Media(m) = clip.source else {
                continue;
            };
            if only.is_some_and(|c| c != placed.id) {
                continue;
            }
            let words = self.all_words(m)?;
            let (a, b) = (
                words.partition_point(|w| w.start < clip.start),
                words.partition_point(|w| w.start < clip.end(t.rate)),
            );
            for group in words[a..b].windows(wanted.len()) {
                if group
                    .iter()
                    .zip(&wanted)
                    .all(|(w, want)| editor_core::words::plain(&w.text) == *want)
                {
                    let frame =
                        placed.from + clip.offset_of(group[0].start, t.rate).max(Frames::ZERO);
                    let (first, last) = (&group[0], &group[group.len() - 1]);
                    found.push(Spot {
                        clip: clip.id,
                        at: first.start,
                        end: last.end,
                        frame,
                        first_key: first.key,
                        last_key: last.key,
                    });
                }
            }
        }
        Ok(found)
    }

    /// `v` is a time on the edit, words said on it, or `{clip, at}` in the footage of a clip.
    /// `after`: words are looked for from there on, for `until`.
    pub fn when(
        &mut self,
        tid: TimelineId,
        v: &Value,
        pick: &Pick,
        after: Option<Frames>,
    ) -> Res<Spot> {
        let t = self.timeline(tid)?;
        // Only the footage matters here, and laying out every label each time made long scripts slow.
        let layout = lay_out_main(&t);
        let by_time = |frame: Frames| -> Res<Spot> {
            let (clip, at) = layout.footage_at(&t, frame).ok_or_else(|| {
                refused(
                    "nothing_there",
                    format!(
                        "There is no footage at {} on this edit, which is {} long.",
                        on_clock(&t, frame),
                        on_clock(&t, layout.main_length)
                    ),
                )
            })?;
            Ok(Spot {
                clip,
                at,
                end: at,
                frame,
                first_key: Default::default(),
                last_key: Default::default(),
            })
        };
        match v {
            Value::Number(_) => by_time(frames(ticks(v)?.seconds(), &t)),
            Value::String(text) if looks_like_time(text) => {
                by_time(frames(ticks(v)?.seconds(), &t))
            }
            Value::String(phrase) => {
                let mut hits = self.found_on_edit(&t, &layout, phrase, pick.in_clip)?;
                if let Some(from) = after {
                    hits.retain(|h| h.frame >= from);
                    hits.truncate(1);
                }
                if let Some(near) = pick.near {
                    hits.sort_by_key(|h| (h.frame.seconds(t.rate) - near).abs() as i64);
                    hits.truncate(1);
                }
                if hits.is_empty() {
                    return Err(refused(
                        "words_not_found",
                        format!(
                            "\"{phrase}\" is not said in this edit{}. Check with find().",
                            if after.is_some() {
                                " after that point"
                            } else {
                                ""
                            }
                        ),
                    ));
                }
                if let Some(n) = pick.which {
                    return hits.get(n.saturating_sub(1)).copied().ok_or_else(|| {
                        refused(
                            "words_not_found",
                            format!("\"{phrase}\" is said only {} times.", hits.len()),
                        )
                    });
                }
                if hits.len() > 1 {
                    let places: Vec<String> = hits
                        .iter()
                        .take(5)
                        .map(|h| format!("{:.1}s", h.frame.seconds(t.rate)))
                        .collect();
                    // The clip being worked on is the clue: the phrase is most likely said there.
                    if let Some(p) = self.working.and_then(|c| layout.clip(c)) {
                        let (a, b) = (p.from.seconds(t.rate), p.to.seconds(t.rate));
                        let far = |h: &Spot| {
                            let s = h.frame.seconds(t.rate);
                            (if s < a { a - s } else if s > b { s - b } else { 0.0 } * 1000.0) as i64
                        };
                        let mut hits = hits;
                        hits.sort_by_key(far);
                        self.log.push(format!(
                            "\"{phrase}\" is said at {}: used {:.1}s, the nearest to c{}. For another add which:2 or near.",
                            places.join(", "),
                            hits[0].frame.seconds(t.rate),
                            p.id.0
                        ));
                        return Ok(hits[0]);
                    }
                    return Err(refused(
                        "words_found_twice",
                        format!(
                            "\"{phrase}\" is said at {}. Add near: seconds on this edit, or which: 1.",
                            places.join(", ")
                        ),
                    ));
                }
                Ok(hits[0])
            }
            Value::Object(o) if o.contains_key("clip") => {
                let clip = clip_id(&o["clip"])?;
                let c = t.clip(clip).ok_or_else(|| {
                    refused("no_such_clip", format!("There is no clip c{}.", clip.0))
                })?;
                let at = match (o.get("at"), o.get("offset")) {
                    (Some(at), _) => ticks(at)?,
                    (None, Some(offset)) => {
                        c.footage_at(frames(offset.as_f64().unwrap_or(0.0), &t), t.rate)
                    }
                    _ => {
                        return Err(bad(
                            "{clip, at: seconds in the footage} or {clip, offset: seconds into the clip}.",
                        ));
                    }
                };
                let frame = layout.frame_of(&t, clip, at).unwrap_or_default();
                Ok(Spot {
                    clip,
                    at,
                    end: at,
                    frame,
                    first_key: Default::default(),
                    last_key: Default::default(),
                })
            }
            Value::Object(o) if o.contains_key("words") => {
                let words = o["words"].clone();
                self.when(
                    tid,
                    &words,
                    &Pick {
                        which: o.get("which").and_then(Value::as_u64).map(|n| n as usize),
                        ..Pick {
                            which: None,
                            near: pick.near,
                            in_clip: pick.in_clip,
                        }
                    },
                    after,
                )
            }
            _ => Err(bad(
                "Say when: words said, seconds on the edit, or {clip: \"c3\", at: seconds}.",
            )),
        }
    }

    /// Where something starts, and how long it lasts: `at`, then `for` seconds or `until`.
    fn timing(&mut self, tid: TimelineId, o: &Value, default_for: f64) -> Res<(Spot, End)> {
        let t = self.timeline(tid)?;
        let p = pick(o)?;
        let at = o
            .get("at")
            .ok_or_else(|| bad("Say when with at: words said, or seconds on the edit."))?;
        let spot = self.when(tid, at, &p, None)?;
        let end = match o.get("until") {
            Some(until) => {
                let to = self.when(
                    tid,
                    until,
                    &Pick {
                        which: None,
                        ..Pick {
                            which: None,
                            near: None,
                            in_clip: p.in_clip,
                        }
                    },
                    Some(spot.frame + Frames(1)),
                )?;
                // Words: until the end of the last word. Seconds: exactly there.
                let anchor = if matches!(until, Value::String(s) if !looks_like_time(s)) {
                    Anchor::Moment {
                        clip: to.clip,
                        at: to.end,
                    }
                } else {
                    to.anchor()
                };
                End::At(anchor)
            }
            None => End::After(frames(seconds(o, "for").unwrap_or(default_for), &t).max(Frames(1))),
        };
        Ok((spot, end))
    }

    fn put_item(
        &mut self,
        tid: TimelineId,
        lane: LaneKind,
        what: What,
        start: Anchor,
        end: End,
    ) -> Res<ItemId> {
        self.put_item_in(tid, lane, what, start, end, None)
    }

    /// The same, standing inside a cell of a split.
    fn put_item_in(
        &mut self,
        tid: TimelineId,
        lane: LaneKind,
        what: What,
        start: Anchor,
        end: End,
        inside: Option<(ItemId, u8)>,
    ) -> Res<ItemId> {
        let item = Item {
            id: ItemId(0),
            lane,
            row: 0,
            start,
            end,
            what,
            by_hand: Vec::new(),
            inside,
        };
        let made = self.apply(Command::AddItem {
            timeline: tid,
            item,
        })?;
        let id = *made
            .items
            .first()
            .ok_or_else(|| refused("not_made", "It was not added."))?;
        self.stop_at_the_end(tid, id)?;
        let t = self.timeline(tid)?;
        self.seconds_changed += t.item(id).map_or(0.0, |i| item_seconds(&t, i));
        Ok(id)
    }

    /// A picture, label or cover that runs past the last clip would make the edit longer with nothing in it.
    /// It is cut at the end of the footage, and Claude is told.
    fn stop_at_the_end(&mut self, tid: TimelineId, id: ItemId) -> Res<()> {
        let t = self.timeline(tid)?;
        // Laying out the edit costs time, and a label of a few seconds that sticks out a little is for
        // t.check() to say. A long cover or picture is the one that makes the edit much longer.
        let long = t.items.last().is_some_and(|i| {
            i.id == id
                && match i.end {
                    End::After(n) => n.seconds(t.rate) >= LONG_ITEM,
                    End::At(_) => true,
                }
        });
        if !long {
            return Ok(());
        }
        let layout = lay_out(&t);
        let Some(placed) = layout.items.iter().find(|p| p.id == id) else {
            return Ok(());
        };
        let Some(item) = t.item(id) else {
            return Ok(());
        };
        if layout.main_length == Frames::ZERO
            || placed.to <= layout.main_length
            || placed.from >= layout.main_length
            || item.lane == LaneKind::Music
        {
            return Ok(());
        }
        let over = (placed.to - layout.main_length).seconds(t.rate);
        let mut shorter = item.clone();
        shorter.end = End::After((layout.main_length - placed.from).max(Frames(1)));
        self.apply(Command::ChangeItem { item: shorter })?;
        self.log.push(format!(
            "i{} would have run {over:.1}s past the end of the video, so it stops with the video.",
            id.0
        ));
        Ok(())
    }

    // ---- Moments on Main ----

    fn add(&mut self, tid: TimelineId, m: editor_core::MediaId, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let media = self.media(m)?.clone();
        let before = t.main.len();
        let mut notes: Vec<String> = Vec::new();
        // Into a slice: with no from and to, the moment is where the slice says it is.
        let slice = match o.get("slice") {
            Some(v) => Some(self.slice_for_add(&t, m, v, o.get("from").is_some())?),
            None => None,
        };
        let own_span = match (&slice, o.get("from"), o.get("to")) {
            (Some(s), None, None) => s.source.map(|(_, span)| span),
            _ => None,
        };
        // A whole stretch of raw footage is read and chosen from, never put in as it is.
        if let (Some(s), Some(span)) = (&slice, own_span)
            && span.length() > WHOLE_STRETCH
        {
            return Err(bad(format!(
                "{} is {} long: read it with words(), then t.add(m, {{from, to, slice:\"s{}\"}}) for each moment you keep. Nothing was added.",
                crate::slices::named(s),
                clock(span.length()),
                s.id.0
            )));
        }
        // The slice's own moment again would play its lines twice.
        if let (Some(s), Some(_)) = (&slice, own_span)
            && t.main.iter().any(|c| c.slice == Some(s.id) && c.is_live())
        {
            return Err(refused(
                "slice_has_footage",
                format!(
                    "{} already has its footage. To start it again, t.remove its clips first; to add more, give from and to. Nothing was added.",
                    crate::slices::named(s)
                ),
            ));
        }
        let span = match media.kind {
            editor_core::MediaKind::Video { length, .. } => match own_span {
                Some(span) => Span {
                    from: span.from.max(Ticks::ZERO),
                    to: span.to.min(length),
                },
                None => {
                    let (span, said) = self.moment_noted(m, length, o, Some(tid))?;
                    notes.extend(said);
                    span
                }
            },
            editor_core::MediaKind::Image { .. } | editor_core::MediaKind::Loop { .. } => Span {
                from: Ticks::ZERO,
                to: Ticks::from_seconds(seconds(o, "for").unwrap_or(3.0)),
            },
            editor_core::MediaKind::Sound { .. } => {
                return Err(refused(
                    "wrong_lane",
                    format!("{} is a sound. Use t.sound or t.music.", media.name),
                ));
            }
        };
        let at = self.place_for(&t, m, span, o)?;
        let made = self.apply(Command::Insert {
            timeline: tid,
            pieces: vec![NewPiece {
                source: Source::Media(m),
                span,
            }],
            at,
            slice: slice.as_ref().map(|s| s.id),
        })?;
        // Core's Insert makes an idea or kept slice a draft by itself.
        let first = *made
            .clips
            .first()
            .ok_or_else(|| refused("not_made", "Nothing was added."))?;
        self.working = Some(first);
        let mut warn = self.start_end_warnings(m, span)?;
        // A common word for the end is found again minutes later when the one meant is written another way.
        let to_by_words = matches!(o.get("to"), Some(Value::String(to)) if !looks_like_time(to));
        if to_by_words && own_span.is_none() && span.length().seconds() > FARTHEST_END {
            warn.push(format!(
                "is {} long: \"{}\" is first said after the start at {}. If you meant an earlier end, t.remove this clip and add it again with to as a time.",
                clock(span.length()),
                o.get("to").and_then(Value::as_str).unwrap_or_default(),
                clock(span.to)
            ));
        }
        if let Some(speech) = self.speech(m) {
            let (start_loud, end_loud) = loud_edges(&speech, span);
            if start_loud {
                warn.push(format!(
                    "opens at {} where the sound is going on, with no pause: the end of the line before may be heard. Check with words(m, ...), or start at a pause.",
                    clock(span.from)
                ));
            }
            if end_loud {
                warn.push(format!(
                    "ends at {} where the sound is going on, with no pause: a word or the next line may be cut. Check with words(m, ...), or end at a pause.",
                    clock(span.to)
                ));
            }
        }
        if self.is_missing(m) {
            warn.push(format!(
                "{} is MISSING or changed since it was added: this clip cannot be shown or exported until the person finds the file again in the editor.",
                media.name
            ));
        }
        // Leave out words.
        let mut left_out = Vec::new();
        for what in o
            .get("leave_out")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            left_out.push(self.span_of_words(m, what, span)?);
        }
        if !left_out.is_empty() {
            let words = self.all_words(m)?;
            for cut in join_left_out(left_out, span, &words) {
                self.cut_in_file(tid, m, cut, "left out")?;
            }
        }
        // Shorten the pauses with the rule the window uses, on the pieces made here.
        if let Some(how) = o.get("pauses") {
            let strength = strength_of(how)?;
            let t = self.timeline(tid)?;
            let clips = self.live_pieces(&t, first, before);
            self.apply(Command::ShortenPauses {
                timeline: tid,
                clips,
                strength,
            })?;
        }
        let t = self.timeline(tid)?;
        let pieces: Vec<&Clip> = t
            .main
            .iter()
            .filter(|c| self.piece_ids(&t, first, before).contains(&c.id) && c.is_live())
            .collect();
        let layout = lay_out(&t);
        let length: f64 = pieces.iter().map(|c| c.length.seconds(t.rate)).sum();
        self.seconds_changed += length;
        for p in &pieces {
            if p.length.seconds(t.rate) < SHORTEST_PIECE && pieces.len() > 1 {
                warn.push(format!("c{} is only {:.1}s: a short piece feels choppy. Leave the pause in, or use a longer moment.", p.id.0, p.length.seconds(t.rate)));
            }
        }
        let start_frame = pieces
            .first()
            .and_then(|p| layout.clip(p.id))
            .map_or(Frames::ZERO, |p| p.from);
        let heard = self.heard_in(m, span).unwrap_or_default();
        let mut out = json!({
            "clips": pieces.iter().map(|c| format!("c{}", c.id.0)).collect::<Vec<_>>(),
            "at": on_clock(&t, start_frame),
            "length": format!("{length:.1}s"),
            "heard": heard,
        });
        if let Some(s) = &slice {
            out["slice"] = json!(format!("s{}", s.id.0));
        }
        if !notes.is_empty() {
            out["notes"] = json!(notes);
        }
        if !warn.is_empty() {
            out["warn"] = json!(warn);
        }
        Ok(out)
    }

    /// Where `t.add` puts the moment: after a clip, before one, first, in the order of the recording, or last.
    fn place_for(
        &self,
        t: &Timeline,
        m: editor_core::MediaId,
        span: Span,
        o: &Value,
    ) -> Res<InsertAt> {
        let before_clip = |c: ClipId| -> Res<InsertAt> {
            let at = t
                .main
                .iter()
                .position(|x| x.id == c)
                .ok_or_else(|| refused("no_such_clip", format!("There is no clip c{}.", c.0)))?;
            Ok(match at.checked_sub(1) {
                Some(i) => InsertAt::After(t.main[i].id),
                None => InsertAt::Start,
            })
        };
        if let Some(c) = o.get("after") {
            return Ok(InsertAt::After(clip_id(c)?));
        }
        if let Some(c) = o.get("before") {
            return before_clip(clip_id(c)?);
        }
        if o.get("first").and_then(Value::as_bool) == Some(true) {
            return Ok(InsertAt::Start);
        }
        match o.get("order").and_then(Value::as_str) {
            None => Ok(InsertAt::End),
            Some("recording") => {
                // Among the clips of this file: after the last one that starts before this moment.
                let same = |c: &&Clip| c.is_live() && c.media() == Some(m);
                if let Some(prev) = t.main.iter().filter(same).rfind(|c| c.start <= span.from) {
                    Ok(InsertAt::After(prev.id))
                } else if let Some(next) = t.main.iter().find(same) {
                    before_clip(next.id)
                } else {
                    Ok(InsertAt::End)
                }
            }
            Some(other) => Err(bad(format!(
                "order:\"{other}\" is not known. Use order:\"recording\" to put the moment where its time in the recording belongs."
            ))),
        }
    }

    /// The smaller side of the picture of the footage that most of the edit shows, in pixels.
    fn source_short_side(&self, t: &Timeline) -> Option<u32> {
        let mut used: Vec<(editor_core::MediaId, f64)> = Vec::new();
        for c in t.main.iter().filter(|c| c.is_live()) {
            if let Some(m) = c.media() {
                let s = c.length.seconds(t.rate);
                match used.iter_mut().find(|u| u.0 == m) {
                    Some(u) => u.1 += s,
                    None => used.push((m, s)),
                }
            }
        }
        let (best, _) = used.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
        match self.draft.project.media(best)?.kind {
            editor_core::MediaKind::Video { width, height, .. } => Some(width.min(height)),
            _ => None,
        }
    }

    /// `t.story({...})` writes the plan (core's `SetStory`), `t.story()` reads it back.
    fn story(&mut self, tid: TimelineId, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        if o.is_null() {
            return Ok(match &t.story {
                Some(story) => json!(crate::story::story_text(story, t.rate)),
                None => json!(
                    "No plan yet. t.story({premise, goal, ending, length:\"20:00\", acts:[{name, from, to, change, beats:[[\"2:10\", \"what happens\", \"turn\"]]}], threads:[]}) writes it. guide(\"story\") says how."
                ),
            });
        }
        if let Some(length) = o.get("length").filter(|v| !v.is_null()) {
            let wanted = ticks(length)?;
            let longest = self
                .draft
                .project
                .media
                .iter()
                .filter_map(|m| m.kind.length())
                .max()
                .unwrap_or(Ticks::ZERO);
            if wanted.seconds() > 7200.0 {
                return Err(bad("The video may never be over 2 hours: length is the length of the video you will make."));
            }
            if longest > Ticks::ZERO && wanted >= longest {
                return Err(bad("The video must be shorter than the recording: length is the length of the video you will make."));
            }
        }
        // The acts are in the longest video unless they say another.
        let default_media = self
            .draft
            .project
            .media
            .iter()
            .filter_map(|m| m.kind.length().map(|l| (l, m.id)))
            .max()
            .map(|(_, id)| id);
        let story = crate::story::story_from(o, default_media, t.rate)?;
        let said = crate::story::story_text(&story, t.rate);
        let after = crate::story::after_plan(&story);
        self.apply(Command::SetStory { timeline: tid, story: Some(story) })?;
        Ok(json!(format!("{said}\n{after}")))
    }

    /// The slice that `t.add(m, {slice})` puts footage in. A dropped one must be kept again first.
    fn slice_for_add(
        &self,
        t: &Timeline,
        m: editor_core::MediaId,
        v: &Value,
        has_span: bool,
    ) -> Res<editor_core::Slice> {
        let id = crate::slices::slice_id(v)?;
        let s = t.slice(id).ok_or_else(|| {
            refused(
                "no_such_slice",
                format!(
                    "There is no slice s{} in {}. t.slices() lists them.",
                    id.0, t.name
                ),
            )
        })?;
        if s.state == editor_core::SliceState::Dropped {
            return Err(refused(
                "slice_dropped",
                format!(
                    "{} is dropped. t.keep(\"s{}\") first, if the person wants it.",
                    crate::slices::named(s),
                    id.0
                ),
            ));
        }
        if let Some((source, _)) = s.source
            && source != m
            && !has_span
        {
            return Err(bad(format!(
                "{} comes from m{}, not m{}. Use m{}, or give from and to.",
                crate::slices::named(s),
                source.0,
                m.0,
                source.0
            )));
        }
        Ok(s.clone())
    }

    /// Every clip that `add` made, switched off or not: from the first one, as many as the edit has grown by.
    fn piece_ids(&self, t: &Timeline, first: ClipId, before: usize) -> Vec<ClipId> {
        let from = t.main.iter().position(|c| c.id == first).unwrap_or(0);
        let count = t.main.len().saturating_sub(before);
        t.main[from..(from + count).min(t.main.len())]
            .iter()
            .map(|c| c.id)
            .collect()
    }

    fn live_pieces(&self, t: &Timeline, first: ClipId, before: usize) -> Vec<ClipId> {
        let all = self.piece_ids(t, first, before);
        t.main
            .iter()
            .filter(|c| c.is_live() && all.contains(&c.id))
            .map(|c| c.id)
            .collect()
    }

    /// The stretch of the file for `add`: words or times for `from` and `to`, moved to word edges.
    pub(crate) fn moment(
        &mut self,
        m: editor_core::MediaId,
        length: Ticks,
        o: &Value,
    ) -> Res<Span> {
        Ok(self.moment_noted(m, length, o, None)?.0)
    }

    /// A time in the file that a phrase said twice is taken nearest to: the slice's own place, or the clip
    /// of this file that was added last.
    fn clue_in_file(
        &self,
        tid: Option<TimelineId>,
        m: editor_core::MediaId,
        o: &Value,
    ) -> Option<(Ticks, Ticks, bool)> {
        let t = self.draft.project.timeline(tid?)?;
        if let Some(v) = o.get("slice")
            && let Ok(id) = crate::slices::slice_id(v)
            && let Some((source, span)) = t.slice(id).and_then(|s| s.source)
            && source == m
        {
            return Some((span.from, span.to, true));
        }
        let clip = self
            .working
            .and_then(|c| t.clip(c))
            .filter(|c| c.media() == Some(m))
            .or_else(|| t.main.iter().rev().find(|c| c.is_live() && c.media() == Some(m)))?;
        Some((clip.start, clip.end(t.rate), false))
    }

    /// The same as `moment`, with what was moved or chosen for the script, said in words.
    pub(crate) fn moment_noted(
        &mut self,
        m: editor_core::MediaId,
        length: Ticks,
        o: &Value,
        tid: Option<TimelineId>,
    ) -> Res<(Span, Vec<String>)> {
        let mut notes: Vec<String> = Vec::new();
        let exact = o.get("exact").and_then(Value::as_bool) == Some(true);
        let (from, to) = (o.get("from"), o.get("to"));
        let (Some(from), Some(to)) = (from, to) else {
            return Err(bad(
                "t.add(m, {from, to}): say where the moment starts and ends, by the words said or by time.",
            ));
        };
        let near = o.get("near").map(ticks).transpose()?;
        let by_words = |v: &Value| matches!(v, Value::String(s) if !looks_like_time(s));
        // With near, only the 10 minutes around it are made.
        match near {
            Some(n) => self.need_words(
                m,
                (n - Ticks::from_seconds(300.0)).max(Ticks::ZERO),
                (n + Ticks::from_seconds(300.0)).min(length),
            )?,
            // Words are not made for the whole file here: the ones that exist are used, and Claude is told
            // which stretches have none.
            None if by_words(from) || by_words(to) => {
                let note = self.words_note(m);
                if !note.is_empty() {
                    self.log.push(note);
                }
            }
            None => {}
        }
        let words = self.all_words(m)?;
        // The start: where the first word is heard, and the quiet place before it where the cut goes.
        let (heard_from, start) = if by_words(from) {
            let phrase = from.as_str().unwrap_or("");
            let mut hits = self.find_hits(m, phrase)?;
            if hits.is_empty() {
                return Err(refused(
                    "words_not_found",
                    format!("\"{phrase}\" is not said in this file. Check with find(m, ...)."),
                ));
            }
            if let Some(n) = near {
                hits.sort_by_key(|h| (h.from.0 - n.0).abs());
            } else if hits.len() > 1 && o.get("which").is_none() {
                let places: Vec<String> = hits.iter().take(5).map(|h| clock(h.from)).collect();
                // The clip being worked on, or the slice, says which one is meant.
                let Some((a, b, in_slice)) = self.clue_in_file(tid, m, o) else {
                    return Err(refused(
                        "words_found_twice",
                        format!(
                            "\"{phrase}\" is said at {}. Add near: \"{}\".",
                            places.join(", "),
                            places[0]
                        ),
                    ));
                };
                // Moments already in the edit are not added again: look outside the clip last worked on.
                let outside = |h: &Hit| h.to <= a || h.from >= b;
                if !in_slice && hits.iter().any(outside) {
                    hits.retain(outside);
                }
                hits.sort_by_key(|h| {
                    if h.from < a {
                        (a - h.from).0
                    } else if h.from > b {
                        (h.from - b).0
                    } else {
                        0
                    }
                });
                notes.push(format!(
                    "\"{phrase}\" is said at {}: used {}, the nearest to what you are working on. For another add which:2 or near.",
                    places.join(", "),
                    clock(hits[0].from)
                ));
            }
            let pick = o
                .get("which")
                .and_then(Value::as_u64)
                .map_or(0, |n| n.saturating_sub(1) as usize);
            let hit = hits
                .get(pick)
                .ok_or_else(|| bad("which is more than the times it is said."))?;
            (hit.from, self.cut_start(m, Some(hit.first), hit.from))
        } else {
            let t = ticks(from)?;
            // Never start inside a word, and not in the middle of a sentence: back to where it begins.
            let word = if exact {
                words.iter().find(|w| w.start <= t && t < w.end)
            } else {
                sentence_start(&words, t)
                    .map(|i| &words[i])
                    .or_else(|| words.iter().find(|w| w.start <= t && t < w.end))
            };
            let start = self.cut_start(m, word.map(|w| w.key), t);
            if !exact && (t - start).seconds() > 0.3 {
                notes.push(format!(
                    "from moved to {}, start of sentence. {{exact:true}} keeps the time.",
                    precise(start)
                ));
            }
            (word.map_or(t, |w| w.start), start)
        };
        let end = if by_words(to) {
            let phrase = to.as_str().unwrap_or("");
            let hits = self.find_hits(m, phrase)?;
            let hit = hits.iter().find(|h| h.from >= heard_from).ok_or_else(|| {
                refused(
                    "words_not_found",
                    format!("\"{phrase}\" is not said after the start. Check with find(m, ...)."),
                )
            })?;
            self.cut_end(m, Some(hit.last), hit.to)
        } else {
            let t = ticks(to)?;
            let word = if exact {
                words.iter().find(|w| w.start < t && t <= w.end)
            } else {
                sentence_end(&words, t)
                    .map(|i| &words[i])
                    .or_else(|| words.iter().find(|w| w.start < t && t <= w.end))
            };
            let end = self.cut_end(m, word.map(|w| w.key), t);
            if !exact && (end - t).seconds() > 0.3 {
                notes.push(format!(
                    "to moved to {}, end of sentence. {{exact:true}} keeps the time.",
                    precise(end)
                ));
            }
            end
        };
        let (start, end) = (start.max(Ticks::ZERO), end.min(length));
        if end <= start {
            return Err(bad("The moment ends before it starts."));
        }
        Ok((
            Span {
                from: start,
                to: end,
            },
            notes,
        ))
    }

    /// Where a piece that starts at a word begins: the quiet place before it, found in the sound by core.
    /// Without a word (a time between words), the time itself.
    fn cut_start(
        &self,
        m: editor_core::MediaId,
        key: Option<editor_core::WordKey>,
        otherwise: Ticks,
    ) -> Ticks {
        let Some(speech) = self.speech(m) else {
            return otherwise;
        };
        match key.and_then(|k| editor_core::words::word_index(&speech, k)) {
            Some(i) => editor_core::words::cut_before(&speech, i),
            None => otherwise,
        }
    }

    fn cut_end(
        &self,
        m: editor_core::MediaId,
        key: Option<editor_core::WordKey>,
        otherwise: Ticks,
    ) -> Ticks {
        let Some(speech) = self.speech(m) else {
            return otherwise;
        };
        match key.and_then(|k| editor_core::words::word_index(&speech, k)) {
            Some(i) => tighten_end(&speech, i, editor_core::words::cut_after(&speech, i)),
            None => otherwise,
        }
    }

    /// "Starts in the middle of a sentence", when a person would hear it as a cut.
    pub(crate) fn start_end_warnings(
        &mut self,
        m: editor_core::MediaId,
        span: Span,
    ) -> Res<Vec<String>> {
        let words = self.all_words(m)?;
        let mut warn = Vec::new();
        let inside: Vec<&ShownWord> = words
            .iter()
            .filter(|w| w.start >= span.from && w.end <= span.to)
            .collect();
        let before = words.iter().rev().find(|w| w.end <= span.from);
        if let (Some(first), Some(before)) = (inside.first(), before) {
            let capital = first
                .text
                .chars()
                .find(|c| c.is_alphabetic())
                .is_some_and(char::is_uppercase);
            if !ends_sentence(&before.text) && !capital {
                warn.push(format!("starts in the middle of a sentence, at \"{}\". Start at the sentence before, or accept it.", first.text));
            }
        }
        if let Some(last) = inside.last().filter(|w| !ends_sentence(&w.text)) {
            warn.push(format!("ends in the middle of a sentence, after \"{}\". Let the sentence finish, or end on a joke.", last.text));
        }
        Ok(warn)
    }

    fn heard_in(&mut self, m: editor_core::MediaId, span: Span) -> Res<String> {
        let words = self.all_words(m)?;
        let part: Vec<&str> = words
            .iter()
            .filter(|w| w.start >= span.from && w.end <= span.to)
            .map(|w| w.text.as_str())
            .collect();
        Ok(if part.len() <= 16 {
            part.join(" ")
        } else {
            format!(
                "{} ... {}",
                part[..8].join(" "),
                part[part.len() - 8..].join(" ")
            )
        })
    }

    /// Words, or `{from, to}` words, found inside a stretch of a file, as the stretch to cut out. The
    /// edges are core's: quiet places in the sound, never inside a word.
    fn span_of_words(&mut self, m: editor_core::MediaId, what: &Value, inside: Span) -> Res<Span> {
        let find = |s: &mut Self, phrase: &str| -> Res<Hit> {
            let hits = s.find_hits(m, phrase)?;
            hits.into_iter()
                .find(|h| h.from >= inside.from && h.to <= inside.to)
                .ok_or_else(|| {
                    refused(
                        "words_not_found",
                        format!("\"{phrase}\" is not said inside this moment."),
                    )
                })
        };
        let (first, last) = match what {
            Value::String(phrase) => {
                let hit = find(self, phrase)?;
                (hit.first, hit.last)
            }
            Value::Object(o) => {
                let first = find(self, o.get("from").and_then(Value::as_str).unwrap_or(""))?;
                let last = self.find_hits(m, o.get("to").and_then(Value::as_str).unwrap_or(""))?;
                let last = last
                    .into_iter()
                    .find(|h| h.from >= first.from)
                    .ok_or_else(|| bad("The end of leave_out is not said after its start."))?;
                (first.first, last.last)
            }
            _ => return Err(bad("leave_out takes words, or {from: words, to: words}.")),
        };
        let speech = self
            .speech(m)
            .ok_or_else(|| refused("words_not_ready", "No words are made for this file yet. Ask for a stretch with words(m, from, to) first, then try again."))?;
        editor_core::words::span_of_words(&speech, first, last)
    }

    /// Cuts out a stretch of the file from whichever live clip of this edit shows it.
    fn cut_in_file(
        &mut self,
        tid: TimelineId,
        m: editor_core::MediaId,
        span: Span,
        why: &str,
    ) -> Res<()> {
        let t = self.timeline(tid)?;
        let rate = t.rate;
        let holder = t.main.iter().find(|c| {
            c.is_live() && c.media() == Some(m) && c.start <= span.from && c.end(rate) >= span.to
        });
        let Some(holder) = holder else {
            return Err(refused(
                "not_on_edit",
                "That part is not on this edit, so it cannot be cut.",
            ));
        };
        // Core's quiet place may sit a hair outside the piece: the cut stays inside it.
        let span = Span {
            from: span.from.max(holder.start),
            to: span.to.min(holder.end(rate)),
        };
        self.apply(Command::Cut {
            clip: holder.id,
            spans: vec![span],
            why: why.into(),
        })?;
        Ok(())
    }

    fn cut(&mut self, tid: TimelineId, what: &Value, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let why = o
            .get("why")
            .and_then(Value::as_str)
            .unwrap_or("cut by Claude")
            .to_string();
        let p = pick(o)?;
        let (from, to) = match what {
            Value::String(phrase) => (phrase.clone(), phrase.clone()),
            Value::Object(w) => (
                w.get("from")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                w.get("to")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            ),
            _ => {
                return Err(bad(
                    "t.cut(\"words\", {why}) or t.cut({from: \"words\", to: \"words\"}).",
                ));
            }
        };
        if looks_like_time(&from) {
            let (a, b) = (
                frames(ticks(&json!(from))?.seconds(), &t),
                frames(ticks(&json!(to))?.seconds(), &t),
            );
            self.apply(Command::CutStretch {
                timeline: tid,
                from: a,
                to: b,
                leave_gap: false,
                why,
            })?;
            return Ok(json!(format!("cut {:.1}s", (b - a).seconds(t.rate))));
        }
        let first = self.when(tid, &json!(from), &p, None)?;
        let last = if to == from {
            first
        } else {
            self.when(
                tid,
                &json!(to),
                &pick(&json!({ "in": o.get("in") }))?,
                Some(first.frame),
            )?
        };
        // The edges come from the sound, by core: the quiet place before the first word and after the last.
        let (first_media, last_media) = (
            self.clip_media(&t, first.clip),
            self.clip_media(&t, last.clip),
        );
        let from_at = self.cut_start(first_media, Some(first.first_key), first.at);
        let to_at = self.cut_end(last_media, Some(last.last_key), last.end);
        if first.clip == last.clip {
            // The cut stays inside the clip.
            let rate = t.rate;
            let (clip_from, clip_to) = t
                .clip(first.clip)
                .map_or((from_at, to_at), |c| (c.start, c.end(rate)));
            let span = Span {
                from: from_at.max(clip_from),
                to: to_at.min(clip_to),
            };
            self.apply(Command::Cut {
                clip: first.clip,
                spans: vec![span],
                why,
            })?;
        } else {
            let from_frame = (first.frame - frames((first.at - from_at).seconds().max(0.0), &t))
                .max(Frames::ZERO);
            let to_frame = last.frame + frames((to_at - last.at).seconds().max(0.0), &t);
            self.apply(Command::CutStretch {
                timeline: tid,
                from: from_frame,
                to: to_frame,
                leave_gap: false,
                why,
            })?;
        }
        let cut = (to_at - from_at).seconds();
        self.seconds_changed += cut;
        Ok(json!(format!("cut {cut:.1}s")))
    }

    fn remove(&mut self, tid: TimelineId, what: &Value, o: &Value) -> Res<Value> {
        let all: Vec<Value> = match what {
            Value::Array(list) => list.clone(),
            one => vec![one.clone()],
        };
        // A split takes what stands in it away too, unless {keep_inside:true}: then those go back to the
        // full frame, where they were not meant to be.
        let keep_inside = o.get("keep_inside").and_then(Value::as_bool) == Some(true);
        let mut inside_said: Vec<String> = Vec::new();
        let mut all = all;
        if !keep_inside {
            let t = self.timeline(tid)?;
            let splits: Vec<ItemId> = all
                .iter()
                .filter_map(|v| item_id(v).ok())
                .filter(|id| t.item(*id).is_some_and(|i| matches!(i.what, What::Split { .. })))
                .collect();
            for item in t.items.iter().filter(|i| i.inside.is_some_and(|(s, _)| splits.contains(&s))) {
                if !all.iter().any(|v| item_id(v).ok() == Some(item.id)) {
                    all.push(json!(format!("i{}", item.id.0)));
                    inside_said.push(format!(
                        "i{} ({})",
                        item.id.0,
                        characters::describe_character(&self.draft.project.figures, &item.what)
                            .unwrap_or_else(|| describe(&item.what))
                    ));
                }
            }
        }
        let (mut clips, mut items, mut edits) = (Vec::new(), Vec::new(), Vec::new());
        for v in &all {
            match v.as_str().and_then(|s| s.chars().next()) {
                Some('c') => clips.push(clip_id(v)?),
                Some('i') => items.push(item_id(v)?),
                Some('t') => edits.push(timeline_id(v)?),
                Some('a') => {
                    let animation = animation::animation_ref(v)
                        .ok_or_else(|| bad("an animation id is like a5. t.animations() lists them."))?;
                    self.apply(Command::RemoveAnimation { animation })?;
                }
                _ => {
                    return Err(bad(
                        "t.remove takes ids like c5, i7 or t2. Removed things go to the bin or the undo history; nothing is deleted for good.",
                    ));
                }
            }
        }
        if !clips.is_empty() {
            self.apply(Command::Delete {
                clips,
                leave_gap: false,
                why: "removed by Claude".into(),
            })?;
        }
        if !items.is_empty() {
            self.apply(Command::RemoveItems { items })?;
        }
        for timeline in edits {
            self.apply(Command::DeleteTimeline { timeline })?;
        }
        let _ = tid;
        let inside = if inside_said.is_empty() {
            String::new()
        } else {
            format!(" What stood in the split went with it: {}. {{keep_inside:true}} would have kept those on the full frame.", inside_said.join(", "))
        };
        Ok(json!(format!(
            "removed.{inside} Nothing is deleted for good: the person can bring it back with Undo, in Changes, or from the bin."
        )))
    }

    fn move_clips(&mut self, clips: &Value, o: &Value) -> Res<Value> {
        let clips = clip_list(clips)?;
        let after = match (o.get("after"), o.get("first").and_then(Value::as_bool)) {
            (Some(c), _) => Some(clip_id(c)?),
            (None, Some(true)) => None,
            _ => {
                return Err(bad(
                    "t.move(c, {after: \"c2\"}) or t.move(c, {first: true}).",
                ));
            }
        };
        self.apply(Command::Move { clips, after })?;
        Ok(json!("moved"))
    }

    fn trim(&mut self, clip: &Value, o: &Value) -> Res<Value> {
        let clip = clip_id(clip)?;
        for (key, edge) in [("start", Edge::Start), ("end", Edge::End)] {
            if let Some(to) = o.get(key) {
                let to = match to {
                    Value::String(words) if !looks_like_time(words) => {
                        self.edge_at_words(clip, words, edge)?
                    }
                    time => ticks(time)?,
                };
                self.apply(Command::Trim { clip, edge, to })?;
            }
        }
        let c = self.draft.project.timeline_with_clip(clip).and_then(|t| {
            t.clip(clip)
                .map(|c| (c.start, c.end(t.rate), c.length.seconds(t.rate)))
        });
        // A clip trimmed to nothing is a mistake of the words or the time, never what was meant. A refusal
        // leaves the edit as it was.
        if let Some((_, _, len)) = c
            && len < SHORTEST_TRIM
        {
            return Err(bad(format!(
                "t.trim would leave c{} only {len:.1}s. Nothing was changed. Give an edge that keeps at least {SHORTEST_TRIM} s, or t.remove(\"c{}\").",
                clip.0, clip.0
            )));
        }
        self.working = Some(clip);
        Ok(c.map_or(json!("trimmed"), |(a, b, len)| json!({ "start": format!("{:.2}", a.seconds()), "end": format!("{:.2}", b.seconds()), "length": format!("{len:.1}s") })))
    }

    /// `t.trim(c, {end: "though."})`: the edge right after the words, or right before them for the start,
    /// found in the sound like a cut. Only words in the clip's own footage, or a minute either side of it,
    /// count; of several, the one nearest the edge that moves.
    fn edge_at_words(&mut self, clip: ClipId, words: &str, edge: Edge) -> Res<Ticks> {
        let (m, from, to) = self
            .draft
            .project
            .timeline_with_clip(clip)
            .and_then(|t| {
                let c = t.clip(clip)?;
                Some((c.media()?, c.start, c.end(t.rate)))
            })
            .ok_or_else(|| refused("no_such_clip", format!("There is no clip c{}.", clip.0)))?;
        let reach = Ticks::from_seconds(TRIM_REACH);
        let mut hits: Vec<Hit> = self
            .find_hits(m, words)?
            .into_iter()
            .filter(|h| h.from >= from - reach && h.to <= to + reach)
            .collect();
        let edge_time = if edge == Edge::Start { from } else { to };
        hits.sort_by_key(|h| {
            let at = if edge == Edge::Start { h.from } else { h.to };
            (at.0 - edge_time.0).abs()
        });
        let Some(hit) = hits.first().copied() else {
            return Err(refused(
                "words_not_found",
                format!(
                    "\"{words}\" is not said in c{} or within a minute of it. Nothing was changed. Use find() for where it is said, or a time.",
                    clip.0
                ),
            ));
        };
        if hits.len() > 1 {
            self.log.push(format!(
                "\"{words}\" is said {} times near c{}: used {}, the nearest to the edge.",
                hits.len(),
                clip.0,
                clock(hit.from)
            ));
        }
        Ok(match edge {
            Edge::Start => self.cut_start(m, Some(hit.first), hit.from),
            Edge::End => self.cut_end(m, Some(hit.last), hit.to),
        })
    }

    fn change_clips(
        &mut self,
        clips: &Value,
        set: impl Fn(&mut ClipChange, &Value),
        v: &Value,
    ) -> Res<Value> {
        let clips = clip_list(clips)?;
        let mut to = ClipChange::default();
        set(&mut to, v);
        self.apply(Command::ChangeClips { clips, to })?;
        Ok(json!("ok"))
    }

    fn fade(&mut self, tid: TimelineId, clips: &Value, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let to = ClipChange {
            fade_in: seconds(o, "in").map(|s| frames(s, &t)),
            fade_out: seconds(o, "out").map(|s| frames(s, &t)),
            ..ClipChange::default()
        };
        self.apply(Command::ChangeClips {
            clips: playing(&t, clip_list(clips)?)?,
            to,
        })?;
        Ok(json!("ok"))
    }

    /// Hides the jump between two pieces of one shot: a little closer on every other piece.
    fn reframe(&mut self, tid: TimelineId, clips: &Value, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        // With no clips named: every clip, but not those of a good slice, which Claude may not change.
        // Each keeps its place in the count, so wide and closer still take turns across a good slice.
        let list: Vec<(usize, ClipId)> = if clips.is_null() {
            let good = |c: &Clip| {
                c.slice
                    .and_then(|s| t.slice(s))
                    .is_some_and(|s| s.state == editor_core::SliceState::Good)
            };
            t.main
                .iter()
                .filter(|c| c.is_live())
                .enumerate()
                .filter(|(_, c)| !good(c))
                .map(|(n, c)| (n, c.id))
                .collect()
        } else {
            clip_list(clips)?.into_iter().enumerate().collect()
        };
        let scale = seconds(o, "scale").unwrap_or(1.25) as f32;
        let (x, y) = (
            seconds(o, "x").unwrap_or(0.5) as f32,
            seconds(o, "y").unwrap_or(0.5) as f32,
        );
        let alternate = o.get("alternate").and_then(Value::as_bool).unwrap_or(false);
        for (n, clip) in &list {
            let framing = if alternate && n % 2 == 0 {
                Framing::default()
            } else {
                Framing { scale, x, y }
            };
            self.apply(Command::ChangeClips {
                clips: vec![*clip],
                to: ClipChange {
                    framing: Some(framing),
                    ..ClipChange::default()
                },
            })?;
        }
        let mut out = json!({ "reframed": format!("{} clips reframed", list.len()) });
        let mut warn = self.soft_warnings(tid)?;
        // Two pieces of one shot that still meet with the same framing: say so now, not after the video.
        let t = self.timeline(tid)?;
        let layout = lay_out(&t);
        let same: Vec<String> =
            editor_core::check::check(&self.draft.project, &self.draft.library, &t, &layout)
                .into_iter()
                .filter(|w| w.kind == editor_core::check::WarningKind::JumpCut)
                .filter_map(|w| w.clip)
                .filter_map(|c| {
                    let pos = layout.clips.iter().position(|p| p.id == c)?;
                    Some(format!("c{}", layout.clips.get(pos.checked_sub(1)?)?.id.0))
                })
                .collect();
        if !same.is_empty() {
            warn.push(format!(
                "{} joins still have the same framing (after {}). Name every clip in one call: t.reframe(undefined, {{scale:1.25, alternate:true}}); a part of the clips only moves the warning along.",
                same.len(),
                same.join(",")
            ));
        }
        if !warn.is_empty() {
            out["warn"] = json!(warn);
        }
        Ok(out)
    }

    /// The pieces that shortening pauses made have the framing of the clip they came from, so two of them
    /// meet with the same framing: a jump cut. If the edit alternates its framing, they alternate too.
    fn keep_alternating(&mut self, tid: TimelineId, before: &[ClipId]) -> Res<Vec<String>> {
        let t = self.timeline(tid)?;
        let Some(zoomed) = t
            .main
            .iter()
            .filter(|c| c.is_live())
            .map(|c| c.framing)
            .find(|f| *f != Framing::default())
        else {
            return Ok(Vec::new());
        };
        let layout = lay_out(&t);
        let mut last = Framing::default();
        let mut changes: Vec<(ClipId, Framing)> = Vec::new();
        for (n, placed) in layout.clips.iter().enumerate() {
            let clip = &t.main[placed.index];
            let mut framing = clip.framing;
            if n > 0
                && !before.contains(&clip.id)
                && !runs_on(&t.main[layout.clips[n - 1].index], clip, t.rate)
                && framing == last
            {
                // The other framing, unless the clip after is an old one that already has it. With only two
                // framings a run of new pieces between two old ones can come out wrong, so there is a third.
                let other = if framing == Framing::default() {
                    zoomed
                } else {
                    Framing::default()
                };
                let third = Framing {
                    scale: zoomed.scale + 0.1,
                    ..zoomed
                };
                let next_old = layout
                    .clips
                    .get(n + 1)
                    .map(|p| &t.main[p.index])
                    .filter(|c| before.contains(&c.id))
                    .map(|c| c.framing);
                let fits = |f: &Framing| *f != last && next_old != Some(*f);
                if let Some(found) = [other, Framing::default(), zoomed, third]
                    .into_iter()
                    .find(fits)
                {
                    framing = found;
                    changes.push((clip.id, framing));
                }
            }
            last = framing;
        }
        for (clip, framing) in &changes {
            self.apply(Command::ChangeClips {
                clips: vec![*clip],
                to: ClipChange {
                    framing: Some(*framing),
                    ..ClipChange::default()
                },
            })?;
        }
        Ok(if changes.is_empty() {
            Vec::new()
        } else {
            vec![format!(
                "{} new pieces got the other framing so that cuts between pieces of one shot are not jump cuts.",
                changes.len()
            )]
        })
    }

    /// Zoom that is too much for the footage, counting the clip's own framing and the zoom items together.
    fn soft_warnings(&self, tid: TimelineId) -> Res<Vec<String>> {
        let t = self.timeline(tid)?;
        let layout = lay_out(&t);
        Ok(
            editor_core::check::check(&self.draft.project, &self.draft.library, &t, &layout)
                .into_iter()
                .filter(|w| w.kind == editor_core::check::WarningKind::Soft)
                .map(|w| {
                    let who = match (w.clip, w.item) {
                        (Some(c), _) => format!("c{}", c.0),
                        (None, Some(i)) => format!("i{}", i.0),
                        _ => String::new(),
                    };
                    format!(
                        "{} {who}: {} Fix: a smaller zoom amount, or t.reframe with a scale closer to 1.",
                        on_clock(&t, w.at),
                        w.message
                    )
                })
                .collect(),
        )
    }

    // ---- Things on top ----

    fn zoom(&mut self, tid: TimelineId, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let (spot, end) = self.timing(tid, o, 2.0)?;
        let (mut x, mut y) = (0.5, 0.5);
        let mut amount = seconds(o, "amount");
        if let Some(Value::Array(aim)) = o.get("aim") {
            (x, y) = (
                aim.first().and_then(Value::as_f64).unwrap_or(0.5),
                aim.get(1).and_then(Value::as_f64).unwrap_or(0.5),
            );
        }
        if let Some(Value::Array(b)) = o.get("box") {
            let n: Vec<f64> = b.iter().filter_map(Value::as_f64).collect();
            if n.len() != 4 || n[2] <= n[0] || n[3] <= n[1] {
                return Err(bad(
                    "box is [left, top, right, bottom] as parts of the frame, from 0 to 1.",
                ));
            }
            (x, y) = ((n[0] + n[2]) / 2.0, (n[1] + n[3]) / 2.0);
            amount = amount.or(Some((1.0 / (n[2] - n[0]).max(n[3] - n[1])).min(3.0)));
        }
        let amount = amount.unwrap_or(1.3).clamp(1.01, 4.0);
        let what = What::Zoom {
            amount: amount as f32,
            x: x as f32,
            y: y as f32,
            arrive: frames(seconds(o, "arrive").unwrap_or(0.4), &t),
            leave: frames(seconds(o, "leave").unwrap_or(0.3), &t),
            ease: ease(o)?,
        };
        let id = self.put_item(tid, LaneKind::Effects, what, spot.anchor(), end)?;
        let mut out = json!({ "item": format!("i{}", id.0) });
        // The zoom multiplies with the clip's own framing, so 1.5x on a clip reframed to 1.25x is 1.9x.
        let mine = format!(" i{}:", id.0);
        let soft: Vec<String> = self
            .soft_warnings(tid)?
            .into_iter()
            .filter(|w| w.contains(&mine))
            .collect();
        if !soft.is_empty() {
            out["warn"] = json!(soft);
        }
        Ok(out)
    }

    fn clip_media(&self, t: &Timeline, clip: ClipId) -> editor_core::MediaId {
        t.clip(clip).and_then(Clip::media).unwrap_or_default()
    }

    /// Flash, shake, black and grey: short effects on the Effects lane.
    fn simple_effect(&mut self, tid: TimelineId, o: &Value, kind: &str) -> Res<Value> {
        let t = self.timeline(tid)?;
        let default_for = match kind {
            "flash" => 0.15,
            "shake" => 0.4,
            _ => 1.0,
        };
        let (spot, end) = self.timing(tid, o, default_for)?;
        let strength = seconds(o, "strength").unwrap_or(0.5) as f32;
        let what = match kind {
            "flash" => What::Flash { strength },
            "shake" => What::Shake { strength },
            "black" => What::Black {
                arrive: frames(seconds(o, "arrive").unwrap_or(0.2), &t),
                leave: frames(seconds(o, "leave").unwrap_or(0.2), &t),
            },
            _ => What::Grey,
        };
        let id = self.put_item(tid, LaneKind::Effects, what, spot.anchor(), end)?;
        Ok(json!({ "item": format!("i{}", id.0) }))
    }

    /// Hides words that are already on the picture, by blurring a box.
    fn cover(&mut self, tid: TimelineId, o: &Value) -> Res<Value> {
        let (spot, end) = self.timing(tid, o, 3.0)?;
        let b: Vec<f64> = o
            .get("box")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default();
        let [left, top, right, bottom] = b[..] else {
            return Err(bad(
                "t.cover({at, for, box: [left, top, right, bottom]}): parts of the frame, from 0 to 1.",
            ));
        };
        let place = Place {
            x: ((left + right) / 2.0) as f32,
            y: ((top + bottom) / 2.0) as f32,
            width: (right - left) as f32,
            ..Place::default()
        };
        let id = self.put_item(
            tid,
            LaneKind::Effects,
            What::Cover {
                place,
                height: (bottom - top) as f32,
            },
            spot.anchor(),
            end,
        )?;
        Ok(json!({ "item": format!("i{}", id.0) }))
    }

    fn text(&mut self, tid: TimelineId, text: &Value, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let text = text.as_str().unwrap_or("").trim().to_string();
        if text.is_empty() {
            return Err(bad("t.text(\"words on screen\", {at, for})."));
        }
        if text.chars().count() > LONGEST_TEXT {
            return Err(bad(format!(
                "t.text: {} characters is too long for words on screen (at most {LONGEST_TEXT}). Use t.captions for speech.",
                text.chars().count()
            )));
        }
        // A label must stay long enough to be read.
        let read = (text.split_whitespace().count() as f64 * 0.4 + 0.8).max(1.5);
        let (spot, end) = self.timing(tid, o, read)?;
        let mut look = TextLook::default();
        let size = seconds(o, "size").unwrap_or(f64::from(look.size));
        if !(0.01..=TALLEST_TEXT).contains(&size) {
            return Err(bad(format!(
                "t.text: size {size} is a part of the frame's height, from 0.01 to {TALLEST_TEXT} (0.06 is a normal line)."
            )));
        }
        look.size = size as f32;
        if let Some(c) = o.get("colour").or(o.get("color")) {
            let c = c.as_str().unwrap_or("");
            check_colour("colour", c)?;
            look.colour = c.into();
        }
        if let Some(b) = o.get("background").filter(|b| !b.is_null()) {
            let b = b.as_str().unwrap_or("");
            check_colour("background", b)?;
            look.background = Some(b.into());
        }
        let place = Place {
            x: seconds(o, "x").unwrap_or(0.5) as f32,
            y: seconds(o, "y").unwrap_or(0.2) as f32,
            width: seconds(o, "width").unwrap_or(0.8) as f32,
            ..Place::default()
        };
        let what = What::Text {
            text,
            look,
            place,
            enter: motion(o, "enter", &t)?,
            leave: motion(o, "leave", &t)?,
        };
        // Let go of our copy first: while it is held, the change below must copy the whole edit.
        drop(t);
        let inside = self.cell_of(tid, o)?;
        let id = self.put_item_in(tid, LaneKind::Text, what, spot.anchor(), end, inside)?;
        let mut out = json!({ "item": format!("i{}", id.0) });
        if seconds(o, "for").is_some_and(|s| s < 1.5) {
            out["warn"] = json!("under 1.5 s is too short to read");
        }
        Ok(out)
    }

    /// A sound of the app, or one of the person's files, put so that its hit lands on the moment.
    fn sound(&mut self, tid: TimelineId, what: &Value, o: &Value, music: bool) -> Res<Value> {
        let t = self.timeline(tid)?;
        let layout = lay_out(&t);
        let name = what.as_str().unwrap_or("");
        let (media, hit) = if name.starts_with('m') && name[1..].chars().all(|c| c.is_ascii_digit())
        {
            (media_id(what)?, Ticks::ZERO)
        } else if let Some(sound) = self
            .draft
            .library
            .sounds
            .iter()
            .find(|s| s.name == name)
            .cloned()
        {
            let made = self.apply(Command::AddLibrarySound { name: name.into() })?;
            (
                *made
                    .media
                    .first()
                    .ok_or_else(|| refused("not_made", "The sound was not added."))?,
                sound.hit,
            )
        } else {
            return Err(refused(
                "no_such_sound",
                format!(
                    "There is no sound \"{name}\". Look with sounds(\"words\"), or use a file id like m4."
                ),
            ));
        };
        let length = self
            .media(media)?
            .kind
            .length()
            .unwrap_or(Ticks::from_seconds(1.0));
        let volume = seconds(o, "volume").unwrap_or(if music { 30.0 } else { 80.0 }) as u16;
        let talk = seconds(o, "talk").unwrap_or(if music { 100.0 } else { 60.0 }) as u16;
        let under = seconds(o, "under_talk").unwrap_or(if music { 40.0 } else { 100.0 }) as u16;
        let sound_length = o
            .get("for")
            .and_then(Value::as_f64)
            .map_or(length - Ticks::ZERO, Ticks::from_seconds);
        let fade = |key: &str, default: f64| frames(seconds(o, key).unwrap_or(default), &t);
        let (start, end, lane) = if music && o.get("at").is_none() {
            let whole = layout.main_length.max(Frames(1));
            let end = if o.get("for").is_some() {
                End::After(frames(sound_length.seconds(), &t))
            } else {
                End::After(whole)
            };
            (Anchor::Timeline(Frames::ZERO), end, LaneKind::Music)
        } else {
            let (spot, end) = self.timing(tid, o, sound_length.min(length).seconds())?;
            let lane = if music {
                LaneKind::Music
            } else {
                LaneKind::SoundEffects
            };
            // The hit comes `hit` after the start of the sound, so the sound starts that much earlier.
            let hit_frames = frames(hit.seconds(), &t);
            let clip = t
                .clip(spot.clip)
                .ok_or_else(|| refused("no_such_clip", "The clip is gone."))?;
            let offset = clip.offset_of(spot.at, t.rate);
            let start = if offset >= hit_frames {
                Anchor::Moment {
                    clip: spot.clip,
                    at: clip.footage_at(offset - hit_frames, t.rate),
                }
            } else {
                Anchor::Timeline((spot.frame - hit_frames).max(Frames::ZERO))
            };
            (start, end, lane)
        };
        let what = What::Sound {
            media,
            from: Ticks::ZERO,
            volume: volume.min(200),
            fade_in: fade("fade_in", if music { 1.0 } else { 0.0 }),
            fade_out: fade("fade_out", if music { 2.0 } else { 0.0 }),
            talk_percent: talk.min(200),
            under_talk_percent: under.min(200),
        };
        let id = self.put_item(tid, lane, what, start, end)?;
        let mut out = json!({ "item": format!("i{}", id.0) });
        if !music && talk >= 100 && volume > 60 {
            out["note"] = json!("It may cover speech. talk: 40 lowers the talking while it plays.");
        }
        Ok(out)
    }

    /// A picture, gif or second video on top.
    fn place(&mut self, tid: TimelineId, media: editor_core::MediaId, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let m = self.media(media)?.clone();
        if m.kind.size().is_none() {
            return Err(refused(
                "wrong_kind",
                format!("{} is a sound. Use t.sound or t.music.", m.name),
            ));
        }
        let (spot, end) = self.timing(tid, o, 2.5)?;
        let place = Place {
            x: seconds(o, "x").unwrap_or(0.5) as f32,
            y: seconds(o, "y").unwrap_or(0.5) as f32,
            width: seconds(o, "width").unwrap_or(0.4) as f32,
            turn: seconds(o, "turn").unwrap_or(0.0) as f32,
            opacity: seconds(o, "opacity").unwrap_or(1.0) as f32,
        };
        let from = o.get("from").map(ticks).transpose()?.unwrap_or(Ticks::ZERO);
        let what = What::Picture {
            media,
            from,
            place,
            crop: self.crop_option(o)?,
            volume: seconds(o, "volume").unwrap_or(0.0) as u16,
            enter: motion(o, "enter", &t)?,
            leave: motion(o, "leave", &t)?,
            moves: Vec::new(),
            path: Vec::new(),
            face: None,
        };
        let inside = self.cell_of(tid, o)?;
        let id = self.put_item_in(tid, LaneKind::Overlay, what, spot.anchor(), end, inside)?;
        Ok(json!({ "item": format!("i{}", id.0) }))
    }

    fn hide_words(&mut self, tid: TimelineId, phrase: &Value, o: &Value) -> Res<Value> {
        let spot = self.when(tid, phrase, &pick(o)?, None)?;
        self.apply(Command::EditCaption {
            clip: spot.clip,
            edit: editor_core::CaptionEdit::Hide {
                first: spot.first_key,
                last: spot.last_key,
            },
        })?;
        Ok(json!("hidden from the captions"))
    }

    // ---- Looking at the result ----

    fn clips_text(&mut self, tid: TimelineId) -> Res<Value> {
        let t = self.timeline(tid)?;
        let layout = lay_out(&t);
        let lines: Vec<String> = layout
            .clips
            .iter()
            .map(|p| {
                let c = &t.main[p.index];
                let what = match &c.source {
                    Source::Media(m) => {
                        format!("m{} {}-{}", m.0, clock(c.start), clock(c.end(t.rate)))
                    }
                    Source::Freeze { media, at } => format!("freeze m{} {}", media.0, clock(*at)),
                    Source::Gap => "gap".to_string(),
                };
                format!(
                    "c{} | {} | {:.1}s | {what}",
                    c.id.0,
                    on_clock(&t, p.from),
                    c.length.seconds(t.rate)
                )
            })
            .collect();
        Ok(json!(lines))
    }

    fn items_text(&mut self, tid: TimelineId) -> Res<Value> {
        let t = self.timeline(tid)?;
        let layout = lay_out(&t);
        let lines: Vec<String> = layout
            .items
            .iter()
            .map(|p| {
                format!(
                    "i{} | {} | {:.1}s | {}{}",
                    t.items[p.index].id.0,
                    on_clock(&t, p.from),
                    (p.to - p.from).seconds(t.rate),
                    characters::describe_character(&self.draft.project.figures, &t.items[p.index].what)
                        .unwrap_or_else(|| describe(&t.items[p.index].what)),
                    t.items[p.index]
                        .inside
                        .map_or(String::new(), |(s, n)| format!(" inside i{}.{n}", s.0))
                )
            })
            .collect();
        Ok(json!(lines))
    }

    /// The last piece of the edit ends while someone is still talking: the video stops in the middle of a
    /// word or the next sentence. The joins between pieces are core's; the end of the video is nobody's else.
    fn ending_warning(&self, t: &Timeline, layout: &Layout) -> Option<String> {
        let placed = layout.clips.last()?;
        let clip = &t.main[placed.index];
        let Source::Media(m) = clip.source else {
            return None;
        };
        if clip.fade_out >= Frames(3) {
            return None;
        }
        let speech = self.speech(m)?;
        let end = clip.end(t.rate);
        let at = speech.words.partition_point(|w| w.middle() < end);
        let said_last = at.checked_sub(1).and_then(|n| speech.words.get(n));
        let say = |what: &str| {
            let id = clip.id.0;
            Some(format!(
                "{} c{id}: {what} Fix: t.trim(\"c{id}\", {{end}}) to the end of the last sentence, or t.fade(\"c{id}\", {{out:0.3}}).",
                on_clock(t, placed.to),
            ))
        };
        if let Some(word) = said_last.filter(|w| w.start >= clip.start)
            && (word.end - end).seconds() > 0.04
        {
            return say(&format!(
                "the video ends in the middle of \"{}\".",
                word.text
            ));
        }
        // The next word has started a little before the end, or the sound is as loud at the very end as in the talk.
        if let Some(next) = speech.words.get(at)
            && (next.start - end).seconds() < 0.0
        {
            return say(&format!("the video ends as \"{}\" begins.", next.text));
        }
        let bin = |t: Ticks| (t.0.max(0) * 100 / editor_core::time::TICKS_PER_SECOND) as usize;
        let (a, b) = (bin(clip.start), bin(end));
        let body: Vec<u32> = speech
            .loudness
            .get(a..b.min(speech.loudness.len()))
            .unwrap_or_default()
            .iter()
            .map(|l| u32::from(*l))
            .collect();
        if body.len() > 100 {
            let tail = &body[body.len() - 10..];
            let tail_level = tail.iter().sum::<u32>() / 10;
            let mut sorted = body.clone();
            sorted.sort_unstable();
            let loud = sorted[sorted.len() * 3 / 4];
            if loud >= 20 && tail_level * 10 >= loud * 7 {
                return say(
                    "the sound is still as loud at the very end as in the talk: someone is still talking.",
                );
            }
        }
        None
    }

    /// The stream's own captions on the picture: a zoomed-in picture cuts them off at the bottom edge, and a
    /// piece that starts mid-sentence starts on the line from before. Our own captions or a cover fix both.
    fn burnt_in_captions(&self, t: &Timeline, layout: &Layout) -> Option<String> {
        let covers: Vec<(Frames, Frames)> = layout
            .items
            .iter()
            .filter(|p| matches!(t.items[p.index].what, What::Cover { .. }))
            .map(|p| (p.from, p.to))
            .collect();
        let mut zoomed = Vec::new();
        let mut plain = Vec::new();
        for p in &layout.clips {
            let clip = &t.main[p.index];
            let burnt = clip
                .media()
                .and_then(|m| self.draft.library.facts.get(&m))
                .and_then(|f| f.words_on_picture)
                == Some(true);
            let covered = covers.iter().any(|(a, b)| *a <= p.from && *b >= p.to);
            if burnt && !covered {
                if clip.framing.scale > 1.05 {
                    zoomed.push(format!("c{}", clip.id.0));
                } else {
                    plain.push(format!("c{}", clip.id.0));
                }
            }
        }
        if zoomed.is_empty() && plain.is_empty() {
            return None;
        }
        let all: Vec<String> = zoomed.iter().chain(&plain).cloned().collect();
        let crop = if zoomed.is_empty() {
            String::new()
        } else {
            format!(
                " {} are zoomed in, which cuts the stream's lines off at the bottom edge.",
                zoomed.join(",")
            )
        };
        Some(format!(
            "{} places: {}: the stream's own captions are on the picture.{crop} A piece also may start on the line from before it. Fix: t.cover({{at:0, for:{:.0}, box:[0,0.72,1,1]}}) hides them for the whole edit, then t.captions({{on:true}}) for your own.",
            all.len(),
            all.join(","),
            layout.length.seconds(t.rate).ceil()
        ))
    }

    /// Cuts made in the middle of sound, which the words cannot show. One line, with every clip.
    fn sound_edge_warnings(&self, t: &Timeline, layout: &Layout) -> Option<String> {
        let (mut opens, mut ends) = (Vec::new(), Vec::new());
        for (n, placed) in layout.clips.iter().enumerate() {
            let clip = &t.main[placed.index];
            let Source::Media(m) = clip.source else {
                continue;
            };
            let Some(speech) = self.speech(m) else {
                continue;
            };
            let (start, end) = loud_edges(
                &speech,
                Span {
                    from: clip.start,
                    to: clip.end(t.rate),
                },
            );
            let continues_before =
                n > 0 && runs_on(&t.main[layout.clips[n - 1].index], clip, t.rate);
            let continues_after = layout
                .clips
                .get(n + 1)
                .is_some_and(|next| runs_on(clip, &t.main[next.index], t.rate));
            // A fade is the fix this warning gives: once there is one, the edge is soft and it is done.
            let faded = |f: Frames| f.seconds(t.rate) >= 0.1;
            if start && !continues_before && !faded(clip.fade_in) {
                opens.push(format!("c{}", clip.id.0));
            }
            if end && !continues_after && !faded(clip.fade_out) {
                ends.push(format!("c{}", clip.id.0));
            }
        }
        if opens.is_empty() && ends.is_empty() {
            return None;
        }
        let mut say = Vec::new();
        if !opens.is_empty() {
            say.push(format!("{} open", opens.join(",")));
        }
        if !ends.is_empty() {
            say.push(format!("{} end", ends.join(",")));
        }
        Some(format!(
            "{} in the middle of sound, with no pause to cut in: the end of the line before or the start of the next one may be heard, and the words may be a little off the sound. Fix: t.trim(clip, {{start}} or {{end}}) to a pause (find the pause with words(m, from, to)), or t.fade(clip, {{in:0.15}}) for an opening, {{out:0.3}} for an end.",
            say.join("; ")
        ))
    }

    /// Clips of a file that is gone or changed: they cannot be shown or exported.
    fn missing_files_warning(&self, t: &Timeline) -> Option<String> {
        let mut names: Vec<String> = Vec::new();
        for clip in t.main.iter().filter(|c| c.is_live()) {
            let Some(m) = clip.media() else { continue };
            if self.is_missing(m)
                && let Ok(media) = self.media(m)
                && !names.contains(&media.name)
            {
                names.push(media.name.clone());
            }
        }
        if names.is_empty() {
            return None;
        }
        Some(format!(
            "{} MISSING or changed since it was added: its clips cannot be shown or exported. Fix: ask the person to find the file again in the editor.",
            names.join(", ")
        ))
    }

    /// The small check: how long it is, what will be heard, and the few warnings that matter.
    fn check(&mut self, tid: TimelineId, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let whole = lay_out(&t);
        // With a slice, only that slice is looked at, as if it were the whole edit.
        let (layout, slice, offset) = match o.get("slice") {
            None => (whole, None, Frames::ZERO),
            Some(v) => {
                let s = self.slice_of(&t, v)?;
                let stretch = whole
                    .slice(&t, s.id)
                    .ok_or_else(|| crate::slices::nothing_to_play(&s))?;
                let mut only = whole.clone();
                only.clips.retain(|p| t.main[p.index].slice == Some(s.id));
                only.items
                    .retain(|p| p.from >= stretch.from && p.from < stretch.to);
                only.joins.clear();
                only.main_length = stretch.to;
                only.length = stretch.to;
                (only, Some(s), stretch.from)
            }
        };
        let rate = t.rate;
        let mut heard = String::new();
        let mut warnings: Vec<String> = Vec::new();
        for (n, placed) in layout.clips.iter().enumerate() {
            let clip = &t.main[placed.index];
            let part = match clip.source {
                Source::Media(m) => {
                    let words = self.all_words(m)?;
                    let (a, b) = (
                        words.partition_point(|w| w.start < clip.start),
                        words.partition_point(|w| w.start < clip.end(rate)),
                    );
                    words[a..b]
                        .iter()
                        .map(|w| w.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                }
                _ => String::new(),
            };
            let continues = n > 0 && runs_on(&t.main[layout.clips[n - 1].index], clip, rate);
            if n > 0 {
                heard.push_str(if continues { " " } else { " / " });
            }
            heard.push_str(&part);
        }
        // The rules are core's alone, the same as in the window. The same warning in many places is one line:
        // where it first happens, every clip it is about, and what fixes it.
        let mut groups: Vec<(editor_core::check::WarningKind, String, Frames, Vec<String>)> =
            Vec::new();
        for w in editor_core::check::check(&self.draft.project, &self.draft.library, &t, &layout) {
            let mut who: Vec<String> = match (w.clip, w.item) {
                (Some(c), _) => vec![format!("c{}", c.0)],
                (None, Some(i)) => vec![format!("i{}", i.0)],
                _ => Vec::new(),
            };
            // A jump cut is about two clips that meet: name the one before as well.
            if w.kind == editor_core::check::WarningKind::JumpCut
                && let Some(c) = w.clip
                && let Some(pos) = layout.clips.iter().position(|p| p.id == c)
                && pos > 0
            {
                who.insert(0, format!("c{}", layout.clips[pos - 1].id.0));
            }
            match groups
                .iter_mut()
                .find(|g| g.0 == w.kind && g.1 == w.message)
            {
                Some(group) => {
                    for id in who {
                        if !group.3.contains(&id) {
                            group.3.push(id);
                        }
                    }
                }
                None => groups.push((w.kind, w.message, w.at, who)),
            }
        }
        for (kind, message, at, who) in groups {
            let who: Vec<String> = who.into_iter().filter(|w| !w.is_empty()).collect();
            let where_ = match who.len() {
                0 => String::new(),
                1 => format!(" {}", who[0]),
                n if n <= 6 => format!(" {n} places: {}", who.join(",")),
                // 106 jump cuts are one line, not a list of 106 names.
                n => format!(" {n} places, first {}", who[..4].join(",")),
            };
            warnings.push(format!(
                "{}{where_}: {message} Fix: {}",
                on_clock(&t, at),
                hint_for(kind)
            ));
        }
        warnings.extend(self.missing_files_warning(&t));
        warnings.extend(self.sound_edge_warnings(&t, &layout));
        warnings.extend(self.ending_warning(&t, &layout));
        // Something placed past the last clip makes the edit longer, with nothing to see or hear in the end.
        if slice.is_none()
            && layout.main_length > Frames::ZERO
            && layout.length > layout.main_length + Frames(1)
        {
            let late: Vec<String> = layout
                .items
                .iter()
                .filter(|p| p.to > layout.main_length + Frames(1))
                .map(|p| format!("i{}", p.id.0))
                .collect();
            warnings.push(format!(
                "The edit is {:.1}s longer than its video: {} run past the last clip, so the end is empty. Fix: t.trim or t.remove them, or t.add more.",
                (layout.length - layout.main_length).seconds(rate),
                late.join(",")
            ));
        }
        warnings.extend(self.burnt_in_captions(&t, &layout));
        warnings.truncate(12);
        // Only the start and the end of every long piece, so the answer stays small. {full:true} gives it all.
        // A slice is short, and what is said in it is what must be judged: all of it, in full.
        if slice.is_none() && o.get("full").and_then(Value::as_bool) != Some(true) {
            heard = heard
                .split(" / ")
                .map(|p| {
                    let w: Vec<&str> = p.split_whitespace().collect();
                    if w.len() <= 12 {
                        p.to_string()
                    } else {
                        format!("{} ... {}", w[..5].join(" "), w[w.len() - 5..].join(" "))
                    }
                })
                .collect::<Vec<_>>()
                .join(" / ");
        }
        // A long edit: not every word of it by default. {full:true} gives them, {slice} the words of one slice.
        let many = layout.clips.len() > MOST_PIECES_HEARD;
        if slice.is_none() && many && o.get("full").and_then(Value::as_bool) != Some(true) {
            heard = format!(
                "({} pieces: not listed. t.check({{full:true}}) gives what is said in all of them, t.check({{slice:\"s1\"}}) in one slice, t.clips() the pieces. t.check({{warnings_only:true}}) gives only the length and the warnings.)",
                layout.clips.len()
            );
        }
        self.seconds_read += layout.length.seconds(rate);
        if o.get("pictures").and_then(Value::as_bool) == Some(true) {
            let joins: Vec<Frames> = layout
                .clips
                .iter()
                .skip(1)
                .map(|p| p.from)
                .take(10)
                .collect();
            for frame in joins {
                self.post.push(Post::Look {
                    shots: vec![Shot::Edit(tid, frame + Frames(2))],
                });
            }
        }
        let length = layout.length - offset;
        let mut out = json!({
            "length": format!("{} ({:.1}s)", on_clock(&t, length), length.seconds(rate)),
            "pieces": layout.clips.len(),
            "heard": heard,
            // Always a list, so `if (w.length)` works. Empty means nothing to say.
            "warnings": warnings,
            "not_checked": "how it sounds and looks: use look() for pictures. How a line was delivered cannot be known from words.",
        });
        if o.get("warnings_only").and_then(Value::as_bool) == Some(true) {
            out = json!({
                "length": out["length"],
                "pieces": out["pieces"],
                "warnings": out["warnings"],
            });
        }
        if let Some(s) = &slice {
            out["slice"] = json!(format!(
                "{}, {}",
                crate::slices::named(s),
                state_word(s.state)
            ));
        }
        Ok(out)
    }
}

/// The start of the sentence that the time `at` is in, as an index into `words`. None when it cannot
/// be told (a long silence, or no full stop for 25 words): the time then stays as it is.
pub(crate) fn sentence_start(words: &[ShownWord], at: Ticks) -> Option<usize> {
    let j = words.partition_point(|w| w.end <= at);
    let first = words.get(j)?;
    if (first.start - at).seconds() > PAUSE {
        return None;
    }
    let mut i = j;
    for _ in 0..=MOST_SENTENCE_WORDS {
        if i == 0
            || ends_sentence(&words[i - 1].text)
            || (words[i].start - words[i - 1].end).seconds() >= PAUSE
        {
            return Some(i);
        }
        i -= 1;
    }
    None
}

/// The last word of the sentence that the time `at` is in.
pub(crate) fn sentence_end(words: &[ShownWord], at: Ticks) -> Option<usize> {
    let j = words.partition_point(|w| w.start < at).checked_sub(1)?;
    // Silence after the word, or after a finished sentence: a cut chosen in a pause stays.
    if (at - words[j].end).seconds() > PAUSE || (ends_sentence(&words[j].text) && at > words[j].end)
    {
        return None;
    }
    (j..words.len().min(j + MOST_SENTENCE_WORDS + 1)).find(|&k| {
        ends_sentence(&words[k].text)
            || k + 1 == words.len()
            || (words[k + 1].start - words[k].end).seconds() >= PAUSE
    })
}

/// "1:02:07.4"
fn precise(t: Ticks) -> String {
    format!("{}.{}", clock(t), (t.seconds().fract() * 10.0) as u32)
}

/// The size of an exported video. Never larger than the footage unless `upscale:true`: "1080p" and "720p"
/// are the most it may be. Gives the size and a sentence when it was lowered.
pub(crate) fn export_size(
    asked: Option<&str>,
    upscale: bool,
    source_short: Option<u32>,
) -> Res<(editor_messages::ExportSize, Option<String>)> {
    use editor_messages::ExportSize::*;
    let most = match asked {
        None | Some("source") => return Ok((SameAsVideo, None)),
        Some("1080p") => (P1080, 1080),
        Some("720p") => (P720, 720),
        Some(other) => {
            return Err(bad(format!(
                "size \"{other}\" is not known. Leave it out for the recording's own size, or use \"1080p\" or \"720p\" as the most it may be."
            )));
        }
    };
    match source_short {
        Some(s) if s < most.1 && !upscale => Ok((
            SameAsVideo,
            Some(format!(
                "The footage is only {s}p, so the video is made at its own size, not {}p. upscale:true makes it larger.",
                most.1
            )),
        )),
        _ => Ok((most.0, None)),
    }
}

fn state_word(state: editor_core::SliceState) -> &'static str {
    crate::slices::state_word(state)
}

/// Does the sound go on across a cut? The words of a file can be off by a second or more, but the
/// loudness is the sound itself: a cut with loud sound on both sides of it opens on the end of the
/// previous line, or ends before a word is finished. Returns what is wrong with the start and the end.
fn loud_edges(speech: &editor_core::Speech, span: Span) -> (bool, bool) {
    let bin = |t: Ticks| (t.0.max(0) * 100 / editor_core::time::TICKS_PER_SECOND) as usize;
    let (a, b) = (bin(span.from), bin(span.to));
    let level = |from: usize, to: usize| -> u32 {
        let part = speech
            .loudness
            .get(from.min(speech.loudness.len())..to.min(speech.loudness.len()))
            .unwrap_or_default();
        if part.is_empty() {
            return 0;
        }
        part.iter().map(|l| u32::from(*l)).sum::<u32>() / part.len() as u32
    };
    let body = speech
        .loudness
        .get(a.min(speech.loudness.len())..b.min(speech.loudness.len()))
        .unwrap_or_default();
    if body.len() < 100 {
        return (false, false);
    }
    let mut sorted: Vec<u32> = body.iter().map(|l| u32::from(*l)).collect();
    sorted.sort_unstable();
    let loud = sorted[sorted.len() * 3 / 4];
    // A stream often has game sound or music under the talk all the time. Measured from that floor, a
    // pause is quiet even when it is not silent: otherwise every cut of such a stream is warned about.
    // (On the 2.5 hour test stream the talk is about 75 and the pauses about 60, of 100.)
    let floor = sorted[sorted.len() / 10];
    if loud < 20 {
        return (false, false);
    }
    // Sound counts as going on when it is more than 60% of the way from the floor to the loud parts of
    // the piece, for 80 ms each side. A piece that is equally loud all through is loud at its edges too.
    let on = |l: u32| l >= floor && (l - floor) * 10 >= (loud - floor) * 6;
    let start = on(level(a.saturating_sub(8), a)) && on(level(a, a + 8));
    let end = on(level(b.saturating_sub(8), b)) && on(level(b, b + 8));
    (start, end)
}

/// Whisper often stretches the last word of a sentence over the pause after it, so the end of the word
/// is no use for finding where the speaker stopped. Then the cut would land in the next sentence. The
/// sound is asked again: the first real silence inside the word's stretch, and the next word's start.
/// Never later than the cut core found, and never before the word has had time to be said.
fn tighten_end(speech: &editor_core::Speech, i: usize, cut: Ticks) -> Ticks {
    let word = &speech.words[i];
    let air = Ticks::from_seconds(0.15);
    // A word needs at least this long to be said.
    let said = word.start + Ticks::from_seconds(0.25);
    let mut best = cut;
    // 1. The sound: the first silence after the word has begun, if it is well before the cut. A cut
    // that is only a little after the silence is core's, which looked for the quietest 10 ms.
    if let Some(q) = speech
        .quiet
        .iter()
        .find(|q| q.from >= said && q.from + Ticks::from_seconds(0.5) < cut && q.to > q.from)
    {
        let room = Ticks((q.to.0 - q.from.0) / 2).min(air);
        best = best.min(q.from + room);
    }
    // 2. A word that is longer than any word is said: the pause is inside it. Only trusted when the
    // loudness is known, so a word that is really drawn out ("nooo") is not cut short by a guess.
    let letters = word.text.chars().filter(|c| c.is_alphanumeric()).count() as f64;
    let plausible = word.start + Ticks::from_seconds(0.3 + 0.09 * letters);
    if !speech.loudness.is_empty() && best > plausible + Ticks::from_seconds(1.2) {
        let target = plausible + air;
        let found = editor_core::words::quietest(
            speech,
            plausible - Ticks::from_seconds(0.1),
            plausible + Ticks::from_seconds(0.6),
            target,
        );
        best = best.min(found);
    }
    // 3. The next word has begun by the cut: stop before it.
    if let Some(next) = speech.words.get(i + 1)
        && next.start > word.start
        && next.start < best
    {
        best = (next.start - Ticks::from_seconds(0.05)).max(said);
    }
    best.min(cut).max(said.min(cut))
}

/// The one command that fixes a kind of warning.
fn hint_for(kind: editor_core::check::WarningKind) -> &'static str {
    use editor_core::check::WarningKind::*;
    match kind {
        Choppy => "fewer, longer moments, or t.shorten_pauses(clips, \"gentle\") less.",
        MidSentence => "t.trim(c, {start|end}) to the sentence edge, or pick other words.",
        JumpCut => {
            "t.hide_jumps() (the same as t.reframe(undefined, {scale:1.25, alternate:true}): a closer framing on every other clip, for all clips in one call; good slices are left as they are): naming only some clips moves the warning along."
        }
        ShortText => "t.text(..., {for: 2}).",
        Soft => {
            "a smaller amount in t.zoom, or a reframe closer to 1: both multiply, keep the product under 1.7."
        }
        Overlap => "talk: 40 on the sound, or move one with at.",
        TwiceCaptioned => "t.captions({on: false}).",
        NoWords => "words(m, from, to) for that stretch makes the words; then check again.",
        Creative => "move or shorten the thing the warning names.",
    }
}

/// "gentle", "medium" or "strong", the same three as in the window. Nothing else: the number of seconds is gone.
fn strength_of(v: &Value) -> Res<editor_core::Strength> {
    match v.as_str() {
        None if v.is_null() => Ok(editor_core::Strength::Gentle),
        Some("gentle") => Ok(editor_core::Strength::Gentle),
        Some("medium") => Ok(editor_core::Strength::Medium),
        Some("strong") => Ok(editor_core::Strength::Strong),
        _ => Err(bad(
            "pauses: use \"gentle\", \"medium\" or \"strong\". t.shorten_pauses(clips, \"gentle\") works on clips you added.",
        )),
    }
}

/// A colour for text, as the picture maker reads it: #rgb, #rrggbb or #rrggbbaa.
fn check_colour(what: &str, text: &str) -> Res<()> {
    let hex = text.strip_prefix('#').unwrap_or("");
    if matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Ok(());
    }
    Err(bad(format!(
        "{what}: \"{text}\" is not a colour. Write it like \"#ffcc00\" (yellow), \"#fff\" or \"#000000cc\" (black, a little see-through). Names such as red do not work."
    )))
}

/// How a script says "speed": 1.5 is one and a half times, 150 is percent.
fn percent(v: &Value, speed: bool) -> u32 {
    let n = v.as_f64().unwrap_or(100.0);
    if speed && n <= 4.0 {
        (n * 100.0) as u32
    } else {
        n as u32
    }
}

/// A speed as 0.5 (half), 2 (double) or 150 (percent). The editor plays from 25% to 400%.
fn speed_percent(v: &Value) -> Res<u32> {
    let n = v.as_f64().unwrap_or(100.0);
    let percent = if n <= 4.0 { n * 100.0 } else { n };
    if !(25.0..=400.0).contains(&percent) {
        return Err(bad(format!(
            "t.speed: {n} is outside the speeds the editor has. Use 0.25 to 4 (0.5 is half speed, 2 is double), or 25 to 400 percent."
        )));
    }
    Ok(percent.round() as u32)
}

/// An item that lasts this many seconds is cut at the end of the video when it runs past it.
const LONG_ITEM: f64 = 10.0;
/// Words that fit a title or a label. A caption of a million characters cannot be drawn.
const LONGEST_TEXT: usize = 300;
/// The tallest line of text, as a part of the frame's height.
const TALLEST_TEXT: f64 = 0.5;

fn item_seconds(t: &Timeline, item: &Item) -> f64 {
    match item.end {
        End::After(n) => n.seconds(t.rate),
        End::At(_) => lay_out(t)
            .item(item.id)
            .map_or(0.0, |p| (p.to - p.from).seconds(t.rate)),
    }
}

fn describe(what: &What) -> String {
    match what {
        What::Picture { media, .. } => format!("picture m{}", media.0),
        What::Text { text, .. } => format!("text \"{text}\""),
        What::Sound { media, volume, .. } => format!("sound m{} volume {volume}", media.0),
        What::Zoom { amount, x, y, .. } => format!("zoom {amount:.2}x aim {x:.2},{y:.2}"),
        What::Flash { .. } => "flash".into(),
        What::Shake { .. } => "shake".into(),
        What::Black { .. } => "black".into(),
        What::Grey => "grey".into(),
        What::Cover { .. } => "cover".into(),
        What::Split { .. } => creative::describe_split(what),
        What::Character { .. } => "character".into(),
        What::Prop { .. } => "prop".into(),
        What::Chat { .. } => "chat".into(),
    }
}

/// The stretches `leave_out` cuts from a moment, in order. Lines with nothing said between them, or
/// between them and an edge of the moment, are cut as one: else slivers of pause would stay as pieces.
fn join_left_out(mut cuts: Vec<Span>, moment: Span, words: &[ShownWord]) -> Vec<Span> {
    let said_between = |from: Ticks, to: Ticks| {
        words
            .iter()
            .any(|w| w.start >= from && w.end <= to && w.end > w.start)
    };
    cuts.sort_by_key(|c| c.from);
    let mut joined: Vec<Span> = Vec::new();
    for cut in cuts {
        match joined.last_mut() {
            Some(last) if cut.from <= last.to || !said_between(last.to, cut.from) => {
                last.to = last.to.max(cut.to);
            }
            _ => joined.push(cut),
        }
    }
    if let Some(first) = joined.first_mut()
        && !said_between(moment.from, first.from)
    {
        first.from = moment.from;
    }
    if let Some(last) = joined.last_mut()
        && !said_between(last.to, moment.to)
    {
        last.to = moment.to;
    }
    joined
}

#[cfg(test)]
mod left_out_tests {
    use super::*;

    fn word(key: u32, from: f64, to: f64) -> ShownWord {
        ShownWord {
            key: editor_core::WordKey(key),
            start: Ticks::from_seconds(from),
            end: Ticks::from_seconds(to),
            text: "word".into(),
            fixed: false,
        }
    }

    fn span(from: f64, to: f64) -> Span {
        Span {
            from: Ticks::from_seconds(from),
            to: Ticks::from_seconds(to),
        }
    }

    #[test]
    fn lines_left_out_side_by_side_are_cut_as_one() {
        // Said: 0-1, 2-3 (left out), 3.2-4 (left out), 5-6, 7-8 (left out), then nothing to the end.
        let words = [
            word(1, 0.0, 1.0),
            word(2, 2.0, 3.0),
            word(3, 3.2, 4.0),
            word(4, 5.0, 6.0),
            word(5, 7.0, 8.0),
        ];
        let cuts = vec![span(6.8, 8.1), span(1.8, 3.1), span(3.1, 4.2)];
        assert_eq!(
            join_left_out(cuts, span(0.0, 9.0), &words),
            vec![span(1.8, 4.2), span(6.8, 9.0)]
        );
    }
}
