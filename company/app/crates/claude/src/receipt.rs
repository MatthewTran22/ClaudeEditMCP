use editor_core::Refused;
use serde::{Deserialize, Serialize};

/// What the door writes down for every script, so that we can decide later what a credit should buy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Receipt {
    /// Seconds since 1970.
    pub time: u64,
    /// Which connection sent it.
    #[serde(default)]
    pub who: String,
    pub script: String,
    pub outcome: Outcome,
    /// The step it made, if any.
    pub step: Option<u64>,
    /// The name of each command it ran, in order.
    pub commands: Vec<String>,
    /// Seconds of footage whose words or pictures it read.
    pub seconds_read: f64,
    /// Seconds of the timelines it changed.
    pub seconds_changed: f64,
    pub seconds_exported: f64,
    /// Finished videos it started.
    #[serde(default)]
    pub videos: u32,
    /// Length of the answer in characters, to watch the cost in tokens.
    pub answer_length: usize,
}

/// Failed work must be easy to recognise: it will never cost credits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Outcome {
    Changed,
    OnlyRead,
    /// Nothing was changed.
    Failed(Refused),
}
