//! What stood in for the app is now the app: the same two tools, called in our own program. The helper
//! used to talk to a lab over MCP; the shapes (`Reply`, `Trouble`) are kept so the rest is unchanged.

use std::sync::Arc;

use protocol::{Descriptions, Part};

use crate::door::{self, Who};
use crate::{Claude, help};

pub struct Reply {
    pub worked: bool,
    pub parts: Vec<Part>,
}

pub enum Trouble {
    /// The editor is not running. Cannot happen here: we are the editor.
    #[allow(dead_code)]
    Off,
    /// It went away in the middle
    Broke,
}

#[derive(Clone)]
pub struct Lab {
    pub claude: Arc<Claude>,
}

impl Lab {
    /// Only `search` goes through here. `execute` is in `videos.rs`, because it needs a permit.
    pub async fn call(
        &self,
        _tool: &'static str,
        _field: &str,
        input: &str,
    ) -> Result<Reply, Trouble> {
        let (claude, query) = (self.claude.clone(), input.to_string());
        let found = tokio::task::spawn_blocking(move || {
            door::search_as(&claude, &Who::bridge(Arc::new(NoPermit)), &query)
        })
        .await
        .map_err(|_| Trouble::Broke)?;
        Ok(match found {
            Ok(text) => Reply {
                worked: true,
                parts: vec![Part::Text { text }],
            },
            Err(problem) => Reply {
                worked: false,
                parts: vec![Part::Text {
                    text: problem.message,
                }],
            },
        })
    }

    pub async fn descriptions(&self) -> Option<Descriptions> {
        Some(Descriptions {
            search: help::SEARCH.into(),
            execute: help::EXECUTE.into(),
        })
    }
}

/// A search makes no video, so it never asks.
struct NoPermit;

impl door::Permit for NoPermit {
    fn ask(&self, _videos: &[door::Wanted]) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
    fn done(&self, _jobs: &[String], _made: bool) {}
}
