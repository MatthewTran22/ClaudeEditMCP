//! The messages between the bridge and the app on a person's computer.
//! PROTOCOL.md explains them in words. Change both together.
use serde::{Deserialize, Serialize};

/// Goes up when old apps can no longer understand the bridge.
pub const PROTOCOL: u32 = 1;

/// Close codes the app must not answer with a quick reconnect.
pub const CLOSED_REPLACED: u16 = 4000;
pub const CLOSED_BAD_MESSAGE: u16 = 4001;
pub const CLOSED_NEW_SECRET: u16 = 4002;
/// Another computer of the same person connected while this one was silent. Reconnecting is fine.
pub const CLOSED_TAKEN_OVER: u16 = 4003;

/// Biggest answer to one call, as JSON. The app must check this before sending.
pub const LARGEST_ANSWER: usize = 3 * 1024 * 1024;
/// Biggest message of any kind. A bigger one ends the connection.
pub const LARGEST_MESSAGE: usize = 4 * 1024 * 1024;
/// Videos that one permit can cover.
pub const MOST_JOBS: usize = 10;

/// What Claude reads about the two tools.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Descriptions {
    pub search: String,
    pub execute: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Part {
    Text {
        text: String,
    },
    /// "data" is base64, "kind" is like image/jpeg
    Picture {
        data: String,
        kind: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Worked,
    /// Claude's script or words were wrong, and the parts say how to fix it.
    Failed,
    /// The connection works, but the editor itself is not running.
    EditorOff,
    /// There were not enough credits. The parts hold the bridge's sentence.
    NoCredits,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Leaving {
    Closed,
    Sleep,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    /// One credit is put aside
    Held,
    /// The video was finished and paid for
    Charged,
    /// It failed, and the credit is back
    GivenBack,
    /// Nothing was heard for too long, and the credit is back
    Expired,
    /// The bridge has never heard of this job
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromApp {
    Hello {
        protocol: u32,
        app_version: String,
        computer_id: String,
        computer_name: String,
        /// Left out when the app does not know them yet. The bridge then uses its saved copy.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tools: Option<Descriptions>,
    },
    Tools {
        tools: Descriptions,
    },
    Result {
        id: i64,
        outcome: Outcome,
        parts: Vec<Part>,
    },
    Permit {
        jobs: Vec<String>,
    },
    Finished {
        job: String,
    },
    Failed {
        job: String,
    },
    Bye {
        reason: Leaving,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromBridge {
    Welcome {
        person: String,
        credits: i64,
    },
    UpdateNeeded {
        at_least: String,
        message: String,
    },
    Call {
        id: i64,
        tool: String,
        input: String,
    },
    PermitAnswer {
        jobs: Vec<String>,
        allowed: bool,
        credits: i64,
        message: String,
    },
    Settled {
        job: String,
        state: JobState,
        credits: i64,
    },
}

/// What the bridge answers when an app asks for a new person.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NewPerson {
    pub person: String,
    pub helper_secret: String,
    pub link: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NewLink {
    pub link: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NewSecret {
    pub helper_secret: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PROTOCOL.md shows every message once. This keeps the document honest.
    #[test]
    fn the_document_matches_the_code() {
        let text = include_str!("../../PROTOCOL.md");
        let (mut app, mut bridge) = (0, 0);
        for line in text.lines().filter(|l| l.starts_with("{\"type\"")) {
            let value: serde_json::Value = serde_json::from_str(line).expect(line);
            if let Ok(m) = serde_json::from_str::<FromApp>(line) {
                assert_eq!(serde_json::to_value(m).unwrap(), value);
                app += 1;
            } else {
                let m: FromBridge = serde_json::from_str(line).expect(line);
                assert_eq!(serde_json::to_value(m).unwrap(), value);
                bridge += 1;
            }
        }
        assert!(
            app >= 7 && bridge >= 5,
            "{app} from the app, {bridge} from the bridge"
        );
    }
}
