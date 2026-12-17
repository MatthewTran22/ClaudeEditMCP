//! The Windows clipboard: files copied in Explorer, a picture from a screenshot or another program, and
//! our own mark that says "what was copied last was copied in the editor".

use std::io::Cursor;
use std::path::PathBuf;

use clipboard_win::formats::{Bitmap, CF_BITMAP, CF_HDROP, FileList, RawData};
use clipboard_win::{get_clipboard, is_format_avail, register_format, set_clipboard};
use editor_core::{Refused, refused};
use editor_engine::Clipboard;

/// The name of our own clipboard format.
const OUR_MARK: &str = "EditorClips";
/// What programs such as Chrome, Paint and the Snipping Tool call a PNG on the clipboard.
const PNG_NAME: &str = "PNG";

fn cannot(what: &str, e: impl std::fmt::Display) -> Refused {
    refused("clipboard", format!("Can't {what} the clipboard: {e}"))
}

pub fn mark() -> Result<(), Refused> {
    let format = register_format(OUR_MARK).ok_or_else(|| cannot("use", "no format"))?;
    set_clipboard(RawData(format.get()), b"1").map_err(|e| cannot("write to", e))
}

/// What was copied last, in any program.
pub fn read() -> Result<Clipboard, Refused> {
    if register_format(OUR_MARK).is_some_and(|f| is_format_avail(f.get())) {
        return Ok(Clipboard::Ours);
    }
    if is_format_avail(CF_HDROP) {
        let files: Vec<String> = get_clipboard(FileList).map_err(|e| cannot("read", e))?;
        let files = files.into_iter().map(PathBuf::from).collect();
        return Ok(Clipboard::Files(files));
    }
    if let Some(png) = register_format(PNG_NAME).filter(|f| is_format_avail(f.get())) {
        let bytes: Vec<u8> = get_clipboard(RawData(png.get())).map_err(|e| cannot("read", e))?;
        return Ok(Clipboard::Picture(bytes));
    }
    if is_format_avail(CF_BITMAP) {
        let bmp: Vec<u8> = get_clipboard(Bitmap).map_err(|e| cannot("read", e))?;
        return Ok(Clipboard::Picture(bmp_to_png(&bmp)?));
    }
    Ok(Clipboard::Empty)
}

fn bmp_to_png(bmp: &[u8]) -> Result<Vec<u8>, Refused> {
    let picture = image::load_from_memory_with_format(bmp, image::ImageFormat::Bmp)
        .map_err(|e| cannot("understand the picture on", e))?;
    let mut png = Cursor::new(Vec::new());
    picture
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| cannot("convert the picture on", e))?;
    Ok(png.into_inner())
}

#[cfg(test)]
/// For tests: put a picture there the way another program does.
pub fn put_picture(png: &[u8]) -> Result<(), Refused> {
    let format = register_format(PNG_NAME).ok_or_else(|| cannot("use", "no format"))?;
    set_clipboard(RawData(format.get()), png).map_err(|e| cannot("write to", e))
}

#[cfg(test)]
/// For tests: put files there the way Explorer does.
pub fn put_files(paths: &[String]) -> Result<(), Refused> {
    use clipboard_win::{Clipboard, Setter};
    let _open = Clipboard::new_attempts(10).map_err(|e| cannot("open", e))?;
    FileList
        .write_clipboard(paths)
        .map_err(|e| cannot("write to", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use editor_engine::{Engine, Options};
    use editor_messages::Request;

    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

    /// These write to the real Windows clipboard, so they only run when asked:
    /// `cargo test -p editor-desktop -- --ignored --test-threads=1`
    #[test]
    #[ignore = "overwrites the clipboard"]
    fn pasting_a_picture_a_file_and_our_own_mark() {
        let home = std::env::temp_dir().join(format!("editor-clip-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let window = crate::DesktopWindow::default();
        let engine = Engine::start(Options {
            home: home.join("home"),
            project: None,
            window: Box::new(window),
            tools: editor_media::Tools::find(),
        })
        .unwrap();
        let png = base64::engine::general_purpose::STANDARD
            .decode(PNG)
            .unwrap();
        let paste = || editor_messages::Request::Paste {
            timeline: editor_core::TimelineId(1),
            at: editor_core::Frames(0),
            list_only: true,
        };

        // A picture, as a screenshot tool leaves it.
        put_picture(&png).unwrap();
        assert!(matches!(read().unwrap(), Clipboard::Picture(bytes) if bytes == png));
        engine.answer(paste()).unwrap();
        // Files, as Explorer leaves them.
        let file = home.join("from explorer.png");
        std::fs::write(&file, &png).unwrap();
        put_files(&[file.to_string_lossy().to_string()]).unwrap();
        assert!(matches!(read().unwrap(), Clipboard::Files(files) if files == [file.clone()]));
        engine.answer(paste()).unwrap();
        let names: Vec<String> = engine
            .open()
            .desk
            .now()
            .project
            .media
            .iter()
            .map(|m| m.name.clone())
            .collect();
        assert!(
            names.iter().any(|n| n.starts_with("Pasted image")),
            "{names:?}"
        );
        assert!(names.iter().any(|n| n == "from explorer.png"), "{names:?}");
        // Our own mark wins until something else is copied.
        mark().unwrap();
        assert!(matches!(read().unwrap(), Clipboard::Ours));
        put_picture(&png).unwrap();
        assert!(matches!(read().unwrap(), Clipboard::Picture(_)));
        let _ = engine.answer(Request::Undo);
        engine.close();
        let _ = std::fs::remove_dir_all(&home);
    }
}
