// Everything that touches the video itself. ffmpeg and Whisper do the heavy work as separate programs.
use std::io::{Error, Read, Result};
use std::path::{Path, PathBuf};

use tokio::process::Command;

use crate::project::{Clip, Piece, Project, Shape, Word, clock, fix_long_words};

async fn run(command: &mut Command) -> Result<Vec<u8>> {
    let out = command.kill_on_drop(true).output().await?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let text = String::from_utf8_lossy(&out.stderr);
    let end: Vec<&str> = text.lines().rev().take(4).collect();
    Err(Error::other(format!("video program failed: {}", end.join(" | "))))
}

fn ffmpeg() -> Command {
    let mut c = Command::new("ffmpeg");
    c.args(["-y", "-v", "error", "-nostdin"]);
    c
}

pub async fn length(file: &Path) -> Result<f64> {
    let out = run(Command::new("ffprobe").args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(file)).await?;
    String::from_utf8_lossy(&out).trim().parse().map_err(Error::other)
}

pub async fn extract_audio(source: &Path, folder: &Path) -> Result<PathBuf> {
    let wav = folder.join("audio.wav");
    run(ffmpeg().arg("-i").arg(source).args(["-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le"]).arg(&wav)).await?;
    Ok(wav)
}

/// How loud each second is, from 0 to 100, read straight from the sound file.
pub fn loudness(wav: &Path) -> Result<Vec<u8>> {
    let mut file = std::io::BufReader::new(std::fs::File::open(wav)?);
    file.read_exact(&mut [0u8; 44])?; // the header
    let mut out = Vec::new();
    let mut second = vec![0u8; 32000];
    while file.read_exact(&mut second).is_ok() {
        let total: f64 = second.chunks_exact(2).map(|b| (i16::from_le_bytes([b[0], b[1]]) as f64 / 32768.0).powi(2)).sum();
        let decibels = 10.0 * (total / 16000.0).max(1e-9).log10();
        out.push((decibels * 1.5 + 100.0).clamp(0.0, 100.0) as u8);
    }
    Ok(out)
}

/// Speech to text on this computer. Gives one entry per word.
pub async fn hear(wav: &Path, folder: &Path, tools: &Path) -> Result<Vec<Word>> {
    let models = tools.join("models");
    run(Command::new(tools.join("whisper").join("whisper-cli.exe"))
        .arg("-m").arg(models.join("turbo.bin"))
        .arg("--vad").arg("-vm").arg(models.join("vad.bin"))
        // Showing it well written speech makes it use punctuation, which helps Claude see where a sentence ends.
        .args(["--carry-initial-prompt", "--prompt", "Hello, everyone! Welcome back to the stream. Are you ready? Okay, let's go."])
        .args(["-l", "auto", "-ml", "1", "-sow", "-oj", "-np", "-of"]).arg(folder.join("heard"))
        .arg("-f").arg(wav)).await?;
    words_from(&std::fs::read(folder.join("heard.json"))?)
}

fn words_from(json: &[u8]) -> Result<Vec<Word>> {
    let heard: serde_json::Value = serde_json::from_str(&String::from_utf8_lossy(json)).map_err(Error::other)?;
    let list = heard["transcription"].as_array().ok_or_else(|| Error::other("Whisper gave no words"))?;
    let mut words: Vec<Word> = Vec::new();
    for w in list {
        let text = w["text"].as_str().unwrap_or("").trim();
        if text.is_empty() || text.starts_with(['[', '(']) || text == "♪" {
            continue;
        }
        let start = w["offsets"]["from"].as_f64().unwrap_or(0.0) / 1000.0;
        let end = w["offsets"]["to"].as_f64().unwrap_or(0.0) / 1000.0;
        // Keep the times in order, whatever Whisper says.
        let start = words.last().map_or(start, |last| start.max(last.start + 0.01));
        if let Some(last) = words.last_mut() {
            last.end = last.end.min(start);
        }
        words.push(Word { start, end: end.max(start + 0.05), text: text.to_string() });
    }
    fix_long_words(&mut words);
    Ok(words)
}

/// A few moments on one small picture, each stamped with its time. Jumps straight to each moment, so length does not matter.
pub async fn sheet(file: &Path, times: &[f64], width: u32) -> Result<Vec<u8>> {
    let mut command = ffmpeg();
    let mut filter = String::new();
    for (i, t) in times.iter().enumerate() {
        command.args(["-ss", &format!("{t:.2}"), "-i"]).arg(file);
        let stamp = clock(*t).replace(':', "\\\\\\:");
        filter += &format!("[{i}:v]trim=end_frame=1,setpts=0,scale={width}:-2,setsar=1,format=yuv420p,drawtext=text={stamp}:x=6:y=6:fontsize=18:fontcolor=white:box=1:boxcolor=black@0.75:boxborderw=4[s{i}];");
    }
    for i in 0..times.len() {
        filter += &format!("[s{i}]");
    }
    let columns = times.len().min(4);
    let rows = times.len().div_ceil(columns);
    filter += &format!("concat=n={}:v=1,tile={columns}x{rows}:padding=4", times.len());
    run(command.args(["-filter_complex", &filter, "-frames:v", "1", "-q:v", "6", "-f", "mjpeg", "-"])).await
}

/// Make the finished file. Each piece is made by itself and then joined, so memory stays small however long the video is.
pub async fn export(project: &Project, clip: &Clip, folder: &Path, file: &str, mut progress: impl FnMut(usize)) -> Result<()> {
    let work = folder.join("making");
    if work.exists() {
        std::fs::remove_dir_all(&work)?;
    }
    std::fs::create_dir_all(&work)?;
    let mut list = String::new();
    for (i, piece) in clip.pieces.iter().enumerate() {
        progress(i);
        make_piece(project, clip, *piece, &work, i).await?;
        list += &format!("file '{i}.mkv'\n");
    }
    std::fs::write(work.join("list.txt"), list)?;
    run(ffmpeg().current_dir(&work).args(["-f", "concat", "-i", "list.txt", "-c:v", "copy", "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart", "done.mp4"])).await?;
    std::fs::rename(work.join("done.mp4"), folder.join(file))?;
    std::fs::remove_dir_all(&work)
}

async fn make_piece(project: &Project, clip: &Clip, p: Piece, work: &Path, i: usize) -> Result<()> {
    let length = p.end - p.start;
    let mut picture = vec!["fps=30".to_string()];
    match clip.shape {
        Shape::Original => {}
        Shape::TallCrop => picture.push("crop=trunc(ih*9/16/2)*2:ih,scale=720:1280,setsar=1".into()),
        Shape::TallFit => picture.push("split[a][b];[a]scale=720:1280:force_original_aspect_ratio=increase,crop=720:1280,gblur=sigma=28,eq=brightness=-0.12[back];[b]scale=720:-2[front];[back][front]overlay=0:(H-h)/2,setsar=1".into()),
    }
    if clip.captions {
        let name = format!("{i}.ass");
        std::fs::write(work.join(&name), captions(project.words_between(p.start, p.end), p, clip.shape != Shape::Original))?;
        picture.push(format!("ass={name}"));
    }
    let fade = (length - 0.015).max(0.0); // tiny fades so the joins do not click
    let sound = format!("afade=t=in:d=0.015,afade=t=out:st={fade:.3}:d=0.015,aresample=48000");
    let graphics_card = ["-c:v", "h264_nvenc", "-preset", "p5", "-cq", "21"];
    let processor = ["-c:v", "libx264", "-preset", "veryfast", "-crf", "20"];
    let make = async |encoder: &[&str]| {
        run(ffmpeg().current_dir(work)
            .args(["-ss", &format!("{:.3}", p.start), "-t", &format!("{length:.3}"), "-i"]).arg(&project.source)
            .args(["-vf", &picture.join(","), "-af", &sound, "-ac", "2"]).args(encoder)
            .args(["-pix_fmt", "yuv420p", "-c:a", "pcm_s16le", &format!("{i}.mkv")])).await
    };
    if make(&graphics_card).await.is_err() {
        make(&processor).await?;
    }
    Ok(())
}

/// Four words at a time, shown as they are said.
fn captions(words: &[Word], p: Piece, tall: bool) -> String {
    let (w, h, size, up) = if tall { (720, 1280, 64, 260) } else { (1280, 720, 54, 60) };
    let mut t = format!("[Script Info]\nPlayResX: {w}\nPlayResY: {h}\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, OutlineColour, BackColour, Bold, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV\nStyle: Main,Arial Black,{size},&H00FFFFFF,&H00000000,&H00000000,-1,1,5,0,2,50,50,{up}\n\n[Events]\nFormat: Start, End, Style, Text\n");
    let stamp = |s: f64| {
        let c = ((s - p.start).clamp(0.0, p.end - p.start) * 100.0) as u64;
        format!("{}:{:02}:{:02}.{:02}", c / 360000, c / 6000 % 60, c / 100 % 60, c % 100)
    };
    for group in words.chunks(4) {
        // Braces and backslashes would be read as styling commands.
        let text = group.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ").replace(['{', '}', '\\', '\n'], "");
        t += &format!("Dialogue: {},{},Main,{text}\n", stamp(group[0].start), stamp(group[group.len() - 1].end));
    }
    t
}
