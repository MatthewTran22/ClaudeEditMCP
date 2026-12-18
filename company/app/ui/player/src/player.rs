//! Playing. The finished sound of the edit is fetched in pieces and scheduled ahead of time; its clock
//! says where the playhead is, and the videos follow it. Nothing here starts by itself: it all begins
//! when `Editor::playing` is set by a press.

use std::cell::RefCell;
use std::rc::Rc;

use editor_core::{Frames, Rate, Ticks};
use editor_messages::address;
use editor_ui_state::{Editor, SourceView};
use gloo_timers::future::TimeoutFuture;
use leptos::prelude::*;
use web_sys::{AudioBufferSourceNode, AudioContext, AudioContextState, GainNode};

use crate::pure::{self, chunk_frames, sample_at};
use crate::scene::Scene;

/// How much sound is kept ready ahead of the playhead, in seconds.
const AHEAD: f64 = 3.0;
/// The start is this far away, so that the first piece is in place before it.
const LEAD: f64 = 0.08;
/// After this long without sound the picture goes on by itself.
const WAIT_FOR_SOUND_MS: f64 = 2500.0;

enum Clock {
    /// The first piece of sound is not here yet, so nothing moves.
    Waiting,
    /// The time of the audio context at which `from` is heard.
    Sound(f64),
    /// No sound (other speeds): milliseconds of the page when it began.
    Page(f64),
}

struct Run {
    generation: u64,
    from: Frames,
    end: Frames,
    rate: Rate,
    speed: f64,
    version: u64,
    clock: Clock,
    began: f64,
    /// Samples handed to the audio context so far, and where in the edit the next piece begins.
    scheduled: i64,
    next: Frames,
    /// Each piece of sound given to the audio context, and the second of the context at which it ends.
    /// A piece that has been heard is let go: it holds its samples (23 MB for every minute of stereo).
    nodes: Vec<(AudioBufferSourceNode, f64)>,
}

/// What is shown as a file of its own, not as the reel: raw footage or the source view.
#[derive(Clone, Copy)]
pub struct Direct {
    pub media: editor_core::MediaId,
    pub at: Ticks,
    pub until: Option<Ticks>,
    pub is_source: bool,
}

pub fn direct_of(e: Editor, source: Option<SourceView>) -> Option<Direct> {
    if let Some(s) = source {
        return Some(Direct {
            media: s.media,
            at: s.at,
            until: s.to,
            is_source: true,
        });
    }
    e.raw_at.get_untracked().map(|r| Direct {
        media: r.media,
        at: r.at,
        until: None,
        is_source: false,
    })
}

thread_local! {
    static AUDIO: RefCell<Option<(AudioContext, GainNode)>> = const { RefCell::new(None) };
}

/// Makes the audio context and lets it run. The window only allows that during a press, so the Play
/// button calls this itself instead of waiting for the next step of the clock.
pub fn unlock_audio() -> Option<(AudioContext, GainNode)> {
    let found = AUDIO.with(|a| {
        let mut audio = a.borrow_mut();
        if audio.is_none() {
            *audio = AudioContext::new().ok().and_then(|ctx| {
                let gain = ctx.create_gain().ok()?;
                gain.connect_with_audio_node(&ctx.destination()).ok()?;
                Some((ctx, gain))
            });
        }
        audio.clone()
    });
    if let Some((ctx, _)) = &found {
        let _ = ctx.resume();
    }
    found
}

pub struct Player {
    pub scene: Scene,
    pub moving: RwSignal<bool>,
    audio: Option<(AudioContext, GainNode)>,
    run: Option<Run>,
    generation: u64,
    /// Jumps, version, playing and direct, as they were at the last step. A change restarts playing.
    seen: (u64, u64, bool, bool),
}

impl Player {
    pub fn new(scene: Scene, moving: RwSignal<bool>) -> Player {
        Player {
            scene,
            moving,
            audio: None,
            run: None,
            generation: 0,
            seen: (0, 0, false, false),
        }
    }

    pub fn set_volume(&self, percent: u8) {
        if let Some((_, gain)) = &self.audio {
            gain.gain().set_value(percent as f32 / 100.0);
        }
    }

    /// One step of the page's own clock, about 60 times a second.
    pub fn tick(&mut self, e: Editor, shared: &Rc<RefCell<Player>>) {
        let playing = e.playing.get_untracked();
        let direct = direct_of(e, e.source.get_untracked());
        let key = (
            e.jumps.get_untracked(),
            e.version.get_untracked(),
            playing,
            direct.is_some(),
        );
        if key != self.seen {
            self.seen = key;
            self.stop_run();
            if playing && direct.is_none() {
                self.start(e, shared);
            }
        }
        if let (true, Some(direct)) = (playing, direct) {
            self.follow_file(e, direct);
        } else {
            self.advance(e);
        }
    }

    fn start(&mut self, e: Editor, shared: &Rc<RefCell<Player>>) {
        let rate = e.timeline.read_untracked().rate;
        let length = e.layout.read_untracked().length;
        let end = e
            .play_until
            .get_untracked()
            .map_or(length, |u| u.min(length));
        let from = e.playhead.get_untracked();
        let speed = e.play_speed.get_untracked();
        let backwards = speed < 0.0;
        if (!backwards && from >= end) || (backwards && from <= Frames::ZERO) {
            e.playing.set(false);
            return;
        }
        self.generation += 1;
        let mut run = Run {
            generation: self.generation,
            from,
            end,
            rate,
            speed,
            version: e.version.get_untracked(),
            clock: Clock::Waiting,
            began: now_ms(),
            scheduled: 0,
            next: from,
            nodes: Vec::new(),
        };
        if speed == 1.0 && self.ensure_audio(e) {
            let generation = run.generation;
            self.run = Some(run);
            feed(e, shared.clone(), generation);
        } else {
            run.clock = Clock::Page(now_ms());
            self.run = Some(run);
            self.moving.set(true);
        }
    }

    fn ensure_audio(&mut self, e: Editor) -> bool {
        self.audio = unlock_audio();
        self.set_volume(e.listening_volume.get_untracked());
        self.audio.is_some()
    }

    // web-sys only offers the deprecated `stop` forms for a source that was scheduled.
    #[allow(deprecated)]
    fn stop_run(&mut self) {
        if let Some(run) = self.run.take() {
            for (node, _) in run.nodes {
                node.stop_with_when(0.0).ok();
                node.disconnect().ok();
            }
        }
        self.moving.set(false);
    }

    /// Moves the playhead to where the clock says, and stops at the end.
    fn advance(&mut self, e: Editor) {
        let Some(run) = self.run.as_mut() else { return };
        // Sound that does not come, or a context that was not allowed to run, must not freeze the picture.
        let waited = now_ms() - run.began > WAIT_FOR_SOUND_MS;
        let silent_context = self
            .audio
            .as_ref()
            .is_some_and(|(c, _)| c.state() != AudioContextState::Running);
        let stuck = waited
            && (matches!(run.clock, Clock::Waiting)
                || (silent_context && matches!(run.clock, Clock::Sound(_))));
        if stuck {
            run.clock = Clock::Page(now_ms());
            run.speed = 1.0;
            run.from = e.playhead.get_untracked();
        }
        let past = match run.clock {
            Clock::Waiting => return,
            Clock::Sound(t0) => {
                let Some((ctx, _)) = &self.audio else { return };
                ctx.current_time() - t0
            }
            Clock::Page(start) => (now_ms() - start) / 1000.0 * run.speed,
        };
        // The sound starts a moment after it was asked for.
        if past < 0.0 && matches!(run.clock, Clock::Sound(_)) {
            return;
        }
        if !self.moving.get_untracked() {
            self.moving.set(true);
        }
        let frame = run.from + Frames::from_seconds(past, run.rate);
        let done = if run.speed < 0.0 {
            frame <= Frames::ZERO
        } else {
            frame >= run.end
        };
        if done {
            let last = if run.speed < 0.0 {
                Frames::ZERO
            } else {
                run.end
            };
            e.playhead.set(last);
            e.play_until.set(None);
            e.playing.set(false);
        } else if e.playhead.get_untracked() != frame {
            e.playhead.set(frame);
        }
    }

    /// The file plays itself; the playhead of the file is what it says.
    fn follow_file(&mut self, e: Editor, direct: Direct) {
        let Some((seconds, ended)) = self.scene.direct_position() else {
            return;
        };
        let at = Ticks::from_seconds(seconds);
        let finished = ended || direct.until.is_some_and(|u| at >= u);
        if direct.is_source {
            e.source.update(|s| {
                if let Some(s) = s {
                    s.at = at;
                }
            });
        } else {
            e.raw_at.update(|r| {
                if let Some(r) = r {
                    r.at = at;
                }
            });
        }
        if finished {
            e.playing.set(false);
        }
    }
}

enum Next {
    Done,
    Wait,
    Fetch {
        url: String,
        samples: usize,
        to: Frames,
    },
}

/// Fetches and schedules sound until the end, always keeping a few seconds in hand.
fn feed(e: Editor, shared: Rc<RefCell<Player>>, generation: u64) {
    wasm_bindgen_futures::spawn_local(async move {
        loop {
            let next = shared.borrow().next_piece(e, generation);
            match next {
                Next::Done => return,
                Next::Wait => TimeoutFuture::new(100).await,
                Next::Fetch { url, samples, to } => {
                    let bytes = fetch_bytes(&url).await;
                    let mut player = shared.borrow_mut();
                    match bytes {
                        Some(bytes) => player.schedule(generation, &bytes, samples, to),
                        // No sound is better than no picture: carry on by the page's clock.
                        None => {
                            player.go_silent(generation);
                            return;
                        }
                    }
                }
            }
        }
    });
}

impl Player {
    fn next_piece(&self, e: Editor, generation: u64) -> Next {
        let (Some(run), Some((ctx, _))) = (&self.run, &self.audio) else {
            return Next::Done;
        };
        if run.generation != generation
            || run.next >= run.end
            || matches!(run.clock, Clock::Page(_))
        {
            return Next::Done;
        }
        if let Clock::Sound(t0) = run.clock {
            let heard_until = t0 + run.scheduled as f64 / address::SAMPLE_RATE as f64;
            if heard_until - ctx.current_time() > AHEAD {
                return Next::Wait;
            }
        }
        let to = (run.next + chunk_frames(run.rate)).min(run.end);
        let samples = sample_at(to, run.rate) - sample_at(run.next, run.rate);
        let timeline = e.open_timeline.get_untracked();
        Next::Fetch {
            url: address::sound(timeline, run.version, run.next, samples as u32),
            samples: samples.max(0) as usize,
            to,
        }
    }

    fn go_silent(&mut self, generation: u64) {
        if let Some(run) = self.run.as_mut().filter(|r| r.generation == generation) {
            // Time counts from the playhead, wherever it is now.
            if matches!(run.clock, Clock::Waiting) {
                run.clock = Clock::Page(now_ms());
                run.from = run.next;
                run.speed = 1.0;
            }
        }
    }

    fn schedule(&mut self, generation: u64, bytes: &[u8], samples: usize, to: Frames) {
        let (Some(run), Some((ctx, gain))) = (self.run.as_mut(), &self.audio) else {
            return;
        };
        if run.generation != generation || bytes.len() < samples * 8 {
            return;
        }
        let now = ctx.current_time();
        let when = match run.clock {
            Clock::Sound(t0) => t0 + run.scheduled as f64 / address::SAMPLE_RATE as f64,
            _ => now + LEAD,
        };
        // The piece came too late for its place: begin again from where the playhead is.
        if when < now - 0.03 {
            self.seen.0 = u64::MAX;
            return;
        }
        let (mut left, mut right) = (Vec::with_capacity(samples), Vec::with_capacity(samples));
        for pair in bytes[..samples * 8].as_chunks::<8>().0 {
            left.push(f32::from_le_bytes([pair[0], pair[1], pair[2], pair[3]]));
            right.push(f32::from_le_bytes([pair[4], pair[5], pair[6], pair[7]]));
        }
        let Ok(buffer) = ctx.create_buffer(2, samples as u32, address::SAMPLE_RATE as f32) else {
            return;
        };
        buffer.copy_to_channel(&left, 0).ok();
        buffer.copy_to_channel(&right, 1).ok();
        let Ok(node) = ctx.create_buffer_source() else {
            return;
        };
        node.set_buffer(Some(&buffer));
        if node.connect_with_audio_node(gain).is_err() || node.start_with_when(when).is_err() {
            return;
        }
        if matches!(run.clock, Clock::Waiting) {
            run.clock = Clock::Sound(when);
        }
        run.scheduled += samples as i64;
        run.next = to;
        run.nodes.retain(|(heard, end)| {
            let keep = pure::still_needed(*end, now);
            if !keep {
                heard.disconnect().ok();
            }
            keep
        });
        run.nodes
            .push((node, when + samples as f64 / address::SAMPLE_RATE as f64));
    }
}

async fn fetch_bytes(url: &str) -> Option<Vec<u8>> {
    let response = gloo_net::http::Request::get(url).send().await.ok()?;
    if !response.ok() {
        return None;
    }
    response.binary().await.ok()
}

fn now_ms() -> f64 {
    web_sys::window()
        .and_then(|w| w.performance())
        .map_or(0.0, |p| p.now())
}
