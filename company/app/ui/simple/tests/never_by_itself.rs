//! SLICES.md: nothing ever plays by itself. Only a press on Play by the person starts sound, so no page of
//! the app may ask a video or sound to start on its own.

use std::fs;
use std::path::Path;

fn pages(folder: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if name != "dist" && name != "target" {
                pages(&path, found);
            }
        } else if name != "never_by_itself.rs"
            && matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("rs" | "html")
            )
        {
            for (number, line) in fs::read_to_string(&path).unwrap().lines().enumerate() {
                // A comment may say the word: it is the attribute that starts the sound.
                if !line.trim_start().starts_with("//") && line.to_lowercase().contains("autoplay")
                {
                    found.push(format!("{}:{}", path.display(), number + 1));
                }
            }
        }
    }
}

#[test]
fn no_page_has_autoplay() {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    pages(&ui, &mut found);
    assert!(found.is_empty(), "autoplay in {found:?}");
}
