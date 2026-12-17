//! Everything on screen that is not the timeline or the picture itself. Two owners, who never share a
//! file: `left` is the left panel (Media, Words, Text, Effects) with `left.css`; `right` is the top
//! bar, the frame around the preview, the right panel and the windows, with `right.css`. The shell
//! takes the parts from each module directly, so this file does not change.

pub mod left;
pub mod right;
