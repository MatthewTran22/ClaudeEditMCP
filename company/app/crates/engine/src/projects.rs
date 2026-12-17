//! Finding a project again after its folder was moved or renamed.

use std::path::{Path, PathBuf};

use editor_messages::RecentProject;

use crate::read_recent;

/// What makes a folder a project.
fn is_project(folder: &Path) -> bool {
    folder.join("project.json").exists()
}

/// Where a project is now. The recorded folder if it is still there. Otherwise a folder of the same name
/// beside the other projects we know of, in the home folder, or beside where its parent used to be.
/// People move the whole "Projects" folder, or one project out of it.
pub fn find_project(home: &Path, folder: &Path) -> Option<PathBuf> {
    if is_project(folder) {
        return Some(folder.to_path_buf());
    }
    let name = folder.file_name()?;
    let mut places: Vec<PathBuf> = vec![home.to_path_buf()];
    for other in read_recent(home) {
        places.extend(Path::new(&other.folder).parent().map(Path::to_path_buf));
    }
    places.extend(
        folder
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf),
    );
    // In each of those, or one folder further in: a project moved from "Projects" to "Archive" beside it.
    for place in places {
        let direct = place.join(name);
        if is_project(&direct) {
            return Some(direct);
        }
        let inside = std::fs::read_dir(&place).into_iter().flatten().flatten();
        if let Some(found) = inside
            .map(|entry| entry.path().join(name))
            .find(|candidate| is_project(candidate))
        {
            return Some(found);
        }
    }
    None
}

/// The recent list with moved projects pointing to their new folder, and vanished ones left out.
pub fn recent_that_exist(home: &Path) -> Vec<RecentProject> {
    let mut found: Vec<RecentProject> = Vec::new();
    for mut project in read_recent(home) {
        let Some(now) = find_project(home, Path::new(&project.folder)) else {
            continue;
        };
        project.folder = now.to_string_lossy().to_string();
        if !found.iter().any(|f| f.folder == project.folder) {
            found.push(project);
        }
    }
    found
}
