//! A project holds one edit (PRODUCT_DECISIONS.md, "One project, one edit"). Old projects may still hold
//! several: the main screen shows one and the rest wait in "Older edits" (never deleted for good).

use editor_core::{Project, TimelineId};

/// The edit the screen shows: the last in the list, which is the one made or moved to the end last.
/// (Nothing in the project says which was changed last, and Claude no longer makes second edits.)
pub fn shown_edit(project: &Project) -> Option<TimelineId> {
    project.timelines.last().map(|t| t.id)
}

/// The edits that are not shown, with their names, newest first.
pub fn older_edits(project: &Project, shown: TimelineId) -> Vec<(TimelineId, String)> {
    project
        .timelines
        .iter()
        .rev()
        .filter(|t| t.id != shown)
        .map(|t| (t.id, t.name.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::{Timeline, TimelineId};
    use std::sync::Arc;

    fn project(names: &[&str]) -> Project {
        let mut p = Project::new("p");
        p.timelines = names
            .iter()
            .enumerate()
            .map(|(i, n)| Arc::new(Timeline::new(TimelineId(i as u32 + 1), n)))
            .collect();
        p
    }

    #[test]
    fn an_old_project_with_five_edits_shows_the_last_and_keeps_the_others_listed() {
        let p = project(&[
            "Edit 1",
            "Vibe",
            "xQc Vibe Coding",
            "xQc Vibe Codin 2",
            "xQc Vibe Codin 3",
        ]);
        let shown = shown_edit(&p).unwrap();
        assert_eq!(shown, TimelineId(5));
        let older = older_edits(&p, shown);
        assert_eq!(older.len(), 4);
        assert_eq!(older[0].1, "xQc Vibe Codin 2");
        assert!(older.iter().all(|(id, _)| *id != shown));
    }

    #[test]
    fn a_project_with_one_edit_has_no_older_ones() {
        let p = project(&["Edit 1"]);
        assert!(older_edits(&p, shown_edit(&p).unwrap()).is_empty());
        assert_eq!(shown_edit(&project(&[])), None);
    }
}
