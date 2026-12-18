//! C2 of CREATIVE.md: little characters Claude makes itself. `character()` makes or changes a project
//! character, `t.character` puts one on the picture, `t.prop` a small drawing such as a sweat drop,
//! `t.animate` gives moves and a face to what is already placed (also a picture the person brought in).
//! Core keeps the data (`Project::figures`, `What::Character`, `What::Prop`) and works out every frame.

use editor_core::{
    Bubble, BubbleKind, Expression, Eyes, Face, Figure, FigureId, FigurePart, FigureShape, Key,
    Move, MoveKind, PartTag, PropKind,
};

use super::*;

fn expression_of(v: &Value) -> Res<Expression> {
    Ok(match v.as_str().unwrap_or("") {
        "calm" => Expression::Calm,
        "happy" => Expression::Happy,
        "laugh" => Expression::Laugh,
        "scared" => Expression::Scared,
        "angry" => Expression::Angry,
        "sad" => Expression::Sad,
        "shocked" => Expression::Shocked,
        "dead" => Expression::Dead,
        other => {
            return Err(bad(format!(
                "face \"{other}\" is not known. Use calm, happy, laugh, scared, angry, sad, shocked or dead."
            )));
        }
    })
}

fn move_kind_of(s: &str) -> Res<MoveKind> {
    Ok(match s {
        "shake" => MoveKind::Shake,
        "bob" => MoveKind::Bob,
        "waddle" => MoveKind::Waddle,
        "bounce" => MoveKind::Bounce,
        "spin" => MoveKind::Spin,
        "sweat" => MoveKind::Sweat,
        "tears" => MoveKind::Tears,
        "steam" => MoveKind::Steam,
        "flinch" => MoveKind::Flinch,
        other => {
            return Err(bad(format!(
                "move \"{other}\" is not known. Use shake, bob, waddle, bounce, spin, sweat, tears, steam or flinch (flinch needs times)."
            )));
        }
    })
}

fn prop_kind_of(s: &str) -> Res<PropKind> {
    Ok(match s {
        "sweat" => PropKind::Sweat,
        "tear" => PropKind::Tear,
        "exclaim" => PropKind::Exclaim,
        "question" => PropKind::Question,
        "anger" => PropKind::Anger,
        "heart" => PropKind::Heart,
        "star" => PropKind::Star,
        "skull" => PropKind::Skull,
        "fire" => PropKind::Fire,
        "zzz" => PropKind::Zzz,
        other => {
            return Err(bad(format!(
                "prop \"{other}\" is not known. Use sweat, tear, exclaim, question, anger, heart, star, skull, fire or zzz."
            )));
        }
    })
}

fn tag_of(v: Option<&Value>) -> Res<PartTag> {
    Ok(match v.and_then(Value::as_str).unwrap_or("other") {
        "body" => PartTag::Body,
        "head" => PartTag::Head,
        "arm_left" => PartTag::ArmLeft,
        "arm_right" => PartTag::ArmRight,
        "leg_left" => PartTag::LegLeft,
        "leg_right" => PartTag::LegRight,
        "other" => PartTag::Other,
        other => {
            return Err(bad(format!(
                "part tag \"{other}\" is not known. Use body, head, arm_left, arm_right, leg_left, leg_right or other."
            )));
        }
    })
}

fn eyes_of(s: &str) -> Res<Eyes> {
    Ok(match s {
        "dots" => Eyes::Dots,
        "round" => Eyes::Round,
        "square" => Eyes::Square,
        "visor" => Eyes::Visor,
        other => {
            return Err(bad(format!(
                "eyes \"{other}\" is not known. Use dots, round, square or visor."
            )));
        }
    })
}

fn number(list: &[Value], n: usize, what: &str) -> Res<f32> {
    list.get(n)
        .and_then(Value::as_f64)
        .map(|x| x as f32)
        .ok_or_else(|| bad(format!("{what}: number {n} is missing or not a number.")))
}

/// One part: `["ellipse", x, y, w, h, "#colour", "tag"]`, `["rect", x, y, w, h, "#colour", "tag", round]`,
/// `["line", x1, y1, x2, y2, "#colour", "tag"]`, `["poly", [[x, y], ...], "#colour", "tag"]`. The
/// character's own square is -1 to 1 across and down (y down); a rect and an ellipse are given by their middle.
fn part_of(v: &Value) -> Res<FigurePart> {
    let l = v.as_array().filter(|l| !l.is_empty()).ok_or_else(|| {
        bad("A part is an array: [\"ellipse\", x, y, w, h, \"#colour\", \"tag\"], [\"rect\", x, y, w, h, \"#colour\", \"tag\", round], [\"line\", x1, y1, x2, y2, \"#colour\", \"tag\"] or [\"poly\", [[x, y], ...], \"#colour\", \"tag\"].")
    })?;
    let kind = l[0].as_str().unwrap_or("");
    let (shape, colour_at) = match kind {
        "ellipse" => (
            FigureShape::Ellipse {
                x: number(l, 1, "ellipse")?,
                y: number(l, 2, "ellipse")?,
                w: number(l, 3, "ellipse")?,
                h: number(l, 4, "ellipse")?,
            },
            5,
        ),
        "rect" => (
            FigureShape::Rect {
                x: number(l, 1, "rect")?,
                y: number(l, 2, "rect")?,
                w: number(l, 3, "rect")?,
                h: number(l, 4, "rect")?,
                round: l.get(7).and_then(Value::as_f64).unwrap_or(0.0) as f32,
            },
            5,
        ),
        "line" => (
            FigureShape::Line {
                x1: number(l, 1, "line")?,
                y1: number(l, 2, "line")?,
                x2: number(l, 3, "line")?,
                y2: number(l, 4, "line")?,
            },
            5,
        ),
        "poly" => {
            let points: Vec<(f32, f32)> = l
                .get(1)
                .and_then(Value::as_array)
                .map(|p| {
                    p.iter()
                        .filter_map(|xy| {
                            let xy = xy.as_array()?;
                            Some((xy.first()?.as_f64()? as f32, xy.get(1)?.as_f64()? as f32))
                        })
                        .collect()
                })
                .unwrap_or_default();
            if points.len() < 3 {
                return Err(bad(
                    "A poly needs at least 3 points: [\"poly\", [[x, y], [x, y], [x, y]], \"#colour\"].",
                ));
            }
            (FigureShape::Poly(points), 2)
        }
        other => {
            return Err(bad(format!(
                "part \"{other}\": use ellipse, rect, line or poly."
            )));
        }
    };
    let colour = l
        .get(colour_at)
        .and_then(Value::as_str)
        .unwrap_or("#888888")
        .to_string();
    check_colour("part colour", &colour)?;
    let tag = tag_of(l.get(colour_at + 1))?;
    let is_line = matches!(shape, FigureShape::Line { .. });
    Ok(FigurePart {
        shape,
        fill: (!is_line).then(|| colour.clone()),
        line: is_line.then_some(colour),
        width: if is_line { 0.09 } else { 0.06 },
        tag,
    })
}

fn default_face(eyes: Eyes) -> Face {
    Face {
        x: 0.0,
        y: -0.1,
        size: 0.6,
        eyes,
        colour: "#1a1a1a".into(),
    }
}

/// `"f3"`.
fn figure_ref(v: &Value) -> Option<FigureId> {
    let s = v.as_str()?;
    s.strip_prefix('f')?.parse().ok().map(FigureId)
}

impl Session {
    fn figure_named(&self, who: &str) -> Option<&Figure> {
        let figures = &self.draft.project.figures;
        figures
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(who))
            .or_else(|| figure_ref(&json!(who)).and_then(|id| figures.iter().find(|f| f.id == id)))
    }

    /// `character({name, like, colour, outline, eyes, face, parts, picture})` makes a project character,
    /// or changes the one of that name (or `id`). A character is made once and used by name all through the video.
    pub(crate) fn character_make(&mut self, o: &Value) -> Res<Value> {
        let existing = o
            .get("id")
            .and_then(figure_ref)
            .and_then(|id| self.draft.project.figures.iter().find(|f| f.id == id))
            .or_else(|| {
                o.get("name")
                    .and_then(Value::as_str)
                    .and_then(|n| self.figure_named(n))
            })
            .cloned();
        let name = o
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| existing.as_ref().map(|f| f.name.clone()))
            .ok_or_else(|| {
                bad("character({name, like:\"blob\", colour:\"#f28c28\"}): give it a name.")
            })?;
        // The same name in other letters is the same character, with the name it was given.
        let name = match &existing {
            Some(e) if e.name.eq_ignore_ascii_case(&name) => e.name.clone(),
            _ => name,
        };
        let like = o
            .get("like")
            .or_else(|| o.get("base"))
            .and_then(Value::as_str);
        let colour = o
            .get("colour")
            .or_else(|| o.get("color"))
            .and_then(Value::as_str);
        if let Some(c) = colour {
            check_colour("colour", c)?;
        }
        let extra: Vec<FigurePart> = match o.get("parts") {
            Some(Value::Array(list)) => list.iter().map(part_of).collect::<Res<_>>()?,
            Some(Value::Null) | None => Vec::new(),
            Some(_) => {
                return Err(bad(
                    "parts is a list of parts: [[\"ellipse\", x, y, w, h, \"#colour\", \"tag\"], ...].",
                ));
            }
        };
        let mut figure = match (like, &existing) {
            (Some(like), _) => {
                let mut f = Figure::built_in(like, colour).ok_or_else(|| {
                    bad(format!(
                        "like \"{like}\" is not a starting character. Use blob, bot, bean or block."
                    ))
                })?;
                f.id = existing.as_ref().map_or(FigureId(0), |e| e.id);
                f.parts.extend(extra.clone());
                f
            }
            (None, Some(e)) => {
                let mut f = e.clone();
                if o.get("parts").is_some() {
                    f.parts = extra.clone();
                }
                f
            }
            (None, None) => {
                if let Some(m) = o.get("picture") {
                    let mut f = Figure::from_picture(&name, media_id(m)?);
                    f.parts = extra.clone();
                    f
                } else if extra.is_empty() {
                    return Err(bad(
                        "A new character needs like:\"blob\" (or bot, bean, block), or parts, or a picture:\"m5\".",
                    ));
                } else {
                    Figure {
                        id: FigureId(0),
                        name: name.clone(),
                        parts: extra.clone(),
                        face: Some(default_face(Eyes::Dots)),
                        picture: None,
                        outline: Some("#1a1a1a".into()),
                    }
                }
            }
        };
        figure.name = name.clone();
        if let Some(m) = o.get("picture") {
            figure.picture = Some(media_id(m)?);
        }
        if let Some(e) = o.get("eyes").and_then(Value::as_str) {
            let eyes = eyes_of(e)?;
            figure.face.get_or_insert_with(|| default_face(eyes)).eyes = eyes;
        }
        if let Some(f) = o.get("face").filter(|f| f.is_object()) {
            let face = figure.face.get_or_insert_with(|| default_face(Eyes::Dots));
            face.x = seconds(f, "x").map_or(face.x, |x| x as f32);
            face.y = seconds(f, "y").map_or(face.y, |x| x as f32);
            face.size = seconds(f, "size").map_or(face.size, |x| x as f32);
            if let Some(c) = f.get("colour").and_then(Value::as_str) {
                check_colour("face colour", c)?;
                face.colour = c.to_string();
            }
        }
        match o.get("outline") {
            Some(Value::String(c)) => {
                check_colour("outline", c)?;
                figure.outline = Some(c.clone());
            }
            Some(Value::Bool(false)) => figure.outline = None,
            _ => {}
        }
        let changed = existing.is_some();
        if changed {
            self.apply(Command::ChangeFigure {
                figure: figure.clone(),
            })?;
        } else {
            self.apply(Command::AddFigure {
                figure: figure.clone(),
            })?;
        }
        let id = self
            .draft
            .project
            .figures
            .iter()
            .find(|f| f.name == name)
            .map_or(figure.id, |f| f.id);
        Ok(
            json!({ "id": format!("f{}", id.0), "name": name, "parts": figure.parts.len(), "made": if changed { "changed" } else { "new" } }),
        )
    }

    /// `characters()`: the project's own and the four to start from.
    pub(crate) fn characters_text(&self) -> Value {
        let project = &self.draft.project;
        let mut lines: Vec<String> = project
            .figures
            .iter()
            .map(|f| {
                let used: usize = project
                    .timelines
                    .iter()
                    .map(|t| {
                        t.items
                            .iter()
                            .filter(|i| matches!(i.what, What::Character { figure, .. } if figure == f.id))
                            .count()
                    })
                    .sum();
                let body = match f.picture {
                    Some(m) => format!("picture m{}", m.0),
                    None => format!("{} parts", f.parts.len()),
                };
                format!("f{} {} ({body}, used {used} times)", f.id.0, f.name)
            })
            .collect();
        if lines.is_empty() {
            lines.push("No characters of your own yet. character({name:\"Nervy\", like:\"blob\", colour:\"#f28c28\"}) makes one.".into());
        }
        lines.push("To start from: blob (round, little legs), bot (box body, antenna, visor), bean (tall, arms), block (blocky, stick arms and legs). t.character({who:\"blob\", ...}) uses one at once.".into());
        json!(lines)
    }

    /// `remove_character("f1")`: refused while it is used, unless `{with_uses:true}` takes the uses too.
    pub(crate) fn character_remove(&mut self, id: &Value, o: &Value) -> Res<Value> {
        let id = figure_ref(id)
            .ok_or_else(|| bad("remove_character(\"f1\"): characters() lists their ids."))?;
        self.apply(Command::RemoveFigure {
            figure: id,
            with_uses: o.get("with_uses").and_then(Value::as_bool) == Some(true),
        })?;
        Ok(json!("removed. Undo takes it back, and so can the person."))
    }

    /// Who is meant: "f1", a name, a starting character ("blob"), or a file ("m5": the person's own picture).
    fn figure_for(&mut self, who: &Value) -> Res<FigureId> {
        let text = who.as_str().unwrap_or("").trim().to_string();
        if text.is_empty() {
            return Err(bad(
                "t.character({who: \"Nervy\", at, for, x, y, size}): who is the name or id of a character; characters() lists them.",
            ));
        }
        if let Some(f) = self.figure_named(&text) {
            return Ok(f.id);
        }
        let made = if let Some(f) = Figure::built_in(&text, None) {
            f
        } else if text.starts_with('m') && text[1..].chars().all(|c| c.is_ascii_digit()) {
            let media = media_id(who)?;
            let name = self.media(media)?.name.clone();
            let name = name
                .rsplit_once('.')
                .map_or(name.clone(), |p| p.0.to_string());
            Figure::from_picture(&name, media)
        } else {
            return Err(bad(format!(
                "There is no character \"{text}\". characters() lists them; character({{name:\"{text}\", like:\"blob\"}}) makes one."
            )));
        };
        let name = made.name.clone();
        self.apply(Command::AddFigure { figure: made })?;
        self.draft
            .project
            .figures
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.id)
            .ok_or_else(|| refused("not_made", "The character was not made."))
    }

    fn moves_of(&mut self, tid: TimelineId, o: &Value, start: Anchor) -> Res<Vec<Move>> {
        let strength = seconds(o, "strength").unwrap_or(1.0).clamp(0.0, 3.0) as f32;
        let mut out = Vec::new();
        for m in o
            .get("moves")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            match m {
                // moves:["flinch"] with at:[times] (and away, strength) on t.animate: one knock for each time.
                Value::String(s) if s == "flinch" => {
                    let spec = json!({ "at": o.get("at").cloned().unwrap_or(Value::Null), "away": o.get("away").cloned().unwrap_or(Value::Null) });
                    let times = spec.get("at").is_some_and(Value::is_array);
                    if !times {
                        return Err(bad(
                            "flinch needs times: t.animate(id, {moves:[\"flinch\"], at:[\"cars\", \"Transformers\"], away:\"left\"}), or moves:[{kind:\"flinch\", at:[...]}].",
                        ));
                    }
                    out.extend(self.flinches(tid, &spec, strength)?);
                }
                Value::Object(_) if m.get("kind").or_else(|| m.get("move")).and_then(Value::as_str) == Some("flinch") => {
                    out.extend(self.flinches(tid, m, strength)?);
                }
                Value::String(s) => out.push(Move {
                    speed: 1.0,
                    angle: 0.0,
                    kind: move_kind_of(s)?,
                    from: start,
                    until: None,
                    strength,
                }),
                Value::Object(_) => {
                    let kind = move_kind_of(
                        m.get("kind")
                            .or_else(|| m.get("move"))
                            .and_then(Value::as_str)
                            .unwrap_or(""),
                    )?;
                    let from = match m.get("at") {
                        Some(at) => self.when(tid, at, &pick(o)?, None)?.anchor(),
                        None => start,
                    };
                    let until = match m.get("until") {
                        Some(u) => Some(self.when(tid, u, &Pick::default(), None)?.anchor()),
                        None => None,
                    };
                    out.push(Move {
                        speed: seconds(m, "speed").map_or(1.0, |s| s.clamp(0.25, 4.0) as f32),
                        kind,
                        from,
                        until,
                        angle: 0.0,
                        strength: seconds(m, "strength")
                            .map_or(strength, |s| s.clamp(0.0, 3.0) as f32),
                    });
                }
                _ => {
                    return Err(bad(
                        "moves: [\"shake\", \"sweat\"], or [{kind:\"shake\", at:\"words\", until:\"words\", strength:2}].",
                    ));
                }
            }
        }
        Ok(out)
    }

    fn faces_of(&mut self, tid: TimelineId, o: &Value) -> Res<Vec<(Anchor, Expression)>> {
        let mut out = Vec::new();
        for pair in o
            .get("faces")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let l = pair.as_array().filter(|l| l.len() == 2).ok_or_else(|| {
                bad("faces: [[\"words or time\", \"dead\"], ...]: from that moment on, that face.")
            })?;
            out.push((
                self.when(tid, &l[0], &pick(o)?, None)?.anchor(),
                expression_of(&l[1])?,
            ));
        }
        Ok(out)
    }

    fn bubble_of(&mut self, tid: TimelineId, o: &Value, start: Anchor) -> Res<Option<Bubble>> {
        let t = self.timeline(tid)?;
        let Some(say) = o
            .get("says")
            .or_else(|| o.get("say"))
            .filter(|v| !v.is_null() && **v != Value::Bool(false))
        else {
            return Ok(None);
        };
        let (text, spec) = match say {
            Value::String(s) => (s.clone(), &Value::Null),
            other => (
                other
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                other,
            ),
        };
        if text.trim().is_empty() {
            return Err(bad(
                "says: the words of the bubble: says:\"not the database...\" or says:{text, at, for, kind:\"talk|think|shout\"}.",
            ));
        }
        let from = match spec.get("at") {
            Some(at) => self.when(tid, at, &pick(o)?, None)?.anchor(),
            None => start,
        };
        let kind = match spec.get("kind").and_then(Value::as_str).unwrap_or("talk") {
            "talk" => BubbleKind::Talk,
            "think" => BubbleKind::Think,
            "shout" => BubbleKind::Shout,
            other => {
                return Err(bad(format!(
                    "says.kind \"{other}\": use talk, think or shout."
                )));
            }
        };
        let length = frames(seconds(spec, "for").unwrap_or(2.5), &t).max(Frames(1));
        Ok(Some(Bubble {
            text,
            from,
            length,
            kind,
        }))
    }

    /// `path:[{at, x, y, size, turn}]` (seconds into it), or `walk:{from:[x,y], to:[x,y]}` over its whole length.
    fn path_of(&self, o: &Value, size: f32, seconds_long: f64, t: &Timeline) -> Res<Vec<Key>> {
        if o.get("path").is_some() && o.get("walk").is_some() {
            return Err(bad("Give path or walk, not both."));
        }
        if let Some(w) = o.get("walk").filter(|w| !w.is_null()) {
            let pt = |k: &str| -> Res<(f32, f32)> {
                let a = w
                    .get(k)
                    .and_then(Value::as_array)
                    .filter(|a| a.len() == 2)
                    .ok_or_else(|| {
                        bad("walk: {from:[x, y], to:[x, y]}, as parts of the frame (it may start or end outside: -0.2 or 1.2).")
                    })?;
                Ok((
                    a[0].as_f64().unwrap_or(0.5) as f32,
                    a[1].as_f64().unwrap_or(0.5) as f32,
                ))
            };
            let (a, b) = (pt("from")?, pt("to")?);
            let end = frames(seconds_long, t).max(Frames(1));
            return Ok(vec![
                Key {
                    at: Frames::ZERO,
                    x: a.0,
                    y: a.1,
                    size,
                    turn: 0.0,
                },
                Key {
                    at: end,
                    x: b.0,
                    y: b.1,
                    size,
                    turn: 0.0,
                },
            ]);
        }
        let mut keys = Vec::new();
        for k in o
            .get("path")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let get = |name: &str, n: usize| -> Option<f64> {
                match k {
                    Value::Array(l) => l.get(n).and_then(Value::as_f64),
                    other => other.get(name).and_then(Value::as_f64),
                }
            };
            let at = get("at", 0).ok_or_else(|| {
                bad("path: [{at: seconds, x, y, size, turn}, ...] or [[seconds, x, y, size], ...].")
            })?;
            keys.push(Key {
                at: frames(at, t),
                x: get("x", 1).unwrap_or(0.5) as f32,
                y: get("y", 2).unwrap_or(0.5) as f32,
                size: get("size", 3).map_or(size, |s| s as f32),
                turn: get("turn", 4).unwrap_or(0.0) as f32,
            });
        }
        keys.sort_by_key(|k| k.at);
        Ok(keys)
    }

    /// `t.character({who, at, until|for, x, y, size, face, faces, moves, strength, walk|path, says, flip, enter, leave, in})`.
    pub(super) fn character_put(&mut self, tid: TimelineId, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let figure = self.figure_for(
            o.get("who")
                .or_else(|| o.get("character"))
                .unwrap_or(&Value::Null),
        )?;
        let inside = self.cell_of(tid, o)?;
        let (spot, end) = self.timing(tid, o, 3.0)?;
        let start = spot.anchor();
        let cell = inside.is_some();
        let size = seconds(o, "size").unwrap_or(if cell { 0.6 } else { 0.25 }) as f32;
        let (x, y) = match o.get("where").and_then(Value::as_array) {
            Some(w) if w.len() == 2 => (w[0].as_f64().unwrap_or(0.5), w[1].as_f64().unwrap_or(0.6)),
            _ => (
                seconds(o, "x").unwrap_or(if cell { 0.5 } else { 0.8 }),
                seconds(o, "y").unwrap_or(if cell { 0.6 } else { 0.7 }),
            ),
        };
        let mut moves = self.moves_of(tid, o, start)?;
        if o.get("walk").is_some() && !moves.iter().any(|m| m.kind == MoveKind::Waddle) {
            moves.push(Move {
                    speed: 1.0,
                    angle: 0.0,
                kind: MoveKind::Waddle,
                from: start,
                until: None,
                strength: 1.0,
            });
        }
        let what = What::Character {
            figure,
            place: Place {
                x: x as f32,
                y: y as f32,
                width: size,
                turn: seconds(o, "turn").unwrap_or(0.0) as f32,
                opacity: 1.0,
            },
            flip: o.get("flip").and_then(Value::as_bool) == Some(true),
            face: o
                .get("face")
                .map(expression_of)
                .transpose()?
                .unwrap_or_default(),
            faces: self.faces_of(tid, o)?,
            moves,
            path: Vec::new(),
            say: self.bubble_of(tid, o, start)?,
            enter: motion(o, "enter", &t)?,
            leave: motion(o, "leave", &t)?,
        };
        let id = self.put_item_in(tid, LaneKind::Overlay, what, start, end, inside)?;
        // A walk or path is in seconds of the thing's own time, which is known only now.
        if o.get("walk").is_some() || o.get("path").is_some() {
            let t = self.timeline(tid)?;
            let mut item = t
                .item(id)
                .cloned()
                .ok_or_else(|| refused("not_made", "It was not added."))?;
            let long = item_seconds(&t, &item);
            let keys = self.path_of(o, size, long, &t)?;
            if let What::Character { path, .. } = &mut item.what {
                *path = keys;
            }
            self.apply(Command::ChangeItem { item })?;
        }
        let name = self
            .draft
            .project
            .figures
            .iter()
            .find(|f| f.id == figure)
            .map_or(String::new(), |f| f.name.clone());
        let mut out =
            json!({ "item": format!("i{}", id.0), "who": format!("f{} {name}", figure.0) });
        if let Some((s, n)) = inside {
            out["in"] = json!(format!("i{}.{n}", s.0));
        }
        Ok(out)
    }

    /// `t.prop({kind, at, for, x, y, size, on:"i12", moves, in})`: a sweat drop, an exclamation mark... `on`
    /// puts it beside a thing already placed, in the same cell.
    pub(super) fn prop_put(&mut self, tid: TimelineId, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let kind = prop_kind_of(
            o.get("kind")
                .or_else(|| o.get("what"))
                .and_then(Value::as_str)
                .unwrap_or(""),
        )?;
        let mut inside = self.cell_of(tid, o)?;
        let (mut x, mut y, size) = (
            seconds(o, "x").unwrap_or(0.5),
            seconds(o, "y").unwrap_or(0.3),
            seconds(o, "size").unwrap_or(0.12),
        );
        if let Some(w) = o
            .get("where")
            .and_then(Value::as_array)
            .filter(|w| w.len() == 2)
        {
            (x, y) = (w[0].as_f64().unwrap_or(x), w[1].as_f64().unwrap_or(y));
        }
        if let Some(on) = o.get("on") {
            let target = t
                .item(item_id(on)?)
                .ok_or_else(|| bad("on: there is no such thing. t.items() lists them."))?;
            let place = match &target.what {
                What::Character { place, .. }
                | What::Picture { place, .. }
                | What::Prop { place, .. } => *place,
                _ => {
                    return Err(bad(
                        "on: a character, picture or prop. t.items() lists them.",
                    ));
                }
            };
            // Up and to the side of its middle, in the cell it stands in.
            x = f64::from(place.x) + f64::from(place.width) * 0.35;
            y = f64::from(place.y) - f64::from(place.width) * 0.5;
            if inside.is_none() {
                inside = target.inside;
            }
        }
        let (spot, end) = self.timing(tid, o, 2.0)?;
        let start = spot.anchor();
        let what = What::Prop {
            kind,
            place: Place {
                x: x as f32,
                y: y as f32,
                width: size as f32,
                turn: 0.0,
                opacity: 1.0,
            },
            moves: self.moves_of(tid, o, start)?,
            enter: motion(o, "enter", &t)?,
            leave: motion(o, "leave", &t)?,
        };
        let id = self.put_item_in(tid, LaneKind::Overlay, what, start, end, inside)?;
        Ok(json!({ "item": format!("i{}", id.0) }))
    }

    /// `t.animate("i12", {moves, face, faces, strength, walk, path, says, x, y, size, flip, replace})`: gives
    /// moves and a face to a character, a prop or a picture already placed, including one the person brought.
    pub(super) fn animate(&mut self, tid: TimelineId, id: &Value, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let id = item_id(id)?;
        let mut item = t.item(id).cloned().ok_or_else(|| {
            refused(
                "no_such_item",
                format!("There is no thing i{}. t.items() lists them.", id.0),
            )
        })?;
        let start = item.start;
        let new_moves = self.moves_of(tid, o, start)?;
        let long = item_seconds(&t, &item);
        let faces = self.faces_of(tid, o)?;
        let bubble = self.bubble_of(tid, o, start)?;
        let face = o.get("face").map(expression_of).transpose()?;
        let eyes = o
            .get("eyes")
            .and_then(Value::as_str)
            .map(eyes_of)
            .transpose()?;
        let replace = o.get("replace").and_then(Value::as_bool) == Some(true);
        let relocate = |place: &mut Place| {
            if let Some(x) = seconds(o, "x") {
                place.x = x as f32;
            }
            if let Some(y) = seconds(o, "y") {
                place.y = y as f32;
            }
            if let Some(s) = seconds(o, "size") {
                place.width = s as f32;
            }
        };
        let walks = o.get("walk").is_some();
        let moving = walks || o.get("path").is_some();
        let kind = match &mut item.what {
            What::Character {
                place,
                flip,
                face: f,
                faces: fs,
                moves,
                path,
                say,
                ..
            } => {
                relocate(place);
                if let Some(v) = o.get("flip").and_then(Value::as_bool) {
                    *flip = v;
                }
                if let Some(x) = face {
                    *f = x;
                }
                fs.extend(faces);
                if replace {
                    moves.clear();
                }
                moves.extend(new_moves);
                if moving {
                    *path = self.path_of(o, place.width, long, &t)?;
                    if walks && !moves.iter().any(|m| m.kind == MoveKind::Waddle) {
                        moves.push(Move {
                    speed: 1.0,
                    angle: 0.0,
                            kind: MoveKind::Waddle,
                            from: start,
                            until: None,
                            strength: 1.0,
                        });
                    }
                }
                if bubble.is_some() {
                    *say = bubble;
                } else if matches!(o.get("says"), Some(Value::Bool(false) | Value::Null))
                    || matches!(o.get("say"), Some(Value::Bool(false) | Value::Null))
                {
                    // says:false (or null) takes the words away.
                    *say = None;
                }
                "character"
            }
            What::Picture {
                place,
                moves,
                path,
                face: f,
                ..
            } => {
                relocate(place);
                if replace {
                    moves.clear();
                }
                moves.extend(new_moves);
                if moving {
                    *path = self.path_of(o, place.width, long, &t)?;
                }
                // A face on top of the picture: googly eyes on a logo.
                if face.is_some() || eyes.is_some() {
                    let mut now = f
                        .take()
                        .unwrap_or((default_face(Eyes::Round), Expression::Calm));
                    if let Some(e) = eyes {
                        now.0.eyes = e;
                    }
                    if let Some(x) = face {
                        now.1 = x;
                    }
                    *f = Some(now);
                }
                "picture"
            }
            What::Prop { place, moves, .. } => {
                relocate(place);
                if replace {
                    moves.clear();
                }
                moves.extend(new_moves);
                "prop"
            }
            _ => {
                return Err(bad(format!(
                    "i{} is not a character, picture or prop. t.items() lists them.",
                    id.0
                )));
            }
        };
        self.apply(Command::ChangeItem { item })?;
        Ok(json!(format!(
            "i{} ({kind}) changed. t.items() shows it.",
            id.0
        )))
    }
}

fn move_name(k: MoveKind) -> &'static str {
    match k {
        MoveKind::Shake => "shake",
        MoveKind::Bob => "bob",
        MoveKind::Waddle => "waddle",
        MoveKind::Bounce => "bounce",
        MoveKind::Spin => "spin",
        MoveKind::Sweat => "sweat",
        MoveKind::Tears => "tears",
        MoveKind::Steam => "steam",
        MoveKind::Flinch => "flinch",
        MoveKind::Brace => "brace",
    }
}

fn face_name(e: Expression) -> String {
    format!("{e:?}").to_lowercase()
}

/// Characters and props in plain words for `t.items()`; None for everything else.
pub(super) fn describe_character(figures: &[Figure], what: &What) -> Option<String> {
    let moves = |m: &[Move]| {
        if m.is_empty() {
            String::new()
        } else {
            format!(
                ", moves {}",
                m.iter()
                    .map(|m| move_name(m.kind))
                    .collect::<Vec<_>>()
                    .join("+")
            )
        }
    };
    match what {
        What::Character {
            figure,
            place,
            face,
            faces,
            moves: m,
            path,
            say,
            flip,
            ..
        } => {
            let name = figures
                .iter()
                .find(|f| f.id == *figure)
                .map_or("?", |f| f.name.as_str());
            let mut s = format!(
                "character {name} (f{}) at {:.2},{:.2} size {:.2}, face {}",
                figure.0,
                place.x,
                place.y,
                place.width,
                face_name(*face)
            );
            if !faces.is_empty() {
                s.push_str(&format!(
                    " (changes to {})",
                    faces
                        .iter()
                        .map(|f| face_name(f.1))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            s.push_str(&moves(m));
            if path.len() >= 2 {
                s.push_str(&format!(
                    ", walks {:.2},{:.2} to {:.2},{:.2}",
                    path[0].x,
                    path[0].y,
                    path[path.len() - 1].x,
                    path[path.len() - 1].y
                ));
            }
            if let Some(b) = say {
                s.push_str(&format!(", says \"{}\"", b.text));
            }
            if *flip {
                s.push_str(", turned round");
            }
            Some(s)
        }
        What::Prop {
            kind,
            place,
            moves: m,
            ..
        } => Some(format!(
            "prop {} at {:.2},{:.2} size {:.2}{}",
            format!("{kind:?}").to_lowercase(),
            place.x,
            place.y,
            place.width,
            moves(m)
        )),
        What::Picture {
            media,
            moves: m,
            face,
            path,
            ..
        } if !m.is_empty() || face.is_some() || !path.is_empty() => Some(format!(
            "picture m{}{}{}",
            media.0,
            moves(m),
            face.as_ref()
                .map_or(String::new(), |f| format!(", face {}", face_name(f.1)))
        )),
        _ => None,
    }
}
