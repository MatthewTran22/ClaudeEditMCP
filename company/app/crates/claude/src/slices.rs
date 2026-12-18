//! Slices for Claude: list the moments, keep or drop them, show one to the person, and tell Claude
//! what the person is watching and what comes next. See SLICES.md. The rules about a good slice are core's.

use std::time::{Duration, Instant};

use editor_core::words::clock;
use editor_core::{
    Command, Frames, Slice, SliceChange, SliceId, SliceState, Ticks, Timeline, TimelineId, What,
    lay_out, refused,
};
use editor_engine::Open;
use editor_messages::{Event, PreviewState};
use serde_json::{Value, json};

use crate::host::*;
use crate::store;

/// Fewer than this and a script that lists moments is probably a mistake; more is too much to choose from.
const MOST_NEW_SLICES: usize = 60;
/// At most this many pictures in `t.look({slice})`.
const MOST_PICTURES: usize = 6;
/// How long `t.show` waits for a preview to be playable.
const PREVIEW_WAIT: Duration = Duration::from_secs(60);

pub fn slice_id(v: &Value) -> Res<SliceId> {
    id_number(v, 's').map(SliceId)
}

pub fn state_word(state: SliceState) -> &'static str {
    match state {
        SliceState::Idea => "idea",
        SliceState::Kept => "kept",
        SliceState::Draft => "draft",
        SliceState::Good => "good",
        SliceState::Dropped => "dropped",
    }
}

/// `s3 "the 80 nuggets order"`
pub fn named(s: &Slice) -> String {
    format!("s{} \"{}\"", s.id.0, s.name)
}

/// "6 of 12 good". Dropped ones are not counted: they are out of the video.
fn progress(t: &Timeline) -> String {
    let wanted = t
        .slices
        .iter()
        .filter(|s| s.state != SliceState::Dropped)
        .count();
    let good = t
        .slices
        .iter()
        .filter(|s| s.state == SliceState::Good)
        .count();
    let dropped = t.slices.len() - wanted;
    if dropped > 0 {
        format!("{good} of {wanted} good, {dropped} dropped")
    } else {
        format!("{good} of {wanted} good")
    }
}

/// "0:40:00": always hours, so that a stretch of a long recording reads the same everywhere.
pub(crate) fn hours(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn one_or_many(v: &Value, what: &str) -> Res<Vec<Value>> {
    match v {
        Value::Array(list) if !list.is_empty() => Ok(list.clone()),
        Value::String(_) | Value::Number(_) => Ok(vec![v.clone()]),
        _ => Err(bad(format!(
            "{what}: give slice ids, like [\"s1\", \"s4\"]."
        ))),
    }
}

/// Which entry of a list went wrong, so that Claude can fix that one.
fn about_entry(n: usize, name: &str, mut problem: editor_core::Refused) -> editor_core::Refused {
    problem.message = format!(
        "Slice {} \"{name}\": {} Nothing was changed.",
        n + 1,
        problem.message
    );
    problem
}

impl Session {
    pub fn slice_call(&mut self, method: &str, tid: TimelineId, args: &[Value]) -> Res<Value> {
        let arg = |n: usize| args.get(n).unwrap_or(&Value::Null);
        match method {
            "slices" => match arg(0) {
                Value::Null => self.list_slices(tid),
                Value::Array(list) => self.add_slices(tid, list),
                _ => Err(bad(
                    "t.slices() lists them. t.slices([{name, why, m, from, to}]) adds moments.",
                )),
            },
            "keep" | "drop" | "good" | "open_again" => self.change_states(tid, method, arg(0)),
            "order" => self.order_slices(tid, arg(0)),
            "show" => self.show_slice(tid, arg(0)),
            "look" => self.look_edit(tid, arg(0)),
            _ => unreachable!("edits.rs sends only these here"),
        }
    }

    pub(crate) fn slice_of(&self, t: &Timeline, v: &Value) -> Res<Slice> {
        let id = slice_id(v)?;
        t.slice(id).cloned().ok_or_else(|| {
            refused(
                "no_such_slice",
                format!(
                    "There is no slice s{} in {}. t.slices() lists them.",
                    id.0, t.name
                ),
            )
        })
    }

    /// One line per slice: id, name, state, length or where in the recording, and why.
    fn list_slices(&mut self, tid: TimelineId) -> Res<Value> {
        let t = self.timeline(tid)?;
        if t.slices.is_empty() {
            return Ok(json!(
                "No slices yet. Read the whole recording with words(), then list the moments with t.slices([{name, why, m, from, to}]). guide(\"story\") says how to choose."
            ));
        }
        let layout = lay_out(&t);
        let mut lines = vec![progress(&t)];
        for s in &t.slices {
            let size = match (layout.slice(&t, s.id), s.source) {
                (Some(stretch), _) => clock(Ticks::from_seconds(
                    (stretch.to - stretch.from).seconds(t.rate),
                )),
                (None, Some((m, span))) => {
                    format!("m{} {} to {}", m.0, clock(span.from), clock(span.to))
                }
                (None, None) => "no footage yet".to_string(),
            };
            lines.push(format!(
                "{} | {} | {size} | {}",
                named(s),
                state_word(s.state),
                s.why
            ));
        }
        Ok(json!(lines))
    }

    /// Lists moments as ideas. Words or times, like `t.add`.
    fn add_slices(&mut self, tid: TimelineId, list: &[Value]) -> Res<Value> {
        if list.is_empty() || list.len() > MOST_NEW_SLICES {
            return Err(bad(format!(
                "t.slices([...]): between 1 and {MOST_NEW_SLICES} moments in one call."
            )));
        }
        let mut slices = Vec::new();
        let mut media_used = Vec::new();
        for (n, entry) in list.iter().enumerate() {
            let name = entry
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    bad(format!(
                        "Slice {}: give it a name, the way a friend would say it (\"the 80 nuggets order\"). Nothing was changed.",
                        n + 1
                    ))
                })?
                .to_string();
            let why = entry
                .get("why")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let long = why.chars().count();
            if long > Slice::LONGEST_WHY {
                return Err(bad(format!(
                    "Slice {} \"{name}\": why is {long} characters, at most {} are allowed. Say it in one line. Nothing was changed.",
                    n + 1,
                    Slice::LONGEST_WHY
                )));
            }
            let source = match (entry.get("m"), entry.get("from"), entry.get("to")) {
                (Some(m), Some(_), Some(_)) => {
                    let m = media_id(m).map_err(|e| about_entry(n, &name, e))?;
                    let length = self
                        .media(m)
                        .map_err(|e| about_entry(n, &name, e))?
                        .kind
                        .length()
                        .ok_or_else(|| {
                            bad(format!(
                                "Slice {} \"{name}\": m{} has no length: use a video.",
                                n + 1,
                                m.0
                            ))
                        })?;
                    let span = self
                        .moment(m, length, entry)
                        .map_err(|e| about_entry(n, &name, e))?;
                    media_used.push(m);
                    Some((m, span))
                }
                (None, None, None) => None,
                _ => {
                    return Err(bad(format!(
                        "Slice {} \"{name}\": give m, from and to together (or none of them, to add the footage later). Nothing was changed.",
                        n + 1
                    )));
                }
            };
            slices.push(Slice {
                // The real number is given by the project.
                id: SliceId(0),
                name,
                why,
                source,
                state: SliceState::Idea,
                by_hand: Vec::new(),
            });
        }
        let count = slices.len();
        self.apply(Command::AddSlices {
            timeline: tid,
            slices,
        })?;
        let t = self.timeline(tid)?;
        let added: Vec<String> = t.slices[t.slices.len().saturating_sub(count)..]
            .iter()
            .map(|s| match s.source {
                Some((m, span)) => format!(
                    "{} | m{} {} to {} | {}",
                    named(s),
                    m.0,
                    clock(span.from),
                    clock(span.to),
                    s.why
                ),
                None => format!("{} | {}", named(s), s.why),
            })
            .collect();
        let mut out = json!({ "added": added, "progress": progress(&t) });
        if let Some(note) = self.not_read_note(&media_used) {
            out["not read yet"] = json!(note);
        }
        Ok(out)
    }

    /// A nudge, never a refusal: what of the recordings has not been read with `words`.
    fn not_read_note(&self, used: &[editor_core::MediaId]) -> Option<String> {
        let videos: Vec<_> = self
            .draft
            .project
            .media
            .iter()
            .filter(|m| {
                m.kind.has_sound() && matches!(m.kind, editor_core::MediaKind::Video { .. })
            })
            .filter(|m| used.is_empty() || used.contains(&m.id))
            .collect();
        let mut parts = Vec::new();
        for m in &videos {
            let length = m.kind.length().map_or(0.0, Ticks::seconds);
            let gaps = store::not_read(&self.reads, m.id.0, length);
            if gaps.is_empty() {
                continue;
            }
            let says: Vec<String> = gaps
                .iter()
                .map(|(a, b)| format!("{} to {}", hours(*a), hours(*b)))
                .collect();
            let which = if videos.len() > 1 {
                format!("m{} ", m.id.0)
            } else {
                String::new()
            };
            parts.push(format!("{which}{}", says.join(", ")));
        }
        if parts.is_empty() {
            return None;
        }
        Some(format!(
            "{}. Good moments may be there. Read it with words(m, from, to), then list more.",
            parts.join("; ")
        ))
    }

    /// keep, drop, good, open_again.
    fn change_states(&mut self, tid: TimelineId, verb: &str, ids: &Value) -> Res<Value> {
        let mut lines = Vec::new();
        for id in one_or_many(ids, &format!("t.{verb}"))? {
            let t = self.timeline(tid)?;
            let s = self.slice_of(&t, &id)?;
            let has_clips = t.main.iter().any(|c| c.slice == Some(s.id));
            let next = match (verb, s.state) {
                ("keep", SliceState::Idea | SliceState::Dropped) => {
                    // Keeping a dropped slice brings its clips back, so it has an edit again.
                    Some(if has_clips {
                        SliceState::Draft
                    } else {
                        SliceState::Kept
                    })
                }
                ("drop", state) if state != SliceState::Dropped => Some(SliceState::Dropped),
                ("good", SliceState::Draft) => Some(SliceState::Good),
                ("good", SliceState::Good) | ("open_again", SliceState::Draft) => None,
                ("good", _) => {
                    return Err(bad(format!(
                        "{} has no edit yet, so it cannot be good. Put it in with t.add(m, {{slice:\"s{}\"}}), t.show(\"s{}\"), and mark it good only when the person says so in chat. Nothing was changed.",
                        named(&s),
                        s.id.0,
                        s.id.0
                    )));
                }
                ("open_again", SliceState::Good) => Some(SliceState::Draft),
                _ => None,
            };
            let Some(state) = next else {
                lines.push(format!("{} is {} already.", named(&s), state_word(s.state)));
                continue;
            };
            let made = self.apply(Command::ChangeSlice {
                slice: s.id,
                to: SliceChange {
                    state: Some(state),
                    ..SliceChange::default()
                },
            })?;
            // Core has the last word: a kept slice whose clips are all gone is kept, not a draft.
            let now = self
                .timeline(tid)?
                .slice(s.id)
                .map_or(state, |now| now.state);
            lines.push(format!("{} is now {}.", named(&s), state_word(now)));
            lines.extend(made.left_alone);
            if now == SliceState::Good && !self.post.iter().any(|p| matches!(p, Post::Kept)) {
                self.post.push(Post::Kept);
            }
        }
        let t = self.timeline(tid)?;
        lines.push(progress(&t));
        Ok(json!(lines))
    }

    /// The slices named go first, in that order; the others follow in the order they had.
    fn order_slices(&mut self, tid: TimelineId, ids: &Value) -> Res<Value> {
        let Value::Array(list) = ids else {
            return Err(bad(
                "t.order([\"s4\", \"s1\", ...]): the slices in the order they should play.",
            ));
        };
        let t = self.timeline(tid)?;
        let mut wanted: Vec<SliceId> = Vec::new();
        for v in list {
            let s = self.slice_of(&t, v)?;
            if wanted.contains(&s.id) {
                return Err(bad(format!(
                    "s{} is named twice in t.order. Nothing was changed.",
                    s.id.0
                )));
            }
            wanted.push(s.id);
        }
        let mut notes = Vec::new();
        let mut after = None;
        for id in &wanted {
            let made = self.apply(Command::MoveSlice { slice: *id, after })?;
            notes.extend(made.left_alone);
            after = Some(*id);
        }
        let t = self.timeline(tid)?;
        let mut out: Vec<String> = t.slices.iter().map(named).collect();
        out.extend(notes);
        Ok(json!(out))
    }

    /// `t.show("s3")` or `t.show()`: made and put in front of the person after the script is saved.
    fn show_slice(&mut self, tid: TimelineId, which: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let layout = lay_out(&t);
        let slice = if which.is_null() {
            if layout.clips.is_empty() {
                return Err(bad(format!(
                    "{} has no video yet: t.add something first.",
                    t.name
                )));
            }
            None
        } else {
            let s = self.slice_of(&t, which)?;
            if s.state == SliceState::Dropped {
                return Err(bad(format!(
                    "{} is dropped. t.keep(\"s{}\") brings it back.",
                    named(&s),
                    s.id.0
                )));
            }
            if layout.slice(&t, s.id).is_none() {
                return Err(bad(format!(
                    "{} has no footage yet. Put the moment in with t.add(m, {{slice:\"s{}\"}}) first.",
                    named(&s),
                    s.id.0
                )));
            }
            Some(s.id)
        };
        self.post.push(Post::Show {
            timeline: tid,
            slice,
        });
        Ok(json!(
            "When this script ends, its preview is made and opened in the app, and the answer says when it can be played. It never starts playing by itself: tell the person to press Play."
        ))
    }

    /// What is left out of a picture of the edit because its file is missing, in one plain line.
    fn missing_line(&self, t: &Timeline) -> Option<String> {
        let mut gone: Vec<String> = Vec::new();
        let mut note = |what: &str, id: String, media: editor_core::MediaId| {
            if self.is_missing(media) {
                let name = self
                    .media(media)
                    .map_or_else(|_| format!("m{}", media.0), |m| m.name.clone());
                gone.push(format!("{what} {id} ({name})"));
            }
        };
        for c in t.main.iter().filter(|c| c.is_live()) {
            if let Some(m) = c.media() {
                note("clip", format!("c{}", c.id.0), m);
            }
        }
        for i in &t.items {
            if let Some(m) = i.what.media() {
                let what = if matches!(i.what, What::Sound { .. }) {
                    "sound"
                } else {
                    "picture"
                };
                note(what, format!("i{}", i.id.0), m);
            }
        }
        gone.dedup();
        (!gone.is_empty()).then(|| {
            format!(
                "Left out because its file is missing: {}. The person must find it again in the editor.",
                gone.join(", ")
            )
        })
    }

    /// `t.look("0:30")`, `t.look(["0:30", "1:10"])`, `t.look({at: "0:30"})`: the finished edit at those
    /// times, zooms and everything on top drawn. `t.look()` and `t.look({slice:"s3"})`: the start, the
    /// middle, each effect and the end, at most six.
    fn look_edit(&mut self, tid: TimelineId, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let layout = lay_out(&t);
        let asked: Option<Vec<&Value>> = match o {
            Value::String(_) | Value::Number(_) => Some(vec![o]),
            Value::Array(list) => Some(list.iter().collect()),
            Value::Object(_) => match o.get("at") {
                Some(Value::Array(list)) => Some(list.iter().collect()),
                Some(Value::Null) | None => None,
                Some(one) => Some(vec![one]),
            },
            _ => None,
        };
        if let Some(list) = asked {
            if list.is_empty() || list.len() > 12 {
                return Err(bad("t.look(times): between 1 and 12 times of the edit."));
            }
            if layout.length <= Frames::ZERO {
                return Err(bad("There is nothing to look at: the edit is empty."));
            }
            let mut frames = Vec::new();
            for time in list {
                // Words said on the edit work as they do for `at`: the picture is of the moment they are said.
                let at = match time {
                    Value::String(words) if !looks_like_time(words) => {
                        let spot = self.when(tid, time, &crate::edits::Pick::default(), None)?;
                        Ticks::from_seconds(spot.frame.seconds(t.rate))
                    }
                    other => ticks(other)?,
                };
                let frame = Frames::from_seconds(at.seconds(), t.rate);
                if frame >= layout.length {
                    return Err(bad(format!(
                        "The edit is {} long: {} is past its end.",
                        clock(Ticks::from_seconds(layout.length.seconds(t.rate))),
                        clock(at)
                    )));
                }
                frames.push((frame.max(Frames::ZERO), clock(at)));
            }
            for (frame, _) in &frames {
                self.post.push(Post::Look {
                    shots: vec![Shot::Edit(tid, *frame)],
                });
            }
            self.seconds_read += 1.0;
            if let Some(line) = self.missing_line(&t) {
                self.log.push(line);
            }
            return Ok(json!({
                "pictures": format!("follow the answer, in this order, of {} as it will be exported", t.name),
                "at": frames.into_iter().map(|f| f.1).collect::<Vec<_>>(),
            }));
        }
        let (from, to, what) = match o.get("slice") {
            Some(v) => {
                let s = self.slice_of(&t, v)?;
                let stretch = layout.slice(&t, s.id).ok_or_else(|| nothing_to_play(&s))?;
                (stretch.from, stretch.to, named(&s))
            }
            None => (Frames::ZERO, layout.length, t.name.clone()),
        };
        if to <= from {
            return Err(bad("There is nothing to look at: the edit is empty."));
        }
        let near_ends = Frames(2).min(Frames((to - from).0 / 2));
        let mut frames = vec![(from + near_ends, "start".to_string())];
        frames.push((from + Frames((to - from).0 / 2), "middle".into()));
        frames.push((to - near_ends, "end".into()));
        for p in &layout.items {
            let kind = match t.items[p.index].what {
                What::Zoom { .. } => "zoom",
                What::Flash { .. } => "flash",
                What::Shake { .. } => "shake",
                What::Text { .. } => "text",
                What::Picture { .. } => "picture",
                What::Cover { .. } => "cover",
                _ => continue,
            };
            if p.from >= from && p.from < to && frames.len() < MOST_PICTURES {
                // The middle of it, where it shows most.
                frames.push((
                    p.from + Frames((p.to - p.from).min(to - p.from).0 / 2),
                    kind.into(),
                ));
            }
        }
        frames.sort_by_key(|f| f.0);
        frames.dedup_by_key(|f| f.0);
        frames.truncate(MOST_PICTURES);
        for (frame, _) in &frames {
            self.post.push(Post::Look {
                shots: vec![Shot::Edit(tid, *frame)],
            });
        }
        self.seconds_read += 1.0;
        if let Some(line) = self.missing_line(&t) {
            self.log.push(line);
        }
        let at: Vec<String> = frames
            .iter()
            .map(|(f, why)| format!("{} {why}", clock(Ticks::from_seconds(f.seconds(t.rate)))))
            .collect();
        Ok(json!({
            "pictures": format!("follow the answer, in this order, of {what}"),
            "at": at,
        }))
    }

    // ---- What project() says about slices ----

    /// A line for each edit with slices.
    pub fn slices_in_project(&self) -> Vec<String> {
        self.draft
            .project
            .timelines
            .iter()
            .filter(|t| !t.slices.is_empty())
            .map(|t| {
                format!(
                    "slices of t{}: {} (t.slices() lists them)",
                    t.id.0,
                    progress(t)
                )
            })
            .collect()
    }

    /// "watching: s3 "McDonald's", stopped at 0:12, on the words "eighty chicken nuggets"". Nothing until
    /// the page has said what the person is watching.
    pub fn watching_line(&self) -> Option<String> {
        let w = self.engine.watching()?;
        let t = self.draft.project.timeline(w.timeline)?;
        let layout = lay_out(t);
        let slice = match w.slice {
            Some(id) => Some(t.slice(id)?),
            None => None,
        };
        let what = match slice {
            Some(s) => named(s),
            None => format!("the whole video \"{}\" (t{})", t.name, t.id.0),
        };
        // The page says where it stopped as a frame of the edit. Once the slice moved or got shorter
        // that frame is somewhere else, and the page has not said again (its window may be closed).
        let (begins, ends) = match slice {
            Some(s) => match layout.slice(t, s.id) {
                Some(stretch) => (stretch.from, stretch.to),
                None => (Frames::ZERO, Frames::ZERO),
            },
            None => (Frames::ZERO, layout.length),
        };
        if w.at < begins || w.at > ends {
            return Some(format!(
                "watching: {what}. It changed since, so where it stopped is not known."
            ));
        }
        let on_it = Ticks::from_seconds((w.at - begins).seconds(t.rate));
        let state = if w.playing {
            "playing at"
        } else {
            "stopped at"
        };
        let mut line = format!("watching: {what}, {state} {}", clock(on_it));
        if let Some(words) = self.words_at(t, &layout, w.at) {
            line.push_str(&format!(", on the words \"{words}\""));
        }
        Some(line)
    }

    /// The few words said around a frame of the edit.
    fn words_at(
        &self,
        t: &Timeline,
        layout: &editor_core::Layout,
        frame: Frames,
    ) -> Option<String> {
        let (clip, at) = layout.footage_at(t, frame)?;
        let clip = t.clip(clip)?;
        let media = clip.media()?;
        let speech = self.speech(media)?;
        // Three seconds of what the clip itself plays: at its very start, the words just before it were
        // cut away, so the three seconds start with the clip.
        let from = (at - Ticks::from_seconds(1.5)).max(clip.start);
        let shown = editor_core::words::shown_words(
            self.draft.project.media(media)?,
            &speech,
            from,
            (from + Ticks::from_seconds(3.0)).min(clip.end(t.rate)),
        );
        let text: Vec<&str> = shown.iter().take(8).map(|w| w.text.as_str()).collect();
        (!text.is_empty()).then(|| text.join(" "))
    }

    /// "next: s5 is kept and not edited yet". The edit being watched, else the first with slices.
    pub fn next_line(&self) -> Option<String> {
        let project = &self.draft.project;
        let watched = self
            .engine
            .watching()
            .and_then(|w| project.timeline(w.timeline))
            .map(|t| &**t);
        let t = watched.filter(|t| !t.slices.is_empty()).or_else(|| {
            project
                .timelines
                .iter()
                .map(|t| &**t)
                .find(|t| !t.slices.is_empty())
        });
        if let Some(line) = watched
            .filter(|t| !t.raw.is_empty())
            .or_else(|| {
                project
                    .timelines
                    .iter()
                    .map(|t| &**t)
                    .find(|t| !t.raw.is_empty())
            })
            .and_then(|t| self.next_for_raw(t))
        {
            return Some(line);
        }
        let Some(t) = t else {
            let has_recording = project.media.iter().any(|m| {
                m.kind.has_sound() && matches!(m.kind, editor_core::MediaKind::Video { .. })
            });
            return has_recording.then(|| {
                "next: no moments are listed yet. guide(\"story\"), read the whole recording with words(), then t.slices([...]).".to_string()
            });
        };
        let of = |state: SliceState| -> Vec<&Slice> {
            t.slices.iter().filter(|s| s.state == state).collect()
        };
        let list = |slices: &[&Slice]| -> String {
            slices
                .iter()
                .map(|s| named(s))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (drafts, kept, ideas) = (
            of(SliceState::Draft),
            of(SliceState::Kept),
            of(SliceState::Idea),
        );
        let first = |slices: &[&Slice]| slices.first().map(|s| named(s)).unwrap_or_default();
        Some(if !drafts.is_empty() {
            format!(
                "next: {} is waiting for the person to watch it. They say good, or what to change. Do not start another before that.",
                first(&drafts)
            )
        } else if !kept.is_empty() {
            format!("next: {} is kept and not edited yet.", first(&kept))
        } else if !ideas.is_empty() {
            format!(
                "next: {} are not picked yet. Ask the person which to keep.",
                list(&ideas)
            )
        } else if of(SliceState::Good).is_empty() {
            "next: every slice is dropped. List more moments with t.slices([...]).".to_string()
        } else {
            "next: every slice is good. t.order them, smooth the joins, t.check(), t.show() the whole video, and export when the person says so.".to_string()
        })
    }
}

/// Why a slice has nothing to check, look at or show: it is dropped, or it has no footage yet.
pub(crate) fn nothing_to_play(s: &Slice) -> editor_core::Refused {
    let id = s.id.0;
    bad(if s.state == SliceState::Dropped {
        format!("{} is dropped. t.keep(\"s{id}\") brings it back.", named(s))
    } else {
        format!(
            "{} has no footage yet. Put the moment in with t.add(m, {{slice:\"s{id}\"}}) first.",
            named(s)
        )
    })
}

/// After the script is saved: tell the page what to open, make the preview, wait until it can be played.
/// It never starts playing: only the person's press on Play does.
pub fn show(
    claude: &crate::Claude,
    open: &Open,
    timeline: TimelineId,
    slice: Option<SliceId>,
    began: Instant,
) -> String {
    let project = open.desk.now().project;
    let what = match (project.timeline(timeline), slice) {
        (Some(t), Some(id)) => t.slice(id).map_or(format!("s{}", id.0), named),
        (Some(t), None) => format!("the whole video \"{}\"", t.name),
        (None, _) => "that edit".to_string(),
    };
    if !claude.engine.is_seen() {
        claude.engine.window().show();
    }
    let window_open = claude.engine.is_seen();
    open.desk.tell(Event::Watch { timeline, slice });
    let preview = match open.media.preview(timeline, slice) {
        Ok(preview) => preview,
        Err(problem) => {
            return format!(
                "\n{what} could not be shown: {} The edit is saved.",
                short(&problem.message)
            );
        }
    };
    let left = crate::door::ANSWER_WITHIN
        .saturating_sub(began.elapsed())
        .min(PREVIEW_WAIT);
    let preview = open
        .media
        .wait_for_preview(&preview.key, left)
        .unwrap_or(preview);
    after_show(&what, preview.state, window_open)
}

/// What `t.show` answers once the preview is made, or given up on. With the window closed (a test engine,
/// or one that could not be brought up) the person sees nothing yet, so Claude must not say they do.
pub(crate) fn after_show(what: &str, state: PreviewState, window_open: bool) -> String {
    let closed = if window_open {
        ""
    } else {
        " The app window is closed, so the person cannot see it yet: ask them to open the editor from the tray."
    };
    match state {
        PreviewState::Ready if window_open => format!(
            "\n{what} is in front of the person in the app and can be played. It does not play by itself: ask them to press Play, then say good or what to change."
        ),
        PreviewState::Ready => format!(
            "\n{what} is ready to play in the app.{closed} It does not play by itself: then ask them to press Play, and say good or what to change."
        ),
        PreviewState::Making { percent } => format!(
            "\n{what} is still being made ({percent}%). It opens in the app by itself when it can be played.{closed} Run t.show() again in a minute if the person says it is not there."
        ),
        PreviewState::Failed { message } => format!(
            "\n{what} could not be made for playing: {} Check it with t.check(); if that finds nothing, tell the person.",
            short(&message)
        ),
    }
}
