//! Animation, in Claude's words: a value that changes over time by keyframes (core's `Animation`).
//! `t.animate(id, {property, keys, over, brace})` for any property, `t.push(split, {beats})` for the
//! common shove of a dividing line, `t.animations(id)` to read them, `t.animate(id, {property, keys:false})`
//! to take one away. The maths (eases, the brace) is core's; this turns a script's words, times and
//! target values into `Keyframe`s with exact moments.

use editor_core::{AnimEase, AnimationId, Brace, Keyframe, Move, MoveKind, Property, Side, Target};

use super::*;

fn ease_of(v: Option<&Value>, default: AnimEase) -> Res<AnimEase> {
    Ok(match v.and_then(Value::as_str) {
        None => default,
        Some("hold") => AnimEase::Hold,
        Some("linear") => AnimEase::Linear,
        Some("soft") => AnimEase::Soft,
        Some("push") => AnimEase::Push,
        Some("overshoot") => AnimEase::Overshoot,
        Some("resist") => AnimEase::Resist,
        Some(other) => {
            return Err(bad(format!(
                "ease \"{other}\" is not known. Use hold, linear, soft, push, overshoot or resist."
            )));
        }
    })
}

fn side_of(s: &str) -> Option<Side> {
    Some(match s {
        "left" => Side::Left,
        "top" => Side::Top,
        "right" => Side::Right,
        "bottom" => Side::Bottom,
        _ => return None,
    })
}

/// `"divide"`, `"cell1.width"` (cell 1 is the second one, as in "i40.1"), `"cell0.crop_left"`, `"x"`, `"y"`,
/// `"size"`, `"turn"`, `"opacity"`, `"crop_left"`.
fn property_of(text: &str) -> Res<Property> {
    let wrong = || {
        bad(format!(
            "property \"{text}\" is not known. Use divide; cell0.x, cell1.y, cell1.width, cell0.height, cell1.round, cell0.crop_left (top, right, bottom); x, y, size, turn, opacity for a thing; crop_left (top, right, bottom) for a clip or picture."
        ))
    };
    if let Some(rest) = text.strip_prefix("cell") {
        let (n, what) = rest.split_once('.').ok_or_else(wrong)?;
        let n: u8 = n.parse().map_err(|_| wrong())?;
        return Ok(match what {
            "x" => Property::CellX(n),
            "y" => Property::CellY(n),
            "width" => Property::CellWidth(n),
            "height" => Property::CellHeight(n),
            "round" => Property::CellRound(n),
            other => Property::CellCrop(
                n,
                other
                    .strip_prefix("crop_")
                    .and_then(side_of)
                    .ok_or_else(wrong)?,
            ),
        });
    }
    Ok(match text {
        "divide" => Property::Divide,
        "x" => Property::PlaceX,
        "y" => Property::PlaceY,
        "size" => Property::Size,
        "turn" => Property::Turn,
        "opacity" => Property::Opacity,
        other => Property::Crop(
            other
                .strip_prefix("crop_")
                .and_then(side_of)
                .ok_or_else(wrong)?,
        ),
    })
}

fn target_of(v: &Value) -> Res<Target> {
    match v.as_str().and_then(|s| s.chars().next()) {
        Some('c') => Ok(Target::Clip(clip_id(v)?)),
        _ => Ok(Target::Item(item_id(v)?)),
    }
}

fn anim_id(v: &Value) -> Res<AnimationId> {
    id_number(v, 'a').map(AnimationId)
}

/// A time of the edit as "0:04.5".
fn at_text(t: &Timeline, frame: Frames) -> String {
    crate::loud::precise(frame.seconds(t.rate))
}

impl Session {
    /// A key's moment: where `spot` is, `over` seconds later, kept to the clip's own footage where it can so
    /// that it follows cuts; past the end of the clip it is a place on the timeline.
    fn later(&self, t: &Timeline, spot: &Spot, seconds: f64) -> Anchor {
        let at = spot.at + Ticks::from_seconds(seconds);
        match t.clip(spot.clip) {
            Some(c) if at < c.end(t.rate) => Anchor::Moment {
                clip: spot.clip,
                at,
            },
            _ => Anchor::Timeline(spot.frame + frames(seconds, t)),
        }
    }

    /// The exact moment of a beat: words on the edit, seconds on it, or `{clip, at}`. Several places for
    /// the words: those inside `range` and after `after`; of those still several, the one with the loudest
    /// stretch of sound after it (a yell).
    fn beat_spot(
        &mut self,
        tid: TimelineId,
        v: &Value,
        after: Option<Frames>,
        range: Option<(Frames, Frames)>,
        said: &mut Vec<String>,
    ) -> Res<Spot> {
        let words = matches!(v, Value::String(s) if !looks_like_time(s));
        if !words {
            return self.when(tid, v, &Pick::default(), None);
        }
        let t = self.timeline(tid)?;
        let layout = lay_out_main(&t);
        let phrase = v.as_str().unwrap_or("");
        let mut hits = self.found_on_edit(&t, &layout, phrase, None)?;
        hits.retain(|h| {
            after.is_none_or(|a| h.frame > a)
                && range.is_none_or(|(a, b)| h.frame >= a && h.frame < b)
        });
        match hits.len() {
            0 => Err(refused(
                "words_not_found",
                format!(
                    "\"{phrase}\" is not said in the stretch of this animation{}. Check with find().",
                    if after.is_some() {
                        " after the beat before"
                    } else {
                        ""
                    }
                ),
            )),
            1 => Ok(hits[0]),
            n => {
                let loud = |s: &Self, h: &Spot| -> u32 {
                    let Some(m) = t.clip(h.clip).and_then(Clip::media) else {
                        return 0;
                    };
                    let Some(speech) = s.speech(m) else { return 0 };
                    let a = (h.at.seconds() * 100.0) as usize;
                    speech
                        .loudness
                        .get(a..(a + 100).min(speech.loudness.len()))
                        .map_or(0, |p| p.iter().map(|l| u32::from(*l)).max().unwrap_or(0))
                };
                let best = hits
                    .iter()
                    .copied()
                    .max_by_key(|h| loud(self, h))
                    .unwrap_or(hits[0]);
                said.push(format!(
                    "\"{phrase}\" is said {n} times in the stretch: used {}, where the sound is loudest.",
                    at_text(&t, best.frame)
                ));
                Ok(best)
            }
        }
    }

    /// The braces named by `brace` (an item, a list, or `{item, strength, angle}`), pushed at `angle`.
    fn braces_of(&self, o: &Value) -> Res<Vec<Brace>> {
        let strength = seconds(o, "brace_strength").unwrap_or(1.0).clamp(0.0, 3.0) as f32;
        let angle = seconds(o, "angle").unwrap_or(0.0) as f32;
        let one = |v: &Value| -> Res<Brace> {
            if v.is_object() {
                Ok(Brace {
                    item: item_id(v.get("item").unwrap_or(&Value::Null))?,
                    strength: seconds(v, "strength")
                        .unwrap_or(f64::from(strength))
                        .clamp(0.0, 3.0) as f32,
                    angle: seconds(v, "angle").unwrap_or(f64::from(angle)) as f32,
                })
            } else {
                Ok(Brace {
                    item: item_id(v)?,
                    strength,
                    angle,
                })
            }
        };
        match o.get("brace") {
            None | Some(Value::Null) => Ok(Vec::new()),
            Some(Value::Array(list)) => list.iter().map(one).collect(),
            Some(v) => Ok(vec![one(v)?]),
        }
    }

    /// `t.animate(id, {property, keys, over, from, brace})`.
    ///
    /// `keys:[[when, value, ease], ...]` are taken as they are (several moments, each with its value). With
    /// `over:0.5` each is a push: the key before it holds the old value at the start, and the value arrives
    /// `over` seconds later, so only the beats and the values are given. `from` is the value before the first
    /// beat (0.5 for a divide). `keys:false` takes the animation away.
    pub(super) fn animate_property(
        &mut self,
        tid: TimelineId,
        id: &Value,
        o: &Value,
    ) -> Res<Value> {
        let target = target_of(id)?;
        let property = property_of(o.get("property").and_then(Value::as_str).unwrap_or(""))?;
        let t = self.timeline(tid)?;
        if matches!(o.get("keys"), Some(Value::Bool(false))) {
            let found = t
                .animations
                .iter()
                .find(|a| a.target == target && a.property == property)
                .map(|a| a.id);
            let Some(found) = found else {
                return Err(bad(
                    "There is no such animation to take away. t.animations() lists them.",
                ));
            };
            self.apply(Command::RemoveAnimation { animation: found })?;
            return Ok(json!(format!(
                "a{} taken away. Undo brings it back.",
                found.0
            )));
        }
        let list = o.get("keys").and_then(Value::as_array).filter(|l| !l.is_empty()).ok_or_else(|| {
            bad("t.animate(id, {property, keys:[[when, value, ease], ...]}): keys are moments (words said, seconds on the edit) with the value then. over:0.5 makes each a push of that many seconds. keys:false takes it away.")
        })?;
        let over = seconds(o, "over");
        let default_ease = ease_of(
            o.get("ease"),
            if over.is_some() {
                AnimEase::Resist
            } else {
                AnimEase::Soft
            },
        )?;
        let mut said = Vec::new();
        let mut keys: Vec<Keyframe> = Vec::new();
        let mut spots: Vec<(String, Frames)> = Vec::new();
        let mut before = o.get("from").and_then(Value::as_f64).map(|v| v as f32).or(
            if property == Property::Divide {
                Some(0.5)
            } else {
                None
            },
        );
        let mut last: Option<Frames> = None;
        for (n, k) in list.iter().enumerate() {
            let parts = k.as_array().filter(|p| p.len() >= 2).ok_or_else(|| {
                bad(format!(
                    "key {}: [when, value, ease]: [\"the cars\", 0.6, \"resist\"].",
                    n + 1
                ))
            })?;
            let value = parts[1]
                .as_f64()
                .ok_or_else(|| bad(format!("key {}: the value is a number.", n + 1)))?
                as f32;
            let ease = ease_of(parts.get(2), default_ease)?;
            let spot = self.beat_spot(tid, &parts[0], last, None, &mut said)?;
            last = Some(spot.frame);
            let label = parts[0]
                .as_str()
                .or_else(|| parts[0].get("label").and_then(Value::as_str))
                .unwrap_or("time")
                .to_string();
            spots.push((label, spot.frame));
            match over {
                Some(over) => {
                    let start = before.ok_or_else(|| {
                        bad("from: the value before the first beat, for example from: 1.")
                    })?;
                    keys.push(Keyframe {
                        at: spot.anchor(),
                        value: start,
                        ease: AnimEase::Linear,
                    });
                    keys.push(Keyframe {
                        at: self.later(&t, &spot, over),
                        value,
                        ease,
                    });
                    before = Some(value);
                }
                None => keys.push(Keyframe {
                    at: spot.anchor(),
                    value,
                    ease,
                }),
            }
        }
        let braces = self.braces_of(o)?;
        self.apply(Command::AddAnimation {
            timeline: tid,
            target,
            property,
            keys,
            braces,
        })?;
        let t = self.timeline(tid)?;
        let made = t
            .animations
            .iter()
            .find(|a| a.target == target && a.property == property)
            .map(|a| a.id);
        let mut out = json!({
            "animation": made.map(|a| format!("a{}", a.0)),
            "keys": spots.iter().map(|(w, f)| format!("{w} at {}", at_text(&t, *f))).collect::<Vec<_>>(),
        });
        if !said.is_empty() {
            out["notes"] = json!(said);
        }
        Ok(out)
    }

    /// `t.push(split, {beats:[[when, value], ...], ease, over, from, brace})`: the dividing line of a split of
    /// two cells pushed on each beat. Gives the times it used.
    pub(super) fn push(&mut self, tid: TimelineId, id: &Value, o: &Value) -> Res<Value> {
        let item = item_id(id)?;
        let t = self.timeline(tid)?;
        let range = lay_out(&t).item(item).map(|p| (p.from, p.to));
        let beats = o.get("beats").and_then(Value::as_array).filter(|b| !b.is_empty()).ok_or_else(|| {
            bad("t.push(\"i40\", {beats:[[\"the cars\", 0.6], [\"the Transformers\", 0.7]], ease:\"resist\", over:0.45, brace:\"i41\"}): each beat is the words (or the time) where the push starts, and the dividing line's value after it.")
        })?;
        // The beats are found one by one, in order, inside the split: an ambiguous word is the one that
        // is after the beat before and where it is loudest.
        let mut said = Vec::new();
        let (mut last, mut keys) = (None, Vec::new());
        for b in beats {
            let parts = b
                .as_array()
                .filter(|p| p.len() >= 2)
                .ok_or_else(|| bad("a beat is [when, value]: [\"the cars\", 0.6]."))?;
            let spot = self.beat_spot(tid, &parts[0], last, range, &mut said)?;
            last = Some(spot.frame);
            let label = parts[0].as_str().unwrap_or("time");
            keys.push(json!([{ "clip": format!("c{}", spot.clip.0), "at": spot.at.seconds(), "label": label }, parts[1], parts.get(2).cloned().unwrap_or(Value::Null)]));
        }
        let mut spec = json!({
            "property": "divide",
            "keys": keys,
            "over": seconds(o, "over").unwrap_or(0.5),
            "ease": o.get("ease").cloned().unwrap_or(json!("resist")),
        });
        for key in ["from", "brace", "angle", "brace_strength"] {
            if let Some(v) = o.get(key) {
                spec[key] = v.clone();
            }
        }
        let mut out = self.animate_property(tid, id, &spec)?;
        if !said.is_empty() {
            out["notes"] = json!(said);
        }
        Ok(out)
    }

    /// `t.animations("i40")`: the animations of a thing, or of the whole edit, in plain words.
    pub(super) fn animations_text(&mut self, tid: TimelineId, id: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let layout = lay_out(&t);
        let all: Vec<editor_core::animation::AnimationInfo> = if id.is_null() {
            t.animations
                .iter()
                .map(|a| editor_core::animation::describe(&t, &layout, a))
                .collect()
        } else {
            editor_core::animation::animations_of(&t, &layout, target_of(id)?)
        };
        if all.is_empty() {
            return Ok(json!(
                "No animations. t.animate(id, {property, keys}) or t.push(split, {beats}) makes one."
            ));
        }
        let lines: Vec<String> = all
            .iter()
            .map(|a| {
                let target = match a.target {
                    Target::Item(i) => format!("i{}", i.0),
                    Target::Clip(c) => format!("c{}", c.0),
                };
                let keys: Vec<String> = a
                    .keys
                    .iter()
                    .map(|(f, v, e)| {
                        format!(
                            "{} {:.3} {}",
                            at_text(&t, *f),
                            v,
                            format!("{e:?}").to_lowercase()
                        )
                    })
                    .collect();
                let braced = t
                    .animation(a.id)
                    .map(|x| {
                        x.braces
                            .iter()
                            .map(|b| format!("i{}", b.item.0))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                format!(
                    "a{} {} of {target}: {}{}",
                    a.id.0,
                    a.property,
                    keys.join(" | "),
                    if braced.is_empty() {
                        String::new()
                    } else {
                        format!(" | pushes {}", braced.join(", "))
                    }
                )
            })
            .collect();
        Ok(json!(lines))
    }

    /// Flinch moves: one for each time, knocked `away` ("left", "right" or degrees).
    pub(super) fn flinches(
        &mut self,
        tid: TimelineId,
        spec: &Value,
        strength: f32,
    ) -> Res<Vec<Move>> {
        let angle = match spec.get("away") {
            None | Some(Value::Null) => 0.0,
            Some(Value::String(s)) if s == "right" => 0.0,
            Some(Value::String(s)) if s == "left" => 180.0,
            Some(Value::String(s)) if s == "up" => 270.0,
            Some(Value::String(s)) if s == "down" => 90.0,
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) as f32,
            Some(other) => {
                return Err(bad(format!(
                    "away: left, right, up, down or degrees, not {other}."
                )));
            }
        };
        let times: Vec<Value> = match spec.get("at") {
            Some(Value::Array(l)) => l.clone(),
            Some(one) if !one.is_null() => vec![one.clone()],
            _ => {
                return Err(bad(
                    "flinch needs times: moves:[{kind:\"flinch\", at:[\"cars\", \"Transformers\"], away:\"left\", strength:1}].",
                ));
            }
        };
        let strength = seconds(spec, "strength").map_or(strength, |s| s.clamp(0.0, 3.0) as f32);
        let mut out = Vec::new();
        for at in times {
            let spot = self.when(tid, &at, &Pick::default(), None)?;
            out.push(Move {
                kind: MoveKind::Flinch,
                from: spot.anchor(),
                until: None,
                strength,
                speed: 1.0,
                angle,
            });
        }
        Ok(out)
    }
}

/// An animation's id, for `t.remove("a5")`.
pub(super) fn animation_ref(v: &Value) -> Option<AnimationId> {
    v.as_str()
        .filter(|s| s.starts_with('a'))
        .and_then(|_| anim_id(v).ok())
}
