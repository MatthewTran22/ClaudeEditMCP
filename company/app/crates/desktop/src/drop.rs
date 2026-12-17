//! Files dragged over the window. Tauri tells us in physical pixels; the page works in the pixels of its
//! own page (CSS pixels), which are smaller when Windows scales the screen to 125% or 150%.

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use editor_messages::Event;
use tauri::DragDropEvent;

/// From the screen's pixels to the page's pixels.
pub fn to_page(x: f64, y: f64, scale: f64) -> (f64, f64) {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    (x / scale, y / scale)
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.to_string_lossy().to_string(),
        |n| n.to_string_lossy().to_string(),
    )
}

/// Turns what the window says into what the page hears. Keeps the names from the moment the files
/// came in, because `Over` does not repeat them.
pub struct Dragging {
    names: Mutex<Vec<String>>,
    last_sent: Mutex<Option<Instant>>,
}

impl Dragging {
    pub fn new() -> Dragging {
        Dragging {
            names: Mutex::new(Vec::new()),
            last_sent: Mutex::new(None),
        }
    }

    /// None when there is nothing to tell the page.
    pub fn event(&self, event: &DragDropEvent, scale: f64) -> Option<Event> {
        match event {
            DragDropEvent::Enter { paths, position } => {
                let names: Vec<String> = paths.iter().map(|p| name_of(p)).collect();
                *self
                    .names
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = names.clone();
                let (x, y) = to_page(position.x, position.y, scale);
                Some(Event::FilesOver { x, y, names })
            }
            DragDropEvent::Over { position } => {
                // The mouse moves 100 times a second; the page does not need that many.
                let mut last = self
                    .last_sent
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if last.is_some_and(|at| at.elapsed() < Duration::from_millis(16)) {
                    return None;
                }
                *last = Some(Instant::now());
                let names = self
                    .names
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone();
                let (x, y) = to_page(position.x, position.y, scale);
                Some(Event::FilesOver { x, y, names })
            }
            DragDropEvent::Drop { paths, position } => {
                self.names
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clear();
                let (x, y) = to_page(position.x, position.y, scale);
                Some(Event::FilesDropped {
                    x,
                    y,
                    paths: paths
                        .iter()
                        .map(|p| p.to_string_lossy().to_string())
                        .collect(),
                })
            }
            DragDropEvent::Leave => {
                self.names
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clear();
                Some(Event::FilesLeft)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::PhysicalPosition;

    #[test]
    fn places_are_in_page_pixels_at_every_scale() {
        assert_eq!(to_page(300.0, 150.0, 1.0), (300.0, 150.0));
        assert_eq!(to_page(300.0, 150.0, 1.25), (240.0, 120.0));
        assert_eq!(to_page(300.0, 150.0, 1.5), (200.0, 100.0));
        assert_eq!(
            to_page(300.0, 150.0, 0.0),
            (300.0, 150.0),
            "a broken scale must not divide by zero"
        );
    }

    #[test]
    fn the_page_hears_the_whole_drag() {
        let drag = Dragging::new();
        let at = PhysicalPosition::new(375.0, 150.0);
        let paths = vec![
            std::path::PathBuf::from(r"C:\clips\one.mp4"),
            std::path::PathBuf::from(r"C:\clips\two.png"),
        ];
        let Some(Event::FilesOver { x, y, names }) = drag.event(
            &DragDropEvent::Enter {
                paths: paths.clone(),
                position: at,
            },
            1.5,
        ) else {
            panic!("no event")
        };
        assert_eq!((x, y), (250.0, 100.0));
        assert_eq!(names, ["one.mp4", "two.png"]);
        std::thread::sleep(Duration::from_millis(20));
        let Some(Event::FilesOver { names, .. }) =
            drag.event(&DragDropEvent::Over { position: at }, 1.5)
        else {
            panic!("no event")
        };
        assert_eq!(names.len(), 2, "names stay while the files move");
        let Some(Event::FilesDropped { paths: dropped, .. }) = drag.event(
            &DragDropEvent::Drop {
                paths,
                position: at,
            },
            1.5,
        ) else {
            panic!("no event")
        };
        assert_eq!(dropped[0], r"C:\clips\one.mp4");
        assert_eq!(
            drag.event(&DragDropEvent::Leave, 1.0),
            Some(Event::FilesLeft)
        );
    }
}
