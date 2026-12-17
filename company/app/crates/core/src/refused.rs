use serde::{Deserialize, Serialize};

/// Why something was not done. `code` is for programs and never changes; `message` is for people
/// and says what to do next.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Refused {
    pub code: String,
    pub message: String,
}

pub fn refused(code: &str, message: impl Into<String>) -> Refused {
    Refused {
        code: code.to_string(),
        message: message.into(),
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for Refused {}
