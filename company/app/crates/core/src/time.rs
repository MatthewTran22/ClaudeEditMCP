//! Two kinds of time, as two types, so Rust refuses to mix them.

use serde::{Deserialize, Serialize};

/// A moment or a length inside a media file. There are 705,600,000 ticks in a second, because every
/// common frame rate (29.97 too) and sound rate then comes out as a whole number of ticks.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Ticks(pub i64);

/// A place or a length on a timeline, in whole frames.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Frames(pub i64);

/// Frames per second as a fraction: 30/1, or 30000/1001 for 29.97.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rate {
    pub frames: i64,
    pub seconds: i64,
}

pub const TICKS_PER_SECOND: i64 = 705_600_000;

impl Ticks {
    pub const ZERO: Ticks = Ticks(0);

    pub fn from_seconds(seconds: f64) -> Ticks {
        Ticks((seconds * TICKS_PER_SECOND as f64).round() as i64)
    }

    pub fn seconds(self) -> f64 {
        self.0 as f64 / TICKS_PER_SECOND as f64
    }
}

impl Frames {
    pub const ZERO: Frames = Frames(0);

    pub fn seconds(self, rate: Rate) -> f64 {
        self.0 as f64 * rate.seconds as f64 / rate.frames as f64
    }

    /// The nearest whole frame.
    pub fn from_seconds(seconds: f64, rate: Rate) -> Frames {
        Frames((seconds * rate.frames as f64 / rate.seconds as f64).round() as i64)
    }
}

impl Rate {
    pub const THIRTY: Rate = Rate {
        frames: 30,
        seconds: 1,
    };

    /// How much footage one frame covers at normal speed.
    pub fn one_frame(self) -> Ticks {
        Ticks(TICKS_PER_SECOND * self.seconds / self.frames)
    }

    /// How much footage passes in this many frames. Always worked out from the start, never added
    /// up frame by frame, so nothing drifts.
    pub fn footage(self, frames: Frames, speed_percent: u32) -> Ticks {
        let ticks = i128::from(frames.0)
            * i128::from(TICKS_PER_SECOND)
            * i128::from(self.seconds)
            * i128::from(speed_percent);
        Ticks((ticks / (i128::from(self.frames) * 100)) as i64)
    }

    /// The nearest whole number of frames this much footage takes to play.
    pub fn frames(self, footage: Ticks, speed_percent: u32) -> Frames {
        let top = i128::from(footage.0) * i128::from(self.frames) * 100;
        let bottom = i128::from(TICKS_PER_SECOND)
            * i128::from(self.seconds)
            * i128::from(speed_percent.max(1));
        Frames((top + bottom / 2).div_euclid(bottom) as i64)
    }
}

impl std::ops::Add for Ticks {
    type Output = Ticks;
    fn add(self, other: Ticks) -> Ticks {
        Ticks(self.0 + other.0)
    }
}

impl std::ops::Sub for Ticks {
    type Output = Ticks;
    fn sub(self, other: Ticks) -> Ticks {
        Ticks(self.0 - other.0)
    }
}

impl std::ops::Add for Frames {
    type Output = Frames;
    fn add(self, other: Frames) -> Frames {
        Frames(self.0 + other.0)
    }
}

impl std::ops::Sub for Frames {
    type Output = Frames;
    fn sub(self, other: Frames) -> Frames {
        Frames(self.0 - other.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_survive_the_trip_through_footage() {
        for rate in [
            Rate::THIRTY,
            Rate {
                frames: 30000,
                seconds: 1001,
            },
            Rate {
                frames: 60,
                seconds: 1,
            },
        ] {
            for speed in [25, 100, 133, 400] {
                for n in [0, 1, 29, 271_953] {
                    assert_eq!(
                        rate.frames(rate.footage(Frames(n), speed), speed),
                        Frames(n)
                    );
                }
            }
        }
    }
}
