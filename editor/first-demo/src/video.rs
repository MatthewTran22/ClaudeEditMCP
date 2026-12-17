// Everything that touches the video itself. ffmpeg does the heavy work.
use crate::Clip;
use std::io::{Error, Result};
use tokio::process::Command;

const WIDTH: u32 = 720;
const HEIGHT: u32 = 1280;

async fn run(program: &str, folder: &str, args: &[String]) -> Result<Vec<u8>> {
    let out = Command::new(program).current_dir(folder).args(args).output().await?;
    if out.status.success() { return Ok(out.stdout); }
    Err(Error::other(format!("{program} failed: {}", String::from_utf8_lossy(&out.stderr))))
}

fn args(list: &[&str]) -> Vec<String> { list.iter().map(|s| s.to_string()).collect() }

pub async fn length(file: &str) -> Result<f64> {
    let out = run("ffprobe", ".", &args(&["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", file])).await?;
    String::from_utf8_lossy(&out).trim().parse().map_err(Error::other)
}

/// Twenty frames on one picture, each stamped with its time, so an AI can skim the footage cheaply.
pub async fn contact_sheet(folder: &str, length: f64) -> Result<Vec<u8>> {
    let gap = length / 20.0;
    let filter = format!("fps=1/{gap},scale=200:-2,drawtext=text='%{{pts\\:flt}}':x=6:y=6:fontsize=24:fontcolor=white:box=1:boxcolor=black@0.7:boxborderw=5,tile=10x2:padding=6");
    run("ffmpeg", folder, &args(&["-v", "error", "-i", "raw.mp4", "-vf", &filter, "-frames:v", "1", "-q:v", "5", "-f", "mjpeg", "-"])).await
}

pub async fn frame(folder: &str, at: f64) -> Result<Vec<u8>> {
    run("ffmpeg", folder, &args(&["-v", "error", "-ss", &at.to_string(), "-i", "raw.mp4", "-frames:v", "1", "-vf", "scale=480:-2", "-q:v", "4", "-f", "mjpeg", "-"])).await
}

/// Cut, zoom, join and burn in captions. Returns the finished length.
pub async fn export(folder: &str, clips: &[Clip]) -> Result<f64> {
    std::fs::write(format!("{folder}/captions.ass"), captions(clips))?;
    let mut filter = String::new();
    for (i, c) in clips.iter().enumerate() {
        let (s, e, z) = (c.start, c.end, c.zoom);
        let fade = e - s - 0.02; // tiny fades so cuts do not click
        filter += &format!("[0:v]trim={s}:{e},setpts=PTS-STARTPTS,scale=-2:trunc({HEIGHT}*{z}/2)*2,crop={WIDTH}:{HEIGHT}:(iw-ow)/2:(ih-oh)/3,setsar=1[v{i}];");
        filter += &format!("[0:a]atrim={s}:{e},asetpts=PTS-STARTPTS,afade=t=in:d=0.02,afade=t=out:st={fade}:d=0.02[a{i}];");
    }
    for i in 0..clips.len() { filter += &format!("[v{i}][a{i}]"); }
    filter += &format!("concat=n={}:v=1:a=1[joined][a];[joined]ass=captions.ass[v]", clips.len());
    run("ffmpeg", folder, &args(&["-y", "-v", "error", "-i", "raw.mp4", "-filter_complex", &filter, "-map", "[v]", "-map", "[a]",
        "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p", "-c:a", "aac", "-movflags", "+faststart", "finished.mp4"])).await?;
    length(&format!("{folder}/finished.mp4")).await
}

fn captions(clips: &[Clip]) -> String {
    let mut t = format!("[Script Info]\nPlayResX: {WIDTH}\nPlayResY: {HEIGHT}\nWrapStyle: 0\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, OutlineColour, BackColour, Bold, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV\nStyle: Main,Arial Black,58,&H00FFFFFF,&H00000000,&H00000000,-1,1,6,0,2,60,60,170\n\n[Events]\nFormat: Start, End, Style, Text\n");
    let mut now = 0.0;
    for c in clips {
        let end = now + c.end - c.start;
        // Braces and backslashes would be read as styling commands.
        let text = c.caption.replace(['{', '}', '\\'], "").replace(['\n', '\r'], " ");
        if !text.trim().is_empty() { t += &format!("Dialogue: {},{},Main,{}\n", clock(now), clock(end), text.trim()); }
        now = end;
    }
    t
}

fn clock(s: f64) -> String {
    let hundredths = (s * 100.0).round() as u64;
    format!("{}:{:02}:{:02}.{:02}", hundredths / 360000, hundredths / 6000 % 60, hundredths / 100 % 60, hundredths % 100)
}
