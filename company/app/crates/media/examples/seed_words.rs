//! TEST ONLY. Puts the words of the founder's demo into a project, so the rest of the app can be tried
//! while Whisper's model (turbo.bin) is missing. These words come from the demo, NOT from our Whisper step.
//! The app does not use this program. Run it while the app is closed:
//!
//!   seed_words <project folder> <media id> <words json>
//!
//! The words json has `words` (start, end, text, in seconds), like the demo's project.json.

use std::path::Path;
use std::time::{Duration, Instant};

use editor_core::{HeardPart, MediaId, Word};
use editor_desk::Desk;
use editor_media::ears::Ears;
use editor_media::words::{Heard, correct_at_delay, span_of};
use editor_media::{MediaRoom, Tools};

fn main() {
    if let Err(problem) = run() {
        eprintln!("seed_words: {problem}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let [_, folder, id, json] = args.as_slice() else {
        return Err("use: seed_words <project folder> <media id> <words json>".into());
    };
    let id = MediaId(id.parse().map_err(|_| "the media id must be a number")?);
    let tools = Tools::find();
    // With the model there, real Whisper would listen to the same file and race with this.
    if tools.whisper_model().exists() {
        return Err(format!(
            "{} exists: let Whisper listen, this seeding is only for when it is missing.",
            tools.whisper_model().display()
        ));
    }
    println!("WORDS FROM THE DEMO (the founder's editor), not from our Whisper step. Test only.");

    let text = std::fs::read(json).map_err(|e| format!("can't read {json}: {e}"))?;
    let all: serde_json::Value =
        serde_json::from_slice(&text).map_err(|e| format!("{json} is not json: {e}"))?;
    let list = all
        .get("words")
        .unwrap_or(&all)
        .as_array()
        .ok_or("no list of words in the json")?;
    let heard: Vec<Heard> = list
        .iter()
        .filter_map(|w| {
            Some(Heard {
                start: w["start"].as_f64()?,
                end: w["end"].as_f64()?,
                text: w["text"].as_str()?.to_string(),
            })
        })
        .collect();
    println!("{} words read", heard.len());

    let (events, _) = tokio::sync::broadcast::channel(256);
    let desk = std::sync::Arc::new(
        Desk::open(Path::new(folder), "Seeded", events).map_err(|e| e.message)?,
    );
    let media = MediaRoom::start(desk.clone(), tools);
    media.new_files(&[id]);
    let length = desk
        .now()
        .project
        .media(id)
        .and_then(|m| m.kind.length())
        .ok_or("that media id is not in the project, or has no length")?
        .seconds();
    let dir = media
        .cache_folder(id)
        .ok_or("no cache folder for that file")?;

    let began = Instant::now();
    while !(dir.join("audio16k.s16").exists() && dir.join("loud.bin").exists()) {
        if began.elapsed() > Duration::from_secs(30 * 60) {
            media.stop();
            return Err("the sound was not ready after 30 minutes".into());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let loudness =
        std::fs::read(dir.join("loud.bin")).map_err(|e| format!("can't read loud.bin: {e}"))?;
    let ears = Ears::new(loudness.clone());

    // Delay 0: these times did not come from -dtw, so nothing is measured or taken off.
    let words = correct_at_delay(&heard, &ears, 0.0, length, 0.0);
    println!("{} words kept after the edge correction", words.len());
    let part = HeardPart {
        span: span_of(0.0, length),
        words: words.clone(),
        quiet: ears.quiet_spans(0.0, length),
        finished: true,
    };
    desk.heard(id, part, Some(loudness));
    desk.wait_until_saved();
    desk.save_whole();
    desk.wait_until_saved();
    media.stop();

    report(&words, &ears);
    Ok(())
}

/// Twenty words that follow a pause of 1 s or more, spread over the stream, against where the sound begins.
fn report(words: &[Word], ears: &Ears) {
    let mut after_pause = Vec::new();
    let mut no_onset = 0;
    for pair in words.windows(2) {
        let gap = pair[1].start.seconds() - pair[0].end.seconds();
        if gap >= 1.0 && !pair[1].unsure {
            match onset(ears, pair[1].start.seconds()) {
                Some(sound) => {
                    after_pause.push((pair[1].start.seconds(), sound, pair[1].text.clone()))
                }
                None => no_onset += 1,
            }
        }
    }
    let close = after_pause
        .iter()
        .filter(|(s, o, _)| (s - o).abs() <= 0.1)
        .count();
    println!(
        "{no_onset} words after a pause of 1 s or more have no clear sound onset beside them (noise under the pause), and are left out."
    );
    println!(
        "{} words follow a pause of 1 s or more and have one; {} of them start within 0.1 s of the sound",
        after_pause.len(),
        close
    );
    let step = (after_pause.len() / 20).max(1);
    let mut near = 0;
    for (start, sound, text) in after_pause.iter().step_by(step).take(20) {
        let ok = (start - sound).abs() <= 0.1;
        near += usize::from(ok);
        println!(
            "  {start:9.2}  sound begins {sound:9.2}  off {:+.2}  {}  {text}",
            start - sound,
            if ok { "ok" } else { "OFF" }
        );
    }
    println!("of the 20 shown, {near} are within 0.1 s");
}

/// Where the sound begins nearest to the word: a moment louder than 60% of the loudest one around, after
/// at least 150 ms that were not. Found from the loudness alone, so it does not depend on the word list.
fn onset(ears: &Ears, word_start: f64) -> Option<f64> {
    let from = ((word_start - 1.0).max(0.0) * 100.0) as usize;
    let to = (((word_start + 0.5) * 100.0) as usize).min(ears.loudness.len());
    if from + 15 >= to {
        return None;
    }
    let level = f32::from(ears.loudness[from..to].iter().copied().max().unwrap_or(0)) * 0.6;
    let loud = |i: usize| f32::from(ears.loudness[i]) > level;
    let rises = (from + 15..to).filter(|&i| loud(i) && (i - 15..i).all(|j| !loud(j)));
    rises
        .map(|i| i as f64 / 100.0)
        .min_by(|a, b| (a - word_start).abs().total_cmp(&(b - word_start).abs()))
}
