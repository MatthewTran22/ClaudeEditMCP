//! What one edit did, as a list of things before and after. The same list is used for undo, redo, the
//! saved log, the window, and for telling Claude what the person did. No command has its own undo.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::creative::*;
use crate::project::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Author {
    Person,
    Claude,
}

/// One edit, or one whole script: one press of Ctrl+Z.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub number: u64,
    /// The step this was made on top of. Anything after that one was undone, and is dropped.
    pub on_top_of: u64,
    pub by: Author,
    /// "Delete clip". Shown in History and on Undo.
    pub title: String,
    /// Seconds since 1970.
    pub time: u64,
    pub changes: Vec<Change>,
    /// The project's counter after this step, so reading the log never gives a name out twice.
    pub next_id: u32,
}

/// One thing before and after. Nothing before means it is new; nothing after means it is gone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Change {
    ProjectName {
        before: String,
        after: String,
    },
    Media {
        before: Option<Arc<Media>>,
        after: Option<Arc<Media>>,
    },
    /// Everything about a timeline except `main` and `items`, which are left empty here. Its slices
    /// and raw footage are in it.
    Timeline {
        before: Option<Box<Timeline>>,
        after: Option<Box<Timeline>>,
    },
    Bin {
        before: Vec<Binned>,
        after: Vec<Binned>,
    },
    TimelineOrder {
        before: Vec<TimelineId>,
        after: Vec<TimelineId>,
    },
    /// The project's characters, all of them.
    Figures {
        before: Vec<Figure>,
        after: Vec<Figure>,
    },
    Clip {
        timeline: TimelineId,
        before: Option<Box<Clip>>,
        after: Option<Box<Clip>>,
    },
    /// The order of `main`, with the names of every clip, live or cut.
    ClipOrder {
        timeline: TimelineId,
        before: Vec<ClipId>,
        after: Vec<ClipId>,
    },
    Item {
        timeline: TimelineId,
        before: Option<Box<Item>>,
        after: Option<Box<Item>>,
    },
}

impl Change {
    /// The same change the other way round.
    pub fn reversed(self) -> Change {
        match self {
            Change::ProjectName { before, after } => Change::ProjectName {
                before: after,
                after: before,
            },
            Change::Media { before, after } => Change::Media {
                before: after,
                after: before,
            },
            Change::Timeline { before, after } => Change::Timeline {
                before: after,
                after: before,
            },
            Change::Bin { before, after } => Change::Bin {
                before: after,
                after: before,
            },
            Change::TimelineOrder { before, after } => Change::TimelineOrder {
                before: after,
                after: before,
            },
            Change::Figures { before, after } => Change::Figures {
                before: after,
                after: before,
            },
            Change::Clip {
                timeline,
                before,
                after,
            } => Change::Clip {
                timeline,
                before: after,
                after: before,
            },
            Change::ClipOrder {
                timeline,
                before,
                after,
            } => Change::ClipOrder {
                timeline,
                before: after,
                after: before,
            },
            Change::Item {
                timeline,
                before,
                after,
            } => Change::Item {
                timeline,
                before: after,
                after: before,
            },
        }
    }
}

/// A list of changes that undoes this one.
pub fn reversed(changes: &[Change]) -> Vec<Change> {
    changes
        .iter()
        .rev()
        .cloned()
        .map(Change::reversed)
        .collect()
}

/// Everything that differs between two versions of a project.
pub fn compare(old: &Project, new: &Project) -> Vec<Change> {
    let mut changes = Vec::new();
    if old.name != new.name {
        changes.push(Change::ProjectName {
            before: old.name.clone(),
            after: new.name.clone(),
        });
    }
    if old.bin != new.bin {
        changes.push(Change::Bin {
            before: old.bin.clone(),
            after: new.bin.clone(),
        });
    }
    if old.figures != new.figures {
        changes.push(Change::Figures {
            before: old.figures.clone(),
            after: new.figures.clone(),
        });
    }
    for after in &new.media {
        let before = old.media.iter().find(|m| m.id == after.id);
        if before.is_none_or(|b| !Arc::ptr_eq(b, after) && b != after) {
            changes.push(Change::Media {
                before: before.cloned(),
                after: Some(after.clone()),
            });
        }
    }
    for before in old.media.iter().filter(|m| new.media(m.id).is_none()) {
        changes.push(Change::Media {
            before: Some(before.clone()),
            after: None,
        });
    }
    for after in &new.timelines {
        match old.timeline(after.id) {
            Some(before) if Arc::ptr_eq(before, after) => {}
            Some(before) => {
                let (a, b) = (without_contents(before), without_contents(after));
                if a != b {
                    changes.push(Change::Timeline {
                        before: Some(Box::new(a)),
                        after: Some(Box::new(b)),
                    });
                }
                compare_contents(before, after, &mut changes);
            }
            None => {
                let empty = without_contents(after);
                compare_contents(&empty, after, &mut changes);
                // Before its contents, which need it to be there.
                let place = changes
                    .iter()
                    .position(|c| belongs_to(c, after.id))
                    .unwrap_or(changes.len());
                changes.insert(
                    place,
                    Change::Timeline {
                        before: None,
                        after: Some(Box::new(empty)),
                    },
                );
            }
        }
    }
    for before in old
        .timelines
        .iter()
        .filter(|t| new.timeline(t.id).is_none())
    {
        let empty = without_contents(before);
        compare_contents(before, &empty, &mut changes);
        changes.push(Change::Timeline {
            before: Some(Box::new(empty)),
            after: None,
        });
    }
    let order = |p: &Project| p.timelines.iter().map(|t| t.id).collect::<Vec<_>>();
    if order(old) != order(new) {
        changes.push(Change::TimelineOrder {
            before: order(old),
            after: order(new),
        });
    }
    changes
}

fn belongs_to(change: &Change, id: TimelineId) -> bool {
    matches!(change, Change::Clip { timeline, .. } | Change::ClipOrder { timeline, .. } | Change::Item { timeline, .. } if *timeline == id)
}

fn without_contents(t: &Timeline) -> Timeline {
    Timeline {
        id: t.id,
        name: t.name.clone(),
        rate: t.rate,
        shape: t.shape,
        shape_chosen: t.shape_chosen,
        fit: t.fit,
        volume: t.volume,
        even_loudness: t.even_loudness,
        captions: t.captions.clone(),
        main: Vec::new(),
        items: Vec::new(),
        lanes: t.lanes.clone(),
        slices: t.slices.clone(),
        raw: t.raw.clone(),
        story: t.story.clone(),
        animations: t.animations.clone(),
    }
}

fn compare_contents(old: &Timeline, new: &Timeline, changes: &mut Vec<Change>) {
    let timeline = new.id;
    let old_clips: HashMap<ClipId, &Clip> = old.main.iter().map(|c| (c.id, c)).collect();
    let new_clips: HashMap<ClipId, &Clip> = new.main.iter().map(|c| (c.id, c)).collect();
    for after in &new.main {
        let before = old_clips.get(&after.id).copied();
        if before != Some(after) {
            changes.push(Change::Clip {
                timeline,
                before: before.cloned().map(Box::new),
                after: Some(Box::new(after.clone())),
            });
        }
    }
    for before in old.main.iter().filter(|c| !new_clips.contains_key(&c.id)) {
        changes.push(Change::Clip {
            timeline,
            before: Some(Box::new(before.clone())),
            after: None,
        });
    }
    if !old
        .main
        .iter()
        .map(|c| c.id)
        .eq(new.main.iter().map(|c| c.id))
    {
        let order = |t: &Timeline| t.main.iter().map(|c| c.id).collect();
        changes.push(Change::ClipOrder {
            timeline,
            before: order(old),
            after: order(new),
        });
    }
    let old_items: HashMap<ItemId, &Item> = old.items.iter().map(|i| (i.id, i)).collect();
    let new_items: HashMap<ItemId, &Item> = new.items.iter().map(|i| (i.id, i)).collect();
    for after in &new.items {
        let before = old_items.get(&after.id).copied();
        if before != Some(after) {
            changes.push(Change::Item {
                timeline,
                before: before.cloned().map(Box::new),
                after: Some(Box::new(after.clone())),
            });
        }
    }
    for before in old.items.iter().filter(|i| !new_items.contains_key(&i.id)) {
        changes.push(Change::Item {
            timeline,
            before: Some(Box::new(before.clone())),
            after: None,
        });
    }
}

/// Make the project look like the "after" side of every change. The engine uses it for undo and for
/// reading the saved log; the page uses it to follow along.
pub fn play(project: &mut Project, changes: &[Change]) {
    for change in changes {
        match change {
            Change::ProjectName { after, .. } => project.name = after.clone(),
            Change::Bin { after, .. } => project.bin = after.clone(),
            Change::Figures { after, .. } => project.figures = after.clone(),
            Change::Media { before, after } => {
                let Some(id) = before.as_ref().or(after.as_ref()).map(|m| m.id) else {
                    continue;
                };
                put(&mut project.media, after.clone(), |m| m.id == id);
                // Ids only grow, so this keeps files in the order they were added, also after an undo.
                project.media.sort_by_key(|m| m.id);
            }
            Change::Timeline { before, after } => {
                let Some(id) = before.as_ref().or(after.as_ref()).map(|t| t.id) else {
                    continue;
                };
                let after = after.as_ref().map(|settings| {
                    let mut timeline = settings.as_ref().clone();
                    if let Some(now) = project.timeline(id) {
                        timeline.main = now.main.clone();
                        timeline.items = now.items.clone();
                    }
                    Arc::new(timeline)
                });
                put(&mut project.timelines, after, |t| t.id == id);
            }
            Change::Clip {
                timeline,
                before,
                after,
            } => {
                let Some(id) = before.as_ref().or(after.as_ref()).map(|c| c.id) else {
                    continue;
                };
                if let Some(t) = timeline_mut(project, *timeline) {
                    put(&mut t.main, after.as_deref().cloned(), |c| c.id == id);
                }
            }
            Change::Item {
                timeline,
                before,
                after,
            } => {
                let Some(id) = before.as_ref().or(after.as_ref()).map(|i| i.id) else {
                    continue;
                };
                if let Some(t) = timeline_mut(project, *timeline) {
                    put(&mut t.items, after.as_deref().cloned(), |i| i.id == id);
                    t.items.sort_by_key(|i| i.id);
                }
            }
            Change::TimelineOrder { .. } | Change::ClipOrder { .. } => {} // below
        }
    }
    // Orders come last, whatever their place in the list: everything they name must be there first.
    for change in changes {
        match change {
            Change::TimelineOrder { after, .. } => {
                project.timelines.sort_by_key(|t| {
                    after
                        .iter()
                        .position(|id| *id == t.id)
                        .unwrap_or(usize::MAX)
                });
            }
            Change::ClipOrder {
                timeline, after, ..
            } => {
                if let Some(t) = timeline_mut(project, *timeline) {
                    let places: HashMap<ClipId, usize> =
                        after.iter().enumerate().map(|(i, id)| (*id, i)).collect();
                    t.main
                        .sort_by_key(|c| places.get(&c.id).copied().unwrap_or(usize::MAX));
                }
            }
            _ => {}
        }
    }
}

fn timeline_mut(project: &mut Project, id: TimelineId) -> Option<&mut Timeline> {
    project
        .timelines
        .iter_mut()
        .find(|t| t.id == id)
        .map(Arc::make_mut)
}

/// Replace, add or remove one thing in a list.
fn put<T>(list: &mut Vec<T>, after: Option<T>, is_it: impl Fn(&T) -> bool) {
    match (list.iter().position(is_it), after) {
        (Some(i), Some(new)) => list[i] = new,
        (Some(i), None) => {
            list.remove(i);
        }
        (None, Some(new)) => list.push(new),
        (None, None) => {}
    }
}
