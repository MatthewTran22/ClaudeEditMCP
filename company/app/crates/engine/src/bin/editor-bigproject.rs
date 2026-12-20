//! Makes the big test project: `editor-bigproject <new folder> [video]`. The video is read, never changed.

use std::path::PathBuf;

use editor_engine::{Engine, NoWindow, Options, bigproject};
use editor_media::Tools;

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().unwrap_or_else(|| "big-project".into()));
    let video = PathBuf::from(
        args.next().unwrap_or_else(|| {
            let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
            PathBuf::from(home).join("Downloads").join("videoplayback.mp4").to_string_lossy().into_owned()
        }),
    );
    let result = (|| {
        // Opening the folder once asks the real code to look at the video.
        let home = folder.with_extension("home");
        let engine = Engine::start(Options {
            home,
            project: Some(folder.clone()),
            window: Box::new(NoWindow),
            tools: Tools::find(),
        })?;
        let media = engine.open().media.probe(&video)?;
        engine.close();
        if std::env::args().any(|a| a == "--like-a-real-edit") {
            bigproject::make_like_a_real_edit(&folder, media)
        } else {
            bigproject::make(&folder, media)
        }
    })();
    match result {
        Ok(made) => println!("{made:?}"),
        Err(problem) => {
            eprintln!("{}", problem.message);
            std::process::exit(1);
        }
    }
}
