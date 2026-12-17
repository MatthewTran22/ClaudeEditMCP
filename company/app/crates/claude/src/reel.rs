//! Raw footage for Claude: start the next stretch, finish it, and tell project() where the reel is and
//! what comes next. A stretch is a slice whose source is that part of the recording. See REEL.md.

use editor_core::words::clock;
use editor_core::{
    Command, MediaId, RawPart, Slice, SliceId, SliceState, Span, Ticks, Timeline, TimelineId,
    lay_out, refused,
};
use editor_messages::Event;
use serde_json::{Value, json};

use crate::host::*;
use crate::slices::{hours, named, slice_id};
use crate::store;

/// The raw part being worked on: the first with something left, of this file if one is named.
fn working(t: &Timeline, media: Option<MediaId>) -> Option<&RawPart> {
    t.raw
        .iter()
        .find(|p| !p.is_used_up() && media.is_none_or(|m| p.media == m))
}

/// A stretch that is not finished: it covers the place where the raw footage starts.
fn open_stretch<'a>(t: &'a Timeline, part: &RawPart) -> Option<&'a Slice> {
    t.slices.iter().find(|s| {
        matches!(
            s.state,
            SliceState::Kept | SliceState::Draft | SliceState::Good
        ) && s.source.is_some_and(|(m, span)| {
            m == part.media && span.from <= part.span.from && span.to > part.span.from
        })
    })
}

/// "30:00 to 2:31:09 not edited yet", or "none left".
pub fn raw_text(t: &Timeline) -> String {
    let left: Vec<&RawPart> = t.raw.iter().filter(|p| !p.is_used_up()).collect();
    if left.is_empty() {
        return "none left".into();
    }
    let which = |p: &RawPart| match left.len() {
        1 => String::new(),
        _ => format!("m{} ", p.media.0),
    };
    let parts: Vec<String> = left
        .iter()
        .map(|p| format!("{}{} to {}", which(p), clock(p.span.from), clock(p.span.to)))
        .collect();
    format!("{} not edited yet", parts.join("; "))
}

/// `reel: 3:10 from 0:00 to 30:00 | raw: 30:00 to 2:31:09 not edited yet`. Nothing for an edit with no
/// raw footage.
pub fn reel_line(t: &Timeline) -> Option<String> {
    // The person may have taken all the raw footage off (RemoveRaw): the reel stays, and that is said.
    let Some(part) = working(t, None).or(t.raw.last()) else {
        let from_a_recording = t.slices.iter().any(|s| s.source.is_some());
        return from_a_recording.then(|| {
            format!(
                "reel: {} | raw: none left (the rest was taken off the timeline, by the person or all of it was used)",
                clock(Ticks::from_seconds(lay_out(t).length.seconds(t.rate)))
            )
        });
    };
    let length = lay_out(t).length;
    let reel = match length.0 {
        0 => "empty".to_string(),
        _ => clock(Ticks::from_seconds(length.seconds(t.rate))),
    };
    // Where in the recording the finished stretches began.
    let began = t
        .slices
        .iter()
        .filter(|s| !matches!(s.state, SliceState::Idea | SliceState::Dropped))
        .filter_map(|s| s.source)
        .filter(|(m, span)| *m == part.media && span.to <= part.span.from)
        .map(|(_, span)| span.from)
        .min();
    let from_to = match began {
        Some(from) => format!(" from {} to {}", clock(from), clock(part.span.from)),
        None => String::new(),
    };
    Some(format!("reel: {reel}{from_to} | raw: {}", raw_text(t)))
}

impl Session {
    pub fn reel_call(&mut self, method: &str, tid: TimelineId, args: &[Value]) -> Res<Value> {
        let arg = args.first().unwrap_or(&Value::Null);
        match method {
            "stretch" => self.stretch(tid, arg),
            "done" => self.done(tid, arg),
            _ => unreachable!("edits.rs sends only these here"),
        }
    }

    /// `t.stretch({minutes:30})` or `t.stretch({to:"30:00"})`: the next stretch of raw footage, as a
    /// kept slice that Claude then fills with `t.add(m, {from, to, slice})`.
    fn stretch(&mut self, tid: TimelineId, o: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let media = o.get("m").map(media_id).transpose()?;
        let part = working(&t, media).cloned().ok_or_else(|| {
            refused(
                "no_raw",
                format!(
                    "{} has no raw footage left. Put a long recording on an empty edit, or the person can make a clip raw from its menu.",
                    t.name
                ),
            )
        })?;
        if let Some(open) = open_stretch(&t, &part) {
            return Err(bad(format!(
                "{} is not finished: edit it with t.add(m, {{from, to, slice:\"s{}\"}}), then t.done(\"s{}\"). Nothing was changed.",
                named(open),
                open.id.0,
                open.id.0
            )));
        }
        let from = part.span.from;
        let to = match (o.get("to"), o.get("minutes")) {
            (Some(v), None) => ticks(v)?,
            (None, Some(v)) => {
                let minutes = v
                    .as_f64()
                    .filter(|m| *m > 0.0)
                    .ok_or_else(|| bad("minutes: a number above 0, like 30."))?;
                from + Ticks::from_seconds(minutes * 60.0)
            }
            _ => {
                return Err(bad(
                    "t.stretch({minutes:30}) or t.stretch({to:\"30:00\"}) starts the next stretch of the raw footage.",
                ));
            }
        };
        if to <= from {
            return Err(bad(format!(
                "to {} is not after where the raw footage starts, {}. Nothing was changed.",
                clock(to),
                clock(from)
            )));
        }
        let to = to.min(part.span.to);
        let made = self.apply(Command::AddSlices {
            timeline: tid,
            slices: vec![Slice {
                id: SliceId(0),
                name: format!("{} to {}", clock(from), clock(to)),
                why: "A stretch of the recording, edited in one go.".into(),
                source: Some((part.media, Span { from, to })),
                state: SliceState::Kept,
                by_hand: Vec::new(),
            }],
        })?;
        let id = made
            .slices
            .first()
            .ok_or_else(|| refused("not_made", "The stretch was not made."))?;
        let t = self.timeline(tid)?;
        let mut out = json!({
            "id": format!("s{}", id.0),
            "name": t.slice(*id).map(|s| s.name.clone()).unwrap_or_default(),
            "m": format!("m{}", part.media.0),
            "next": "Read all of it with words(m, from, to), choose, t.add(m, {from, to, slice}), then t.done(slice).",
        });
        if let Some(note) = self.unread_in(part.media, from, to) {
            out["not read yet"] = json!(note);
        }
        Ok(out)
    }

    /// `t.done("s1")`: the raw footage moves up to the end of the stretch, and the reel opens in the app.
    fn done(&mut self, tid: TimelineId, which: &Value) -> Res<Value> {
        let t = self.timeline(tid)?;
        let id = slice_id(which)?;
        let s = self.slice_of(&t, which)?;
        if s.state == SliceState::Dropped {
            return Err(bad(format!(
                "{} is dropped. t.keep(\"s{}\") brings it back.",
                named(&s),
                id.0
            )));
        }
        let Some((media, span)) = s.source else {
            return Err(bad(format!(
                "{} is not a stretch of the recording. t.stretch({{minutes:30}}) makes one.",
                named(&s)
            )));
        };
        let part = t
            .raw
            .iter()
            .find(|p| p.media == media && !p.is_used_up())
            .or_else(|| t.raw.iter().rfind(|p| p.media == media))
            .ok_or_else(|| {
                bad(format!(
                    "{} has no raw footage of m{}. Nothing was changed.",
                    t.name, media.0
                ))
            })?;
        if span.to <= part.span.from {
            return Ok(json!(format!(
                "{} is done already: the raw footage starts at {}.",
                named(&s),
                clock(part.span.from)
            )));
        }
        if span.from > part.span.from {
            return Err(bad(format!(
                "{} starts at {}, but the raw footage starts at {}. Do that stretch first. Nothing was changed.",
                named(&s),
                clock(span.from),
                clock(part.span.from)
            )));
        }
        let unread = self.unread_in(media, part.span.from, span.to);
        self.apply(Command::UseRaw {
            timeline: tid,
            to: span.to,
            media: Some(media),
        })?;
        let t = self.timeline(tid)?;
        let layout = lay_out(&t);
        let clips = t
            .main
            .iter()
            .filter(|c| c.slice == Some(id) && c.is_live())
            .count();
        let mut out = json!({
            "slice": named(&s),
            "clips": clips,
            "reel": clock(Ticks::from_seconds(layout.length.seconds(t.rate))),
            "raw": raw_text(&t),
        });
        match layout.slice(&t, id) {
            Some(stretch) if clips > 0 => {
                self.post.push(Post::Reel {
                    timeline: tid,
                    slice: id,
                });
                out["new part starts at"] =
                    json!(clock(Ticks::from_seconds(stretch.from.seconds(t.rate))));
            }
            _ => {
                out["note"] = json!(
                    "Nothing was kept from this stretch. Say so to the person; never fill it up."
                );
            }
        }
        if let Some(note) = unread {
            out["not read yet"] = json!(note);
        }
        Ok(out)
    }

    /// A nudge, never a refusal: what of this stretch has not been read with `words`.
    fn unread_in(&self, media: MediaId, from: Ticks, to: Ticks) -> Option<String> {
        let gaps: Vec<String> = store::not_read(&self.reads, media.0, to.seconds())
            .into_iter()
            .filter(|(_, b)| *b > from.seconds())
            .map(|(a, b)| format!("{} to {}", hours(a.max(from.seconds())), hours(b)))
            .collect();
        (!gaps.is_empty()).then(|| {
            format!(
                "{}. Read all of the stretch with words(m, from, to) before you choose.",
                gaps.join(", ")
            )
        })
    }

    /// What comes next while there is raw footage, or a stretch waits for the person.
    pub fn next_for_raw(&self, t: &Timeline) -> Option<String> {
        let part = working(t, None).or(t.raw.last())?;
        if let Some(open) = open_stretch(t, part).filter(|s| s.state != SliceState::Good) {
            return Some(format!(
                "next: {} is not finished. Read all of it with words(), edit it (guide(\"edit\")), then t.done(\"s{}\").",
                named(open),
                open.id.0
            ));
        }
        if let Some(waiting) = t.slices.iter().find(|s| s.state == SliceState::Draft) {
            return Some(format!(
                "next: {} is in the reel and waits for the person: good, a change, or go on. Then t.good(\"s{}\") and the next stretch. If they said to do all of it, do not wait.",
                named(waiting),
                waiting.id.0
            ));
        }
        Some(if part.is_used_up() {
            "next: no raw footage is left. Look at the reel as a whole (guide(\"story\") step 9), offer a cold open and cuts where it drags, and export when the person says so.".to_string()
        } else {
            "next: t.stretch({minutes:30}) starts the next stretch of raw footage (guide(\"story\") first for a new job).".to_string()
        })
    }
}

/// After the script is saved: put the reel in front of the person, at the start of what is new. The page
/// plays the timeline itself, so no preview is made, and it never starts playing by itself.
pub fn show(
    claude: &crate::Claude,
    open: &editor_engine::Open,
    timeline: TimelineId,
    slice: SliceId,
) -> String {
    if !claude.engine.is_seen() {
        claude.engine.window().show();
    }
    let window_open = claude.engine.is_seen();
    let project = open.desk.now().project;
    let what = project
        .timeline(timeline)
        .and_then(|t| t.slice(slice).map(named))
        .unwrap_or_else(|| format!("s{}", slice.0));
    open.desk.tell(Event::Watch {
        timeline,
        slice: Some(slice),
    });
    if window_open {
        format!(
            "\nThe reel is in front of the person in the app, stopped at the start of {what}. It does not play by itself: ask them to press Play, then say good, what to change, or go on."
        )
    } else {
        format!(
            "\nThe reel with {what} is ready to play in the app. The app window is closed, so the person cannot see it yet: ask them to open the editor from the tray."
        )
    }
}
