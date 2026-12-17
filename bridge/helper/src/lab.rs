//! Talks to the lab, the editor with two tools, as any MCP client would.
use std::path::Path;
use std::time::Duration;

use protocol::{Descriptions, Part};
use rmcp::model::{CallToolRequestParams, ContentBlock};
use rmcp::service::RunningService;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::{RoleClient, ServiceExt};
use serde_json::{Value, json};

pub struct Reply {
    pub worked: bool,
    pub parts: Vec<Part>,
}

impl Reply {
    pub fn text(&self) -> String {
        let texts = self.parts.iter().filter_map(|p| match p {
            Part::Text { text } => Some(text.as_str()),
            Part::Picture { .. } => None,
        });
        texts.collect::<Vec<_>>().join("\n")
    }
}

pub enum Trouble {
    /// Nothing was sent to the editor
    Off,
    /// It went away in the middle
    Broke,
}

pub enum Clip {
    Finished,
    Waiting,
    Gone,
}

#[derive(Clone)]
pub struct Lab {
    /// Like http://127.0.0.1:4350/mcp
    pub address: String,
}

impl Lab {
    /// A new connection each time, so a restarted editor is found again by itself.
    async fn connect(&self) -> Result<RunningService<RoleClient, ()>, Trouble> {
        let client = ().serve(StreamableHttpClientTransport::from_uri(
            self.address.as_str(),
        ));
        tokio::time::timeout(Duration::from_secs(10), client)
            .await
            .map_err(|_| Trouble::Off)?
            .map_err(|_| Trouble::Off)
    }

    pub async fn call(
        &self,
        tool: &'static str,
        field: &str,
        input: &str,
    ) -> Result<Reply, Trouble> {
        let client = self.connect().await?;
        let arguments = json!({ field: input })
            .as_object()
            .cloned()
            .unwrap_or_default();
        let result = client
            .call_tool(CallToolRequestParams::new(tool).with_arguments(arguments))
            .await;
        let _ = client.cancel().await;
        let result = result.map_err(|_| Trouble::Broke)?;
        let parts = result.content.into_iter().filter_map(|c| match c {
            ContentBlock::Text(t) => Some(Part::Text { text: t.text }),
            ContentBlock::Image(i) => Some(Part::Picture {
                data: i.data,
                kind: i.mime_type,
            }),
            _ => None,
        });
        Ok(Reply {
            worked: result.is_error != Some(true),
            parts: parts.collect(),
        })
    }

    pub async fn descriptions(&self) -> Option<Descriptions> {
        let client = self.connect().await.ok()?;
        let tools = client.list_all_tools().await;
        let _ = client.cancel().await;
        let tools = tools.ok()?;
        let find = |name: &str| {
            tools
                .iter()
                .find(|t| t.name == name)?
                .description
                .as_ref()
                .map(|d| d.to_string())
        };
        Some(Descriptions {
            search: find("search")?,
            execute: find("execute")?,
        })
    }

    /// The folder of the open project, asked with a script of our own, so nothing of Claude's can change the answer.
    pub async fn folder(&self) -> Result<Option<String>, Trouble> {
        let reply = self
            .call(
                "execute",
                "code",
                "return JSON.stringify({ folder: status().folder })",
            )
            .await?;
        let said: Value = serde_json::from_str(&reply.text()).unwrap_or_default();
        Ok(said["folder"].as_str().map(String::from))
    }

    /// Takes clips out of the project for good. Only used on videos that were made without a permit.
    pub async fn delete_clips(&self, names: &[String]) -> bool {
        let mut code: String = names
            .iter()
            .map(|n| format!("delete_clip({});\n", json!(n)))
            .collect();
        code.push_str("return \"done\"");
        self.call("execute", "code", &code)
            .await
            .is_ok_and(|r| r.worked)
    }

    /// Is the lab busy with this project, and what went wrong last?
    pub async fn busy_with(&self, folder: &str) -> (bool, String) {
        let code = "const s = status(); return JSON.stringify({ folder: s.folder, now: s.now, problem: s.problem })";
        let Ok(reply) = self.call("execute", "code", code).await else {
            return (false, String::new());
        };
        let s: Value = serde_json::from_str(&reply.text()).unwrap_or_default();
        let ours = s["folder"] == folder;
        let problem = s["problem"]
            .as_str()
            .filter(|_| ours)
            .unwrap_or_default()
            .to_string();
        (ours && s["now"].is_string(), problem)
    }
}

/// Looks in the project file, which is right even when the lab is closed or has another video open.
pub fn clip(folder: &str, name: &str) -> Clip {
    let project = std::fs::read(Path::new(folder).join("project.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    // It can be unreadable for a moment while it is being written.
    let Some(project) = project else {
        return Clip::Waiting;
    };
    let clip = project["clips"]
        .as_array()
        .and_then(|all| all.iter().find(|c| c["name"] == name));
    match clip {
        None => Clip::Gone,
        Some(c) if c["file"].is_string() => Clip::Finished,
        Some(_) => Clip::Waiting,
    }
}
