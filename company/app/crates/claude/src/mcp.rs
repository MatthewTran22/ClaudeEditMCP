//! The local MCP address, for Claude Code and for tests. A way in: it checks Host and Origin, finds out
//! who is asking, and hands the script to the door. It runs nothing itself.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use axum::Router;
use base64::Engine as _;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use rmcp::{ErrorData, RoleServer, ServerHandler, schemars, tool, tool_handler, tool_router};
use serde::Deserialize;

use crate::door::{self, Who};
use crate::{Claude, cli, help, store};

#[derive(Clone)]
struct Mcp {
    claude: Arc<Claude>,
}

type Answer = Result<CallToolResult, ErrorData>;

#[derive(Deserialize, schemars::JsonSchema)]
struct SearchArgs {
    /// A command or a subject, like "zoom to a face"
    query: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExecuteArgs {
    /// JavaScript. End with return.
    code: String,
}

/// What this connection calls itself, or what its program says it is.
fn who_is(context: &RequestContext<RoleServer>) -> Who {
    let name = context
        .peer
        .peer_info()
        .map(|info| info.client_info.name.clone())
        .filter(|n| !n.is_empty());
    let agent = || {
        context
            .extensions
            .get::<axum::http::request::Parts>()
            .and_then(|p| p.headers.get("user-agent")?.to_str().ok().map(String::from))
    };
    let session = context
        .extensions
        .get::<axum::http::request::Parts>()
        .and_then(|p| {
            p.headers
                .get("mcp-session-id")?
                .to_str()
                .ok()
                .map(String::from)
        });
    Who::mcp(
        &name
            .or_else(agent)
            .unwrap_or_else(|| "unknown Claude".into()),
    )
    .in_visit(session)
}

#[tool_router]
impl Mcp {
    #[tool(description = help::SEARCH, annotations(read_only_hint = true, open_world_hint = false))]
    async fn search(
        &self,
        context: RequestContext<RoleServer>,
        Parameters(a): Parameters<SearchArgs>,
    ) -> Answer {
        let (claude, who) = (self.claude.clone(), who_is(&context));
        let found = tokio::task::spawn_blocking(move || door::search_as(&claude, &who, &a.query))
            .await
            .map_err(failed)?;
        Ok(match found {
            Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
            Err(problem) => CallToolResult::error(vec![ContentBlock::text(problem.message)]),
        })
    }

    #[tool(description = help::EXECUTE, annotations(destructive_hint = false, open_world_hint = false))]
    async fn execute(
        &self,
        context: RequestContext<RoleServer>,
        Parameters(a): Parameters<ExecuteArgs>,
    ) -> Answer {
        let (claude, who) = (self.claude.clone(), who_is(&context));
        let answer =
            tokio::task::spawn_blocking(move || door::run_script_as(&claude, &who, &a.code))
                .await
                .map_err(failed)?;
        let mut content = vec![ContentBlock::text(answer.text.clone())];
        for jpeg in &answer.pictures {
            content.push(ContentBlock::image(
                base64::engine::general_purpose::STANDARD.encode(jpeg),
                "image/jpeg",
            ));
        }
        Ok(if answer.failed() {
            CallToolResult::error(content)
        } else {
            CallToolResult::success(content)
        })
    }
}

fn failed(e: impl std::fmt::Display) -> ErrorData {
    ErrorData::internal_error(e.to_string(), None)
}

#[tool_handler]
impl ServerHandler for Mcp {}

/// Opens the address. If the port is taken, the app goes on without it and says so in the window.
pub fn serve(claude: &Arc<Claude>, port: u16) {
    let listener = match std::net::TcpListener::bind(("127.0.0.1", port))
        .and_then(|l| l.set_nonblocking(true).map(|()| l))
    {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("Claude's address 127.0.0.1:{port} is not available: {e}");
            return;
        }
    };
    let port = listener.local_addr().map_or(port, |a| a.port());
    claude.port.store(port, Ordering::Relaxed);
    let handler = Mcp {
        claude: claude.clone(),
    };
    // Host: only this computer. Origin: none at all, which keeps web pages out; programs send none.
    let config = StreamableHttpServerConfig::default().enforce_origin_validation();
    let mcp = StreamableHttpService::new(
        move || Ok(handler.clone()),
        LocalSessionManager::default().into(),
        config,
    );
    let app = Router::new()
        .route_service("/mcp", mcp)
        .merge(cli::routes(claude.clone(), port));
    claude.runtime.spawn(async move {
        let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
            return;
        };
        if let Err(e) = axum::serve(listener, app).await {
            eprintln!("Claude's address stopped: {e}");
        }
    });
    store::write_endpoint(
        &claude.folder,
        &store::Endpoint {
            port,
            secret: claude.secret.clone(),
            pid: std::process::id(),
        },
    );
}
