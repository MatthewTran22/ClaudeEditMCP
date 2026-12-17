// Runs one of Claude's scripts. It works on a copy of the clips, and the real ones change only if the whole script works.
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rquickjs::{CaughtError, Context, Ctx, Function, Runtime, Value as JsValue, context::EvalOptions, promise::MaybePromise};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::runtime::Handle;

use crate::project::{Clip, Piece, Project, Shape, Word, clock, plain, seconds};
use crate::{Desk, Editor, not_ready, video};

/// Time the script itself may use. Waiting for pictures or exports is not counted here.
const SCRIPT_TIME: Duration = Duration::from_secs(5);
/// Time for everything, waiting included. Claude's apps give up on a call after 240 seconds.
const WHOLE_TIME: Duration = Duration::from_secs(150);
const CHECK_TIME: Duration = Duration::from_secs(210);
const PICTURE_TIME: Duration = Duration::from_secs(20);
const MEMORY: usize = 64 * 1024 * 1024;
const LONGEST_SCRIPT: usize = 20_000;
/// Letters in one answer, about 15,000 tokens.
const LONGEST_ANSWER: usize = 60_000;
const MOST_PICTURES: usize = 6;

const COMMANDS: &str = "open_video, status, read_words, search_words, loud_moments, word_times, make_clip, change_clip, check_clip, delete_clip, look, clock, sec, log";
const PRELUDE: &str = include_str!("prelude.js");

type Outcome<T> = Result<T, String>;

pub struct Done {
    pub text: String,
    /// A title, which may be empty, and the picture
    pub pictures: Vec<(String, Vec<u8>)>,
}

/// What a script sees and changes while it runs.
struct Host {
    editor: Editor,
    handle: Handle,
    folder: PathBuf,
    project: Project,
    /// Every word without capitals or punctuation, made once when first needed
    said: Vec<String>,
    /// Set when this script opens another video: whether it must be listened to first
    opening: Option<bool>,
    changed: bool,
    to_make: BTreeSet<String>,
    notes: String,
    pictures: Vec<(String, Vec<u8>)>,
    checks: Vec<String>,
    began: Instant,
    stop_at: Rc<Cell<Instant>>,
}

pub fn run(editor: Editor, code: &str, handle: Handle) -> Outcome<Done> {
    if code.len() > LONGEST_SCRIPT {
        return Err(format!("The script is too long: at most {LONGEST_SCRIPT} letters."));
    }
    let (folder, project) = {
        let d = editor.desk.lock().map_err(|e| e.to_string())?;
        (d.folder.clone(), d.project.clone())
    };
    let began = Instant::now();
    let stop_at = Rc::new(Cell::new(began + SCRIPT_TIME));
    let host = Rc::new(RefCell::new(Host {
        editor,
        handle,
        folder,
        project,
        said: Vec::new(),
        opening: None,
        changed: false,
        to_make: BTreeSet::new(),
        notes: String::new(),
        pictures: Vec::new(),
        checks: Vec::new(),
        began,
        stop_at: stop_at.clone(),
    }));
    let outcome = play(&host, code, stop_at);
    let mut host = host.borrow_mut();
    let notes = std::mem::take(&mut host.notes);
    let text = outcome.and_then(|text| {
        let all = format!("{notes}{text}");
        let size = all.chars().count();
        if size > LONGEST_ANSWER {
            return Err(format!("The answer was {size} letters and the limit is {LONGEST_ANSWER}. Return less: filter in the script, or read a shorter stretch (about 75 minutes of talking fits) and the rest in the next script."));
        }
        Ok(all)
    });
    let saved = text.and_then(|text| host.commit().map(|extra| text + &extra));
    let mut text = saved.map_err(|e| {
        let notes: String = notes.chars().take(1000).collect();
        format!("{notes}{e}\nNothing was changed. Fix the script and run all of it again.")
    })?;
    host.take_checks(&mut text);
    if text.trim().is_empty() {
        text = "The script worked but returned nothing. End it with \"return ...\" to see a result.".into();
    }
    Ok(Done { text, pictures: std::mem::take(&mut host.pictures) })
}

/// Run the JavaScript. It can reach nothing but the commands in the prelude.
fn play(host: &Rc<RefCell<Host>>, code: &str, stop_at: Rc<Cell<Instant>>) -> Outcome<String> {
    let start = || -> rquickjs::Result<(Runtime, Context)> {
        let runtime = Runtime::new()?;
        runtime.set_memory_limit(MEMORY);
        runtime.set_max_stack_size(512 * 1024);
        let context = Context::full(&runtime)?;
        Ok((runtime, context))
    };
    let (runtime, context) = start().map_err(|e| e.to_string())?;
    let too_slow = Rc::new(Cell::new(false));
    let flag = too_slow.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || {
        let over = Instant::now() > stop_at.get();
        flag.set(flag.get() || over);
        over
    })));
    // Some write the whole script as one function, as other tools ask for. Then run that function.
    let trimmed = code.trim().trim_end_matches(';');
    let is_function = ["async () =>", "async ()=>", "async()=>", "() =>", "()=>", "async function"].iter().any(|s| trimmed.starts_with(s)) && trimmed.ends_with('}');
    let wrapped = if is_function { format!("({trimmed}\n)()") } else { format!("(async()=>{{{code}\n}})()") };
    let answer = context.with(|ctx| {
        let attempt = || -> rquickjs::Result<String> {
            let commands = host.clone();
            let call = Function::new(ctx.clone(), move |name: String, args: String| {
                let result = commands.borrow_mut().call(&name, &args);
                result.map_or_else(|e| json!({ "error": e }), |v| json!({ "ok": v })).to_string()
            })?;
            let prelude: Function = ctx.eval_with_options(PRELUDE, named("editor"))?;
            let show: Function = prelude.call((call,))?;
            let result: MaybePromise = ctx.eval_with_options(wrapped.as_str(), named("script"))?;
            show.call((result.finish::<JsValue>()?,))
        };
        attempt().map_err(|e| explain(&ctx, e, if is_function { trimmed } else { code }))
    });
    if too_slow.get() {
        return Err(format!("The script ran for more than {} seconds and was stopped. Look for a loop that never ends, or do less per script.", SCRIPT_TIME.as_secs()));
    }
    answer
}

fn named(file: &str) -> EvalOptions {
    let mut options = EvalOptions::default();
    options.filename = Some(file.into());
    options
}

/// Say which line broke, and how to put it right.
fn explain(ctx: &Ctx, error: rquickjs::Error, code: &str) -> String {
    if matches!(error, rquickjs::Error::WouldBlock) {
        return "The script waits for something that never comes. No command needs await, and there are no timers.".into();
    }
    let (message, stack) = match CaughtError::from_error(ctx, error) {
        CaughtError::Exception(e) => {
            let kind: String = e.as_object().get("name").unwrap_or_default();
            let text = e.message().unwrap_or_default();
            let text = if kind.is_empty() || kind == "Error" { text } else { format!("{kind}: {text}") };
            (text, e.stack().unwrap_or_default())
        }
        CaughtError::Value(v) if v.is_null() => ("out of memory".into(), String::new()),
        CaughtError::Value(v) => (v.as_string().and_then(|s| s.to_string().ok()).unwrap_or_else(|| "The script threw something that is not an Error.".into()), String::new()),
        CaughtError::Error(e) => (e.to_string(), String::new()),
    };
    let message: String = message.chars().take(2000).collect();
    let line = stack.split("script:").nth(1).and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next()?.parse::<usize>().ok());
    let place = line.map_or(String::new(), |n| {
        let n = n.clamp(1, code.lines().count().max(1));
        let text: String = code.lines().nth(n - 1).unwrap_or("").trim().chars().take(120).collect();
        format!("Line {n}: {text}\n")
    });
    let hint = if message.contains("is not initialized") {
        "\nA variable may not have the same name as a command. Rename the variable.".to_string()
    } else if message.contains("is not defined") {
        format!("\nCommands: {COMMANDS}. There is no network, file access or require.")
    } else if message.contains("out of memory") {
        "\nA script may use 64 MB. Keep less at once.".to_string()
    } else {
        String::new()
    };
    format!("{place}{message}{hint}")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Make {
    name: String,
    why: String,
    start: Option<Value>,
    end: Option<Value>,
    first_words: Option<String>,
    last_words: Option<String>,
    #[serde(default)]
    leave_out: Vec<Cut>,
    longest_pause: Option<f64>,
    #[serde(default)]
    captions: bool,
    #[serde(default)]
    shape: Shape,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cut {
    start: Option<Value>,
    end: Option<Value>,
    first_words: Option<String>,
    last_words: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FindOptions {
    #[serde(default = "twelve")]
    around: usize,
    #[serde(default = "twenty_five")]
    most: usize,
}

fn twelve() -> usize {
    12
}

fn twenty_five() -> usize {
    25
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoudOptions {
    start: Option<Value>,
    end: Option<Value>,
    #[serde(default = "twenty_five")]
    most: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusOptions {
    #[serde(default)]
    wait: f64,
}

fn options<T: serde::de::DeserializeOwned>(command: &str, v: &Value) -> Outcome<T> {
    let v = if v.is_null() { json!({}) } else { v.clone() };
    serde_json::from_value(v).map_err(|e| format!("{command}: {e}."))
}

/// A time as a number of seconds, or as text like "1:02:03".
fn time(v: &Value, what: &str) -> Outcome<f64> {
    if let Some(n) = v.as_f64().filter(|n| *n >= 0.0) {
        return Ok(n);
    }
    // "1:02:03" + 10 gives "1:02:0310" in JavaScript, which must not pass as a time.
    let tidy = |s: &&str| s.split(':').count() <= 3 && s.split(':').skip(1).all(|p| p.trim().parse().is_ok_and(|n: f64| n < 60.0));
    match v.as_str().filter(tidy).and_then(seconds) {
        Some(t) => Ok(t),
        None => Err(format!("{what} is {v}, which is not a time. Give seconds like 3723.5 or text like \"1:02:03\". To add to a text time, use sec(\"1:02:03\") + 10.")),
    }
}

fn tenth(n: f64) -> f64 {
    (n * 10.0).round() / 10.0
}

impl Host {
    fn call(&mut self, command: &str, args: &str) -> Outcome<Value> {
        let args: Vec<Value> = serde_json::from_str(args).map_err(|e| e.to_string())?;
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
        match command {
            "open_video" => return self.open_video(&arg(0)),
            "status" => return self.status(&arg(0)),
            "log" => return self.note(arg(0).as_str().unwrap_or("")),
            _ => {}
        }
        if self.project.length == 0.0 {
            return Err("No video is open. Use open_video(\"C:/full/path.mp4\") first.".into());
        }
        if command == "look" {
            return self.look(&arg(0));
        }
        if self.project.loudness.is_empty() {
            if self.opening.is_some() {
                return Err("This video is new. End the script after open_video, then wait with status({wait: 100}) in the next one.".into());
            }
            let d = self.editor.desk.lock().map_err(|e| e.to_string())?;
            return Err(not_ready(&d).unwrap_or_else(|| "It has just finished listening. Run the script again.".into()));
        }
        match command {
            "read_words" => {
                let (from, to) = self.span(&arg(0), &arg(1))?;
                let text = self.project.transcript(from, to);
                Ok(if text.is_empty() { "Nobody talks in this part.".into() } else { text.into() })
            }
            "word_times" => {
                let (from, to) = self.span(&arg(0), &arg(1))?;
                let short = |n: f64| (n * 100.0).round() / 100.0;
                Ok(self.project.words_between(from, to).iter().map(|w| json!({ "start": short(w.start), "end": short(w.end), "text": w.text })).collect())
            }
            "search_words" => self.search_words(&arg(0), options(command, &arg(1))?),
            "loud_moments" => self.loud_moments(options(command, &arg(0))?),
            "make_clip" => {
                let made_from = arg(0);
                if let Some((key, _)) = made_from.as_object().and_then(|o| o.iter().find(|(_, v)| v.is_null())) {
                    return Err(format!("make_clip: {key} is null. Leave it out or give it a value."));
                }
                self.make_clip(made_from, None)
            }
            "change_clip" => self.change_clip(&arg(0), &arg(1)),
            "check_clip" => {
                let at = self.find_clip(&arg(0))?;
                self.room_for_picture()?;
                let name = self.project.clips[at].name.clone();
                self.checks.push(name.clone());
                Ok(format!("A picture of \"{name}\" is attached below.").into())
            }
            "delete_clip" => {
                let at = self.find_clip(&arg(0))?;
                let gone = self.project.clips.remove(at);
                self.to_make.remove(&gone.name);
                self.changed = true;
                Ok(format!("Deleted \"{}\".", gone.name).into())
            }
            _ => Err(format!("There is no command {command}. Commands: {COMMANDS}.")),
        }
    }

    fn note(&mut self, text: &str) -> Outcome<Value> {
        if self.notes.len() + text.len() > LONGEST_ANSWER * 4 {
            return Err("Too much was logged. Log less.".into());
        }
        self.notes += text;
        self.notes.push('\n');
        Ok(Value::Null)
    }

    fn time_left(&self) -> Duration {
        (self.began + WHOLE_TIME).saturating_duration_since(Instant::now())
    }

    /// Wait for slow video work without using up the script's own time.
    fn wait_for<T>(&mut self, work: impl Future<Output = std::io::Result<T>>) -> Outcome<T> {
        let began = Instant::now();
        let limit = PICTURE_TIME.min(self.time_left());
        let result = self.handle.block_on(async { tokio::time::timeout(limit, work).await });
        self.stop_at.set(self.stop_at.get() + began.elapsed());
        result.map_err(|_| "That took too long and was stopped. Do fewer slow things in one script.".to_string())?.map_err(|e| e.to_string())
    }

    fn span(&self, start: &Value, end: &Value) -> Outcome<(f64, f64)> {
        let (from, to, length) = (time(start, "start")?, time(end, "end")?, self.project.length);
        if from >= length || to <= from {
            return Err(format!("Cannot use {} to {}: the end must come after the start, and the video runs from 0 to {length:.0} seconds ({}).", clock(from), clock(to), clock(length)));
        }
        Ok((from, to.min(length)))
    }

    fn find_clip(&self, name: &Value) -> Outcome<usize> {
        let names: Vec<&str> = self.project.clips.iter().map(|c| c.name.as_str()).collect();
        let wanted = name.as_str().ok_or("Give the name of a clip.")?;
        let all = if names.is_empty() { "none yet".into() } else { names.join(", ") };
        names.iter().position(|n| *n == wanted.trim()).ok_or_else(|| format!("There is no clip \"{wanted}\". Clips: {all}."))
    }

    // ---- reading ----

    /// Everywhere a phrase is said, as places in the word list: first and last word.
    fn phrase(&mut self, phrase: &str) -> Outcome<Vec<(usize, usize)>> {
        if self.said.is_empty() {
            self.said = self.project.words.iter().map(|w| plain(&w.text)).collect();
        }
        let wanted: Vec<String> = phrase.split_whitespace().map(plain).filter(|w| !w.is_empty()).collect();
        if wanted.is_empty() {
            return Err("Give at least one word to find.".into());
        }
        Ok(self.said.windows(wanted.len()).enumerate().filter(|(_, w)| *w == wanted).map(|(i, _)| (i, i + wanted.len() - 1)).collect())
    }

    fn search_words(&mut self, phrases: &Value, o: FindOptions) -> Outcome<Value> {
        let phrases: Vec<String> = match phrases {
            Value::String(s) => vec![s.clone()],
            v => serde_json::from_value(v.clone()).map_err(|_| "search_words takes the words, or a list of them: search_words([\"pull up\", \"oh no\"], {around: 12, most: 25}).")?,
        };
        let mut hits = Vec::new();
        for p in &phrases {
            hits.extend(self.phrase(p)?);
        }
        hits.sort();
        let words = &self.project.words;
        let mut found = Vec::new();
        let (mut shown_to, mut total) = (0, 0);
        for (a, b) in hits {
            if a < shown_to {
                continue; // already inside the text of the hit before
            }
            shown_to = (b + 1).saturating_add(o.around).min(words.len());
            total += 1;
            if found.len() < o.most {
                found.push(json!({ "at": tenth(words[a].start), "text": joined(&words[a.saturating_sub(o.around)..shown_to]) }));
            }
        }
        if total > found.len() {
            self.note(&format!("(search_words found {total} places and gave the first {}. Raise \"most\" for more.)", found.len()))?;
        }
        Ok(found.into())
    }

    /// Moments much louder than the half minute around them. The strongest are kept, in order of time.
    fn loud_moments(&mut self, o: LoudOptions) -> Outcome<Value> {
        let end = o.end.unwrap_or(json!(self.project.length));
        let (from, to) = self.span(&o.start.unwrap_or(json!(0)), &end)?;
        let loudness = &self.project.loudness;
        let mut moments: Vec<(usize, f64)> = Vec::new();
        for second in from as usize..(to.ceil() as usize).min(loudness.len()) {
            let around = &loudness[second.saturating_sub(15)..(second + 15).min(loudness.len())];
            let jump = loudness[second] as f64 - around.iter().map(|&x| x as f64).sum::<f64>() / around.len() as f64;
            match moments.last_mut() {
                _ if jump <= 12.0 => {}
                Some(last) if second - last.0 < 10 => {
                    if jump > last.1 {
                        *last = (second, jump);
                    }
                }
                _ => moments.push((second, jump)),
            }
        }
        moments.sort_by(|a, b| b.1.total_cmp(&a.1));
        moments.truncate(o.most);
        moments.sort_by_key(|m| m.0);
        let near = |s: f64| joined(self.project.words_between(s - 8.0, s + 5.0));
        Ok(moments.iter().map(|&(s, jump)| json!({ "at": s, "jump": jump.round() as i64, "text": near(s as f64) })).collect())
    }

    fn room_for_picture(&self) -> Outcome<()> {
        if self.pictures.len() + self.checks.len() >= MOST_PICTURES {
            return Err(format!("At most {MOST_PICTURES} pictures per script. One look can show 8 moments."));
        }
        Ok(())
    }

    fn look(&mut self, times: &Value) -> Outcome<Value> {
        self.room_for_picture()?;
        let list = times.as_array().cloned().unwrap_or_default();
        let times = list.iter().map(|t| time(t, "look time")).collect::<Outcome<Vec<f64>>>()?;
        if times.is_empty() || times.len() > 8 || times.iter().any(|t| *t >= self.project.length - 0.1) {
            return Err(format!("look takes 1 to 8 times between 0 and {}, like look([754, \"1:02:03\"]).", clock(self.project.length)));
        }
        let source = self.project.source.clone();
        let picture = self.wait_for(video::sheet(&source, &times, 320))?;
        self.pictures.push((String::new(), picture));
        Ok("The picture is attached below.".into())
    }

    // ---- clips ----

    /// Where a phrase is said. With a rough time it takes the closest one. Without, it must be said only once between "from" and "to".
    fn place(&mut self, words: &str, near: Option<f64>, from: f64, to: f64) -> Outcome<(f64, f64)> {
        if let Some(near) = near {
            let there = joined(self.project.words_between(near - 8.0, near + 8.0));
            return self.project.find_phrase(words, near).ok_or_else(|| format!("\"{words}\" is not said within a minute of {}. Copy words exactly as read_words shows them. Said there: \"{there}\"", clock(near)));
        }
        let all = self.phrase(words)?;
        let w = &self.project.words;
        let hits: Vec<(f64, f64)> = all.iter().map(|&(a, b)| (w[a].start, w[b].end)).filter(|h| h.0 >= from - 0.01 && h.1 <= to + 0.01).collect();
        match hits.as_slice() {
            [one] => Ok(*one),
            [] => Err(not_said(words, from, to)),
            many => Err(format!("\"{words}\" is said {} times, at {}. Give more words, or a rough start too.", many.len(), many.iter().take(8).map(|h| clock(h.0)).collect::<Vec<_>>().join(", "))),
        }
    }

    /// The end of a phrase, the first time it is said after a moment.
    fn next(&mut self, words: &str, after: f64, before: f64) -> Outcome<f64> {
        let all = self.phrase(words)?;
        let w = &self.project.words;
        let hit = all.iter().find(|&&(a, b)| w[a].start >= after - 0.01 && w[b].end <= before + 0.01);
        hit.map(|&(_, b)| w[b].end).ok_or_else(|| not_said(words, after, before))
    }

    /// Replaces the clip at "replaces", or else the one with the same name.
    fn make_clip(&mut self, made_from: Value, replaces: Option<usize>) -> Outcome<Value> {
        let a: Make = options("make_clip", &made_from)?;
        let name = a.name.trim().to_string();
        if name.is_empty() || name.chars().count() > 100 {
            return Err("Give the clip a name of 1 to 100 letters.".into());
        }
        if a.longest_pause.is_some_and(|p| !(0.2..=30.0).contains(&p)) {
            return Err("longest_pause must be between 0.2 and 30 seconds.".into());
        }
        let length = self.project.length;
        let start = a.start.as_ref().map(|t| time(t, "start")).transpose()?;
        let end = a.end.as_ref().map(|t| time(t, "end")).transpose()?;
        let from = match (&a.first_words, start) {
            (Some(words), near) => self.place(words, near, 0.0, length)?.0,
            (None, Some(t)) => t,
            (None, None) => return Err("make_clip needs start, first_words, or both.".into()),
        };
        let to = match (&a.last_words, end) {
            (Some(words), Some(near)) => self.place(words, Some(near), 0.0, length)?.1,
            (Some(words), None) => self.next(words, from, (from + 600.0).min(length))?,
            (None, Some(t)) => t.min(length),
            (None, None) => return Err("make_clip needs end, last_words, or both.".into()),
        };
        if to - from < 1.0 {
            return Err(format!("The clip would run from {} to {}. The end must come at least a second after the start, inside 0:00:00 to {}.", clock(from), clock(to), clock(length)));
        }
        let leave_out = a.leave_out.iter().map(|cut| self.part(cut, from, to)).collect::<Outcome<Vec<Piece>>>()?;
        let pieces = self.project.pieces(from, to, &leave_out, a.longest_pause);
        if pieces.is_empty() {
            return Err("Nothing is left after leaving those parts out.".into());
        }
        let mut clip = Clip { name: name.clone(), why: a.why, pieces, captions: a.captions, shape: a.shape, file: None, made_from };
        let at = replaces.or_else(|| self.project.clips.iter().position(|c| c.name == name));
        if let Some(old) = at.map(|at| &self.project.clips[at]) && looks_same(old, &clip) {
            clip.file = old.file.clone();
        }
        let spoken = self.project.spoken(&clip);
        let words: Vec<&str> = spoken.split(' ').collect();
        // A very long clip is not read back in full, to save tokens.
        let heard = if words.len() > 500 { format!("{} ... {}", words[..150].join(" "), words[words.len() - 150..].join(" ")) } else { spoken.clone() };
        let answer = json!({ "name": name, "seconds": tenth(clip.length()), "cuts": clip.pieces.len() - 1, "heard": heard });
        if clip.file.is_none() {
            self.to_make.insert(name);
        }
        self.changed = true;
        match at {
            Some(at) => self.project.clips[at] = clip,
            None => self.project.clips.push(clip),
        }
        Ok(answer)
    }

    /// A part to leave out of a clip that runs between two times.
    fn part(&mut self, cut: &Cut, from: f64, to: f64) -> Outcome<Piece> {
        let near = cut.start.as_ref().map(|t| time(t, "leave_out start")).transpose()?;
        let end = cut.end.as_ref().map(|t| time(t, "leave_out end")).transpose()?;
        let first = cut.first_words.as_ref().map(|words| self.place(words, near, from, to)).transpose()?;
        let start = first.map(|f| f.0).or(near).ok_or("Each leave_out needs first_words or start.")?;
        let stop = match (&cut.last_words, end) {
            (Some(words), Some(near)) => self.place(words, Some(near), from, to)?.1,
            (Some(words), None) => self.next(words, start, to)?,
            (None, end) => end.or(first.map(|f| f.1)).ok_or("Each leave_out needs last_words or end.")?,
        };
        if stop <= start || stop <= from || start >= to {
            return Err(format!("Cannot leave out {} to {}: it must be inside the clip ({} to {}), with its end after its start.", clock(start), clock(stop), clock(from), clock(to)));
        }
        Ok(Piece { start, end: stop })
    }

    fn change_clip(&mut self, name: &Value, changes: &Value) -> Outcome<Value> {
        let at = self.find_clip(name)?;
        let changes = changes.as_object().filter(|c| !c.is_empty()).ok_or("change_clip takes the name and what to change, like change_clip(\"My clip\", {captions: true}).")?;
        let Some(mut made_from) = self.project.clips[at].made_from.as_object().cloned() else {
            return Err("This clip was made by an older version. Make it again with make_clip.".into());
        };
        // Old words would pull a new time back, and an old time would hold new words back.
        for (time, words) in [("start", "first_words"), ("end", "last_words")] {
            if changes.contains_key(time) {
                made_from.remove(words);
            } else if changes.contains_key(words) {
                let edge = if time == "start" { self.project.clips[at].pieces.first().map(|p| p.start) } else { self.project.clips[at].pieces.last().map(|p| p.end) };
                made_from.insert(time.into(), json!(edge));
            }
        }
        for (key, value) in changes {
            if value.is_null() {
                made_from.remove(key);
            } else {
                made_from.insert(key.clone(), value.clone());
            }
        }
        let new_name = made_from.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if self.project.clips.iter().enumerate().any(|(i, c)| i != at && c.name == new_name) {
            return Err(format!("Another clip is already called \"{new_name}\"."));
        }
        let old_name = self.project.clips[at].name.clone();
        let answer = self.make_clip(made_from.into(), Some(at)).map_err(|e| e.replace("make_clip", "change_clip"))?;
        if old_name != new_name {
            self.to_make.remove(&old_name);
        }
        Ok(answer)
    }

    // ---- the open video ----

    fn open_video(&mut self, path: &Value) -> Outcome<Value> {
        let path = path.as_str().ok_or("open_video takes the full path of a video file.")?;
        let source = PathBuf::from(path.trim().trim_matches('"'));
        let file = std::fs::metadata(&source).ok().filter(|m| m.is_file()).ok_or_else(|| format!("There is no file at {}.", source.display()))?;
        if self.project.length > 0.0 && source.canonicalize().ok() == self.project.source.canonicalize().ok() {
            return self.status(&Value::Null);
        }
        if self.changed || !self.checks.is_empty() {
            return Err("Open another video at the start of a script, before changing clips.".into());
        }
        self.free_to_open()?;
        let length = self.wait_for(video::length(&source)).map_err(|_| "That file is not a video I can read.")?;
        let stem = source.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let short: String = stem.chars().filter(|c| c.is_alphanumeric()).take(24).collect();
        self.folder = self.editor.library.join(format!("{short}-{}", file.len()));
        let saved = Project::load(&self.folder);
        self.opening = Some(saved.is_none());
        self.project = match saved {
            Some(saved) => Project { source, ..saved },
            None => Project { source, length, ..Default::default() },
        };
        self.said.clear();
        self.status(&Value::Null)
    }

    fn free_to_open(&self) -> Outcome<()> {
        let d = self.editor.desk.lock().map_err(|e| e.to_string())?;
        if busy(&d) {
            return Err("Still busy with the video that is open. Run status({wait: 100}) first.".into());
        }
        Ok(())
    }

    fn status(&mut self, o: &Value) -> Outcome<Value> {
        let o: StatusOptions = options("status", o)?;
        let began = Instant::now();
        let limit = Duration::from_secs_f64(o.wait.clamp(0.0, 100.0)).min(self.time_left());
        let desk = self.editor.desk.clone();
        while desk.lock().is_ok_and(|d| busy(&d)) && began.elapsed() < limit {
            std::thread::sleep(Duration::from_millis(200));
        }
        self.stop_at.set(self.stop_at.get() + began.elapsed());
        let d = desk.lock().map_err(|e| e.to_string())?;
        if self.opening.is_none() {
            if !self.changed && self.project.loudness.len() != d.project.loudness.len() {
                self.project = d.project.clone(); // it has just finished listening
                self.said.clear();
            }
            take_files(&mut self.project.clips, &d);
        }
        if self.project.length == 0.0 {
            return Ok("No video is open. Use open_video.".into());
        }
        let clip = |c: &Clip| json!({ "name": c.name, "seconds": tenth(c.length()), "start": tenth(c.pieces[0].start), "file": c.file.as_deref().unwrap_or("being made") });
        let mut answer = json!({
            "video": self.project.source.file_name().unwrap_or_default().to_string_lossy(),
            "length": self.project.length.floor(),
            "words": self.project.words.len(),
            "ready": !self.project.loudness.is_empty(),
            "folder": self.folder.display().to_string(),
            "clips": self.project.clips.iter().map(clip).collect::<Vec<_>>(),
        });
        if self.opening == Some(true) {
            answer["now"] = "listening starts when this script ends; then use status({wait: 100})".into();
        } else if self.opening.is_none() {
            if let Some(w) = &d.working {
                answer["now"] = w.clone().into();
            }
            if let Some(p) = &d.problem {
                answer["problem"] = p.clone().into();
            }
        }
        Ok(answer)
    }

    // ---- the end of a script ----

    /// Make everything the script did real, in one step.
    fn commit(&mut self) -> Outcome<String> {
        if let Some(listen) = self.opening {
            self.free_to_open()?;
            std::fs::create_dir_all(&self.folder).map_err(|e| e.to_string())?;
            if self.changed {
                let old = Project::load(&self.folder).map_or(Vec::new(), |p| p.clips);
                self.project.save(&self.folder).map_err(|e| format!("Could not save: {e}"))?;
                self.remove_unused(old);
            }
            let mut d = self.editor.desk.lock().map_err(|e| e.to_string())?;
            *d = Desk { folder: self.folder.clone(), project: self.project.clone(), ..Default::default() };
            if listen {
                d.working = Some("getting the sound out".into());
                self.editor.start_listening(self.project.source.clone(), self.folder.clone());
            }
        } else if self.changed {
            let mut d = self.editor.desk.lock().map_err(|e| e.to_string())?;
            take_files(&mut self.project.clips, &d);
            let old = std::mem::replace(&mut d.project.clips, self.project.clips.clone());
            if let Err(e) = d.project.save(&d.folder) {
                d.project.clips = old;
                return Err(format!("Could not save: {e}"));
            }
            self.remove_unused(old);
            if !self.to_make.is_empty() {
                d.problem = None;
            }
        }
        let clips: Vec<&Clip> = self.project.clips.iter().filter(|c| self.to_make.contains(&c.name) && c.file.is_none()).collect();
        for clip in &clips {
            self.editor.start_export((*clip).clone());
        }
        Ok(match clips.len() {
            0 => String::new(),
            1 => "\n(Saved. Making 1 video file in the background.)".into(),
            n => format!("\n(Saved. Making {n} video files in the background.)"),
        })
    }

    /// Delete the files of old clips that no clip uses any more.
    fn remove_unused(&self, old: Vec<Clip>) {
        for file in old.into_iter().filter_map(|c| c.file) {
            if !self.project.clips.iter().any(|c| c.file.as_ref() == Some(&file)) {
                let _ = std::fs::remove_file(self.folder.join(file)); // may be open in a player, which is fine
            }
        }
    }

    /// Pictures of finished clips. Clips made by this same script are waited for.
    fn take_checks(&mut self, text: &mut String) {
        for name in std::mem::take(&mut self.checks) {
            let found = loop {
                let Ok(d) = self.editor.desk.lock() else { return };
                let Some(clip) = d.project.clips.iter().find(|c| c.name == name) else { break None };
                if let Some(file) = &clip.file {
                    break Some((d.folder.join(file), clip.length()));
                }
                if d.problem.is_some() || self.began.elapsed() > CHECK_TIME {
                    break None;
                }
                drop(d);
                std::thread::sleep(Duration::from_millis(200));
            };
            let picture = found.ok_or_else(|| "its file is not finished, see status()".to_string()).and_then(|(file, length)| {
                let times = [0.1, length * 0.33, length * 0.66, (length - 0.4).max(0.2)];
                let work = async { tokio::time::timeout(PICTURE_TIME, video::sheet(&file, &times, 320)).await };
                self.handle.block_on(work).map_err(|e| e.to_string())?.map_err(|e| e.to_string())
            });
            match picture {
                Ok(p) => self.pictures.push((format!("\"{name}\", times inside the clip:"), p)),
                Err(e) => *text += &format!("\n(No picture of \"{name}\": {e}.)"),
            }
        }
    }
}

fn joined(words: &[Word]) -> String {
    words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
}

fn not_said(words: &str, from: f64, to: f64) -> String {
    format!("\"{words}\" is not said between {} and {}. Copy words exactly as read_words shows them.", clock(from), clock(to))
}

fn looks_same(a: &Clip, b: &Clip) -> bool {
    a.pieces == b.pieces && a.captions == b.captions && a.shape == b.shape
}

/// Files may be finished while a script runs. Bring them into its copy of the clips.
fn take_files(clips: &mut [Clip], d: &Desk) {
    for c in clips.iter_mut().filter(|c| c.file.is_none()) {
        c.file = d.project.clips.iter().find(|o| o.name == c.name && looks_same(o, c)).and_then(|o| o.file.clone());
    }
}

fn busy(d: &Desk) -> bool {
    d.working.is_some() || (d.problem.is_none() && d.project.clips.iter().any(|c| c.file.is_none()))
}
