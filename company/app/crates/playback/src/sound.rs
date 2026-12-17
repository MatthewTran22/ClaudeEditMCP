//! Mixes everything that can be heard on a timeline.

use editor_core::{Frames, Layout, Library, MediaId, Project, Ticks, Timeline};

/// Where the mixer gets its sound. The media crate answers from its cache, a test from a list.
pub trait SoundFiles {
    /// 48 kHz stereo, left and right taking turns, starting at `from`. None when it is not ready yet.
    /// Past the end of a file it is filled with silence.
    fn read(&self, media: MediaId, from: Ticks, samples: usize) -> Option<Vec<f32>>;
}

/// The finished sound from one frame on: `samples` pairs of left and right.
///
/// The same stretch always gives the same sound, however it is divided over calls: gains and fades are
/// worked out from places on the timeline, never carried over from the call before.
///
/// For the playback engineer. It is silent for now, with the right length.
pub fn mix(_project: &Project, _library: &Library, _t: &Timeline, _layout: &Layout, _files: &dyn SoundFiles, _from: Frames, samples: usize) -> Vec<f32> {
    vec![0.0; samples * 2]
}
