//! One JPEG for Claude with several moments on it, each with its time written on the picture.
//! A moment of a file is cut straight from the file. A moment of an edit is drawn as it will be
//! exported, with everything on top (`Shot::Edit`).

use std::sync::Arc;

use editor_core::captions::captions;
use editor_core::layers::layers_at_in;
use editor_core::{Frames, Refused, lay_out, refused};
use editor_messages::ExportSize;

use crate::Shot;
use crate::render::Renderer;
use crate::work::Shared;

// Two levels of escaping: the graph reads one, then the option reads the other.
const FONT: &str = "C\\\\:/Windows/Fonts/arial.ttf";

impl Shared {
    pub fn make_sheet(
        self: &Arc<Self>,
        shots: &[Shot],
        width: u32,
        grid: bool,
    ) -> Result<Vec<u8>, Refused> {
        if shots.is_empty() {
            return Err(refused("no_shots", "Say which moments to show."));
        }
        if shots.len() > 24 {
            return Err(refused(
                "too_many_shots",
                "A sheet holds at most 24 moments. Ask for fewer.",
            ));
        }
        let width = width.clamp(120, 1280) & !1;
        let now = self.desk.now();
        let work = self.desk.folder().join("cache").join(format!(
            "sheet-{}-{}",
            std::process::id(),
            shots.len()
        ));
        std::fs::create_dir_all(&work)
            .map_err(|e| refused("cannot_write", format!("Can't make a work folder: {e}")))?;
        let result = self.sheet_in(&work, shots, width, grid, &now);
        let _ = std::fs::remove_dir_all(&work);
        result
    }

    fn sheet_in(
        self: &Arc<Self>,
        work: &std::path::Path,
        shots: &[Shot],
        width: u32,
        grid: bool,
        now: &editor_desk::Now,
    ) -> Result<Vec<u8>, Refused> {
        let mut command = self.tools.ffmpeg();
        let mut labels = Vec::new();
        let mut cell = (width, (width * 9 / 16) & !1);
        for (i, shot) in shots.iter().enumerate() {
            match *shot {
                Shot::File { media, at } => {
                    let file = now.project.media(media).ok_or_else(|| {
                        refused("no_such_media", format!("There is no file m{}.", media.0))
                    })?;
                    if i == 0
                        && let Some((w, h)) = file.kind.size()
                    {
                        cell.1 =
                            (u64::from(width) * u64::from(h) / u64::from(w.max(1))) as u32 & !1;
                    }
                    crate::tools::seek(
                        &mut command,
                        at.seconds(),
                        matches!(file.kind, editor_core::MediaKind::Image { .. }),
                    );
                    command.arg("-i").arg(&file.path);
                    labels.push(format!("m{} {}", media.0, clock(at.seconds())));
                }
                Shot::Edit { timeline, at } => {
                    let t = now.project.timeline(timeline).ok_or_else(|| {
                        refused(
                            "no_such_timeline",
                            format!("There is no edit t{}.", timeline.0),
                        )
                    })?;
                    let layout = lay_out(t);
                    let (w, h) = crate::export::output_size(&now.project, t, ExportSize::Preview, false);
                    // The picture is drawn at the size of the sheet, not larger.
                    let (w, h) = (
                        width,
                        (u64::from(width) * u64::from(h) / u64::from(w)) as u32 & !1,
                    );
                    if i == 0 {
                        cell = (w, h);
                    }
                    let words = captions(&now.project, &now.library, t, &layout);
                    let mut renderer =
                        Renderer::new(self.clone(), now.project.clone(), t.rate, w, h);
                    // A file that is gone is left out of the picture: the person is told by whoever asked.
                    let layers: Vec<_> =
                        layers_at_in(
                            &now.project,
                            Some(&now.library),
                            t,
                            &layout,
                            &words,
                            at.max(Frames::ZERO),
                        )
                            .into_iter()
                            .filter(|l| !uses_missing_file(&now.project, l))
                            .collect();
                    let picture = renderer.draw_without_unreadable(&layers)?;
                    let file = work.join(format!("{i}.png"));
                    picture.save_png(&file).map_err(|e| {
                        refused("cannot_write", format!("Can't save a picture: {e}"))
                    })?;
                    command.arg("-i").arg(&file);
                    labels.push(format!("t{} {}", timeline.0, clock(at.seconds(t.rate))));
                }
            }
        }
        let size = (cell.0, cell.1);
        let mut filter = String::new();
        for (i, label) in labels.iter().enumerate() {
            let text = label.replace(':', "\\\\\\:");
            let fontsize = (size.0 / 14).clamp(12, 28);
            let lines = if grid { grid_filter(size.0) } else { String::new() };
            filter += &format!(
                "[{i}:v]trim=end_frame=1,setpts=0,scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,format=yuv420p,{lines}drawtext=fontfile={FONT}:text={text}:x=6:y=6:fontsize={fontsize}:fontcolor=white:box=1:boxcolor=black@0.75:boxborderw=4[s{i}];",
                w = size.0,
                h = size.1
            );
        }
        for i in 0..labels.len() {
            filter += &format!("[s{i}]");
        }
        let columns = labels.len().min(3);
        let rows = labels.len().div_ceil(columns);
        filter += &format!(
            "concat=n={}:v=1,tile={columns}x{rows}:padding=4",
            labels.len()
        );
        command.args([
            "-filter_complex",
            &filter,
            "-frames:v",
            "1",
            "-q:v",
            "5",
            "-f",
            "mjpeg",
            "-",
        ]);
        self.procs.run_ok(command)
    }
}

/// The numbered grid: a line at every tenth, and 0.1 to 0.9 along the top and the left.
fn grid_filter(width: u32) -> String {
    let small = (width / 40).clamp(9, 16);
    let mut f = String::from("drawgrid=w=iw/10:h=ih/10:t=1:c=white@0.5,");
    for k in 1..10 {
        for (x, y) in [(format!("w*{k}/10+2"), "2".to_string()), ("2".to_string(), format!("h*{k}/10+2"))] {
            f += &format!(
                "drawtext=fontfile={FONT}:text=0.{k}:x={x}:y={y}:fontsize={small}:fontcolor=yellow:box=1:boxcolor=black@0.55:boxborderw=1,"
            );
        }
    }
    f
}

/// A layer drawn from a file that is not there any more, or is not the one that was added.
fn uses_missing_file(project: &editor_core::Project, layer: &editor_core::layers::Layer) -> bool {
    use editor_core::layers::Paint;
    let (Paint::Image { media }
    | Paint::Frozen { media, .. }
    | Paint::Video { media, .. }
    | Paint::Loop { media, .. }) = &layer.paint
    else {
        return false;
    };
    project.media(*media).is_some_and(|m| {
        !std::path::Path::new(&m.path).exists() || crate::probe::content_changed(m)
    })
}

/// "1:02:03.5", "2:03.5" or "3.5".
fn clock(seconds: f64) -> String {
    let tenths = (seconds.max(0.0) * 10.0).round() as u64;
    let (s, t) = (tenths / 10, tenths % 10);
    if s >= 3600 {
        format!("{}:{:02}:{:02}.{t}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}.{t}", s / 60, s % 60)
    }
}
