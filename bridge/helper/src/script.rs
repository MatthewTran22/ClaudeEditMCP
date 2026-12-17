//! Finds out which new videos a script made, by comparing the project file from before and after it ran.
//! A check written in JavaScript would run in the same world as Claude's script, and a script can change
//! that world. The project file is written by the editor itself, so it cannot be changed from there.
//! The real app can ask for the permit inside the program instead, right where a video is made.
use std::path::Path;
use std::time::SystemTime;

use serde_json::Value;

/// One clip as the project file has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub name: String,
    /// The finished video, empty while it is being made
    pub file: Option<String>,
    /// Everything else about the clip, so a change to it can be told from no change
    pub rest: Value,
}

/// None when the file cannot be read right now. A project with no file yet has no clips.
pub fn clips(folder: &str) -> Option<Vec<Seen>> {
    let bytes = match std::fs::read(Path::new(folder).join("project.json")) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let project: Value = serde_json::from_slice(&bytes).ok()?;
    let seen = project["clips"].as_array()?.iter().map(|clip| {
        let mut rest = clip.clone();
        let file = rest
            .as_object_mut()
            .and_then(|o| o.remove("file"))
            .and_then(|f| f.as_str().map(String::from));
        Seen {
            name: clip["name"].as_str().unwrap_or_default().into(),
            file,
            rest,
        }
    });
    Some(seen.collect())
}

/// The finished clips that were already there before a script began, when nothing else is known of the project.
pub fn older_than(folder: &str, clips: &[Seen], began: SystemTime) -> Vec<Seen> {
    let is_older = |clip: &&Seen| {
        let Some(file) = &clip.file else { return false };
        std::fs::metadata(Path::new(folder).join(file))
            .and_then(|m| m.modified())
            .is_ok_and(|made| made < began)
    };
    clips.iter().filter(is_older).cloned().collect()
}

#[derive(Debug, Default, PartialEq)]
pub struct Found {
    /// Videos that need a permit
    pub new: Vec<String>,
    /// Counted clips that got another name: (old, new). Their place goes with them.
    pub renamed: Vec<(String, String)>,
}

/// "counted" are the names of clips that have a permit. Changing those, and clips that were finished before, is free.
pub fn find(before: &[Seen], after: &[Seen], counted: &[String]) -> Found {
    let after_has = |name: &str| after.iter().any(|a| a.name == name);
    // Clips that are not under their old name any more: deleted or renamed.
    let mut gone: Vec<&Seen> = before.iter().filter(|b| !after_has(&b.name)).collect();
    let mut found = Found::default();
    for clip in after {
        let was = before.iter().find(|b| b.name == clip.name);
        if was.is_some_and(|b| b.rest == clip.rest) {
            continue; // not touched
        }
        // The same video file under a new name is a rename, and no video was made.
        let same_file = clip
            .file
            .as_ref()
            .and_then(|f| gone.iter().position(|g| g.file.as_ref() == Some(f)));
        if let Some(at) = same_file {
            found
                .renamed
                .push((gone.remove(at).name.clone(), clip.name.clone()));
            continue;
        }
        if clip.file.is_some() && before.iter().any(|b| b.file == clip.file) {
            continue; // a video that was there before
        }
        if counted.contains(&clip.name) || was.is_some_and(|b| b.file.is_some()) {
            continue; // changing is free
        }
        // A counted clip that was renamed and changed together: its place goes on to the new name.
        match gone.iter().position(|g| counted.contains(&g.name)) {
            Some(at) => found
                .renamed
                .push((gone.remove(at).name.clone(), clip.name.clone())),
            None => found.new.push(clip.name.clone()),
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use serde_json::json;

    fn clip(name: &str, file: Option<&str>, pieces: u32) -> Seen {
        Seen {
            name: name.into(),
            file: file.map(String::from),
            rest: json!({ "name": name, "pieces": pieces }),
        }
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_video_that_was_opened_keeps_its_old_clips_free() {
        let folder =
            std::env::temp_dir().join(format!("edbridge/older-{:x}", rand::random::<u64>()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("old.mp4"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let began = SystemTime::now();
        std::thread::sleep(Duration::from_millis(100));
        std::fs::write(folder.join("new.mp4"), "x").unwrap();
        let after = [
            clip("old", Some("old.mp4"), 1),
            clip("new", Some("new.mp4"), 1),
            clip("making", None, 1),
        ];
        let before = older_than(&folder.display().to_string(), &after, began);
        assert_eq!(
            before.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["old"]
        );
        assert_eq!(find(&before, &after, &[]).new, names(&["new", "making"]));
    }

    #[test]
    fn a_new_clip_needs_a_permit_finished_or_not() {
        // A script that waits for the export has a finished clip at the end, which must not be free.
        let found = find(&[], &[clip("a", None, 1), clip("b", Some("b.mp4"), 1)], &[]);
        assert_eq!(found.new, names(&["a", "b"]));
    }

    #[test]
    fn changing_and_untouched_clips_are_free() {
        let before = [
            clip("a", Some("a.mp4"), 1),
            clip("b", None, 1),
            clip("c", None, 1),
        ];
        let after = [clip("a", None, 2), clip("b", None, 1), clip("c", None, 2)];
        // "a" was finished, "c" is counted, "b" was not touched.
        assert_eq!(find(&before, &after, &names(&["c"])), Found::default());
    }

    #[test]
    fn a_paid_clip_keeps_its_payment_when_renamed_and_changed() {
        let before = [clip("counted", None, 1)];
        let found = find(&before, &[clip("renamed", None, 2)], &names(&["counted"]));
        assert_eq!(
            found,
            Found {
                new: vec![],
                renamed: vec![("counted".into(), "renamed".into())]
            }
        );
        // Renamed with the video unchanged
        let found = find(
            &[clip("counted", Some("p.mp4"), 1)],
            &[clip("renamed", Some("p.mp4"), 1)],
            &names(&["counted"]),
        );
        assert_eq!(
            found.renamed,
            vec![("counted".to_string(), "renamed".to_string())]
        );
        assert!(found.new.is_empty());
    }

    #[test]
    fn one_payment_covers_one_video() {
        let found = find(
            &[clip("counted", None, 1)],
            &[clip("x", None, 2), clip("y", None, 2)],
            &names(&["counted"]),
        );
        assert_eq!(found.new, names(&["y"]));
    }

    #[test]
    fn a_clip_that_is_not_paid_cannot_pass_its_payment_on() {
        let found = find(
            &[clip("old", Some("o.mp4"), 1)],
            &[clip("new", None, 2)],
            &[],
        );
        assert_eq!(found.new, names(&["new"]));
    }
}
