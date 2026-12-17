//! Claude's side: one personal MCP address per person, with exactly two tools.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Router, routing::any};
use protocol::{Descriptions, LARGEST_ANSWER, Part};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::json;
use tokio::sync::watch;
use tokio::time::{Instant, timeout};

use crate::computers::{Answer, lock};
use crate::{Bridge, calls, who, who::Person};

/// Biggest script or question, in bytes.
const LARGEST_INPUT: usize = 100_000;
const LARGEST_REQUEST: usize = 250_000;
const MOST_CALLS_AT_ONCE: usize = 4;
/// Questions about a job number that wait at the same time, per person
const MOST_JOB_WAITS: usize = 4;
/// Results that were never picked up, per person
const MOST_RESULTS_KEPT: usize = 10;
const KEEP_RESULTS: Duration = Duration::from_secs(60 * 60);

// Used until the person's own editor has told us better.
const FIRST_SEARCH: &str =
    "Look up what the video editor can do: a command, an option, or how to do something.";
const FIRST_EXECUTE: &str = "Edit the video that is open in the editor on the person's computer, by running a short JavaScript script. Do many steps in one script and return only what you need. Use search first to see the commands.";

/// Empty while the work goes on.
type Ending = Option<Arc<Answer>>;

struct Job {
    began: Instant,
    ending: watch::Receiver<Ending>,
}

impl Job {
    fn is_running(&self) -> bool {
        self.ending.borrow().is_none()
    }
}

/// Calls that run now, and results that can still be asked about.
/// Only in memory and never on disk, because they hold the person's words.
#[derive(Default)]
pub struct Jobs {
    people: Mutex<HashMap<Person, HashMap<i64, Job>>>,
    /// Questions about a job number that are waiting right now
    waits: Mutex<HashMap<Person, usize>>,
}

/// One waiting question about a job. Gives its place back when dropped.
struct JobWait<'a> {
    jobs: &'a Jobs,
    person: Person,
}

impl Drop for JobWait<'_> {
    fn drop(&mut self) {
        let mut waits = lock(&self.jobs.waits);
        if let Some(n) = waits.get_mut(&self.person) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                waits.remove(&self.person);
            }
        }
    }
}

impl Jobs {
    pub fn forget_old(&self) {
        lock(&self.people).retain(|_, jobs| {
            jobs.retain(|_, job| job.began.elapsed() < KEEP_RESULTS);
            !jobs.is_empty()
        });
    }

    /// Returns false when too much is running already.
    fn add(&self, person: &Person, id: i64, ending: watch::Receiver<Ending>) -> bool {
        let mut people = lock(&self.people);
        let jobs = people.entry(person.clone()).or_default();
        if jobs.values().filter(|j| j.is_running()).count() >= MOST_CALLS_AT_ONCE {
            return false;
        }
        let oldest_done = jobs
            .iter()
            .filter(|(_, j)| !j.is_running())
            .map(|(id, _)| *id)
            .min();
        if let Some(oldest) = oldest_done.filter(|_| jobs.len() >= MOST_RESULTS_KEPT) {
            jobs.remove(&oldest);
        }
        jobs.insert(
            id,
            Job {
                began: Instant::now(),
                ending,
            },
        );
        true
    }

    /// None when this person has too many questions waiting already.
    fn start_waiting(&self, person: &Person) -> Option<JobWait<'_>> {
        let mut waits = lock(&self.waits);
        let n = waits.entry(person.clone()).or_default();
        if *n >= MOST_JOB_WAITS {
            return None;
        }
        *n += 1;
        Some(JobWait {
            jobs: self,
            person: person.clone(),
        })
    }

    fn find(&self, person: &Person, id: i64) -> Option<watch::Receiver<Ending>> {
        lock(&self.people)
            .get(person)?
            .get(&id)
            .map(|j| j.ending.clone())
    }

    fn remove(&self, person: &Person, id: i64) {
        if let Some(jobs) = lock(&self.people).get_mut(person) {
            jobs.remove(&id);
        }
    }
}

type McpService = StreamableHttpService<Tools, LocalSessionManager>;

pub fn routes(bridge: Arc<Bridge>) -> Router {
    let mut config = StreamableHttpServerConfig::default();
    // No sessions: every request stands alone, so nothing is lost when the bridge restarts,
    // and no session number could ever lead to another person.
    config.legacy_session_mode = false;
    // Answers come as a stream with a sign of life in between, or a proxy would cut a long call.
    config.json_response = false;
    if let Some(host) = bridge.settings.address.split("://").nth(1) {
        config.allowed_hosts.push(host.to_string());
    }
    let tools = Tools {
        bridge: bridge.clone(),
    };
    let mcp: McpService = StreamableHttpService::new(
        move || Ok(tools.clone()),
        LocalSessionManager::default().into(),
        config,
    );
    Router::new()
        .route("/c/{secret}/mcp", any(personal))
        .with_state((bridge, mcp))
}

/// Turns the secret in the link into a person, before anything else looks at the request.
async fn personal(
    State((bridge, mcp)): State<(Arc<Bridge>, McpService)>,
    Path(secret): Path<String>,
    request: Request,
) -> Response {
    let person = match who::from_claude(&bridge.db, &secret).await {
        Ok(Some(person)) => person,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                "This personal link does not work any more. Copy the new one from the editor.",
            )
                .into_response();
        }
        Err(e) => {
            eprintln!("Error: {e:#}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let (mut parts, body) = request.into_parts();
    let Ok(body) = axum::body::to_bytes(body, LARGEST_REQUEST).await else {
        return (StatusCode::PAYLOAD_TOO_LARGE, "That request is too big.").into_response();
    };
    parts.extensions.insert(person);
    mcp.handle(Request::from_parts(parts, Body::from(body)))
        .await
        .into_response()
}

#[derive(Clone)]
struct Tools {
    bridge: Arc<Bridge>,
}

fn person_of(context: &RequestContext<RoleServer>) -> Result<Person, ErrorData> {
    let parts = context.extensions.get::<axum::http::request::Parts>();
    parts
        .and_then(|p| p.extensions.get::<Person>())
        .cloned()
        .ok_or_else(|| ErrorData::internal_error("nobody is signed in", None))
}

impl ServerHandler for Tools {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_server_info(
            Implementation::new("video-editor", env!("CARGO_PKG_VERSION")),
        )
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let d = self.bridge.descriptions(&person_of(&context)?).await;
        Ok(ListToolsResult::with_all_items(vec![
            tool("search", d.search, "query", "A command or a subject")
                .with_annotations(ToolAnnotations::new().read_only(true).open_world(false)),
            tool("execute", d.execute, "code", "JavaScript. End with return.").with_annotations(
                ToolAnnotations::new()
                    .read_only(false)
                    .destructive(true)
                    .open_world(false),
            ),
        ]))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let person = person_of(&context)?;
        let (name, field) = match request.name.as_ref() {
            "search" => ("search", "query"),
            "execute" => ("execute", "code"),
            _ => {
                return Err(ErrorData::invalid_params(
                    "There are only two tools: search and execute.",
                    None,
                ));
            }
        };
        let arguments = request.arguments.unwrap_or_default();
        let Some(input) = arguments.get(field).and_then(|v| v.as_str()) else {
            return Err(ErrorData::invalid_params(
                format!("{name} needs \"{field}\" as text."),
                None,
            ));
        };
        let answer = self
            .bridge
            .clone()
            .answer(person, name, input.to_string())
            .await;
        let content = answer.parts.iter().map(|part| match part {
            Part::Text { text } => ContentBlock::text(text.clone()),
            Part::Picture { data, kind } => ContentBlock::image(data.clone(), kind.clone()),
        });
        let content = content.collect();
        Ok(if answer.worked {
            CallToolResult::success(content)
        } else {
            CallToolResult::error(content)
        }
        .into())
    }
}

fn tool(name: &'static str, description: String, field: &str, about: &str) -> Tool {
    let schema = json!({ "type": "object", "properties": { field: { "type": "string", "description": about } }, "required": [field] });
    Tool::new(
        name,
        description,
        schema.as_object().cloned().unwrap_or_default(),
    )
}

/// "job 17" asks for the result of slow work.
fn job_number(query: &str) -> Option<i64> {
    let query = query.trim().to_lowercase();
    query
        .strip_prefix("job")?
        .trim_start_matches([' ', '#', ':'])
        .parse()
        .ok()
}

impl Bridge {
    /// What the person's editor last said about the tools, so Claude never sees an empty list.
    async fn descriptions(&self, person: &Person) -> Descriptions {
        let saved: Option<(Option<String>, Option<String>)> =
            sqlx::query_as("SELECT search_text, execute_text FROM people WHERE id = ?")
                .bind(&person.0)
                .fetch_optional(&self.db)
                .await
                .unwrap_or_default();
        let (search, execute) = saved.unwrap_or_default();
        Descriptions {
            search: search.unwrap_or(FIRST_SEARCH.into()),
            execute: execute.unwrap_or(FIRST_EXECUTE.into()),
        }
    }

    async fn answer(
        self: Arc<Self>,
        person: Person,
        tool: &'static str,
        input: String,
    ) -> Arc<Answer> {
        let began = Instant::now();
        let asks_about = job_number(&input).filter(|_| tool == "search");
        let row = if asks_about.is_some() { "job" } else { tool };
        let id = match calls::begin(&self.db, &person, row, input.len()).await {
            Ok(id) => id,
            Err(e) => {
                // Without a number the call cannot be followed, so it does not start.
                eprintln!("Error: {e:#}");
                return Arc::new(Answer::sorry(
                    "bridge_problem",
                    "The bridge had a problem. Nothing was done. Try again.",
                ));
            }
        };
        if let Some(job) = asks_about {
            // Waiting for a job holds a request open, so it counts like any other call.
            let Some(_place) = self.jobs.start_waiting(&person) else {
                return self.refuse(id, began, "busy", format!("{MOST_JOB_WAITS} questions about jobs are waiting already. This one was not started. Try again in a moment.")).await;
            };
            let answer = match self.jobs.find(&person, job) {
                Some(ending) => self.wait(ending, job).await,
                None => Arc::new(Answer::sorry(
                    "unknown_job",
                    format!(
                        "There is no result for job {job} any more. Check the state of the project with status()."
                    ),
                )),
            };
            self.log(id, began, &answer).await;
            return answer;
        }
        if input.len() > LARGEST_INPUT {
            return self.refuse(id, began, "too_big", format!("That is too long: at most {LARGEST_INPUT} letters at once. Nothing was done.")).await;
        }
        let (tell, ending) = watch::channel(None);
        if !self.jobs.add(&person, id, ending.clone()) {
            return self.refuse(id, began, "busy", format!("{MOST_CALLS_AT_ONCE} things are running already. This one was not started. Wait for one to finish, then try again.")).await;
        }
        // The work runs by itself, so it goes on and is written down even if Claude stops waiting.
        let (bridge, worker) = (self.clone(), person.clone());
        tokio::spawn(async move {
            let work = bridge.computers.call(&bridge.db, &worker, id, tool, input);
            let answer = timeout(bridge.settings.longest_call, work).await;
            let mut answer = answer.unwrap_or_else(|_| Answer::sorry("gave_up", "That took too long and was given up. Check the state of the project with status()."));
            if size(&answer) > LARGEST_ANSWER {
                answer = Answer::sorry(
                    "too_big",
                    "The answer was too big to send. Return less, or fewer pictures.",
                );
            }
            bridge.log(id, began, &answer).await;
            let _ = tell.send(Some(Arc::new(answer)));
        });
        let answer = self.wait(ending, id).await;
        if answer.outcome != "still_working" {
            self.jobs.remove(&person, id);
        }
        answer
    }

    async fn refuse(
        &self,
        id: i64,
        began: Instant,
        outcome: &'static str,
        text: String,
    ) -> Arc<Answer> {
        let answer = Answer::sorry(outcome, text);
        self.log(id, began, &answer).await;
        Arc::new(answer)
    }

    async fn wait(&self, mut ending: watch::Receiver<Ending>, job: i64) -> Arc<Answer> {
        match timeout(
            self.settings.answer_within,
            ending.wait_for(Option::is_some),
        )
        .await
        {
            Ok(Ok(answer)) => answer.clone().unwrap_or_else(|| still_working(job)),
            Ok(Err(_)) => Arc::new(Answer::sorry(
                "bridge_problem",
                "The bridge had a problem. Check the state of the project with status().",
            )),
            Err(_) => still_working(job),
        }
    }

    async fn log(&self, id: i64, began: Instant, answer: &Answer) {
        if let Err(e) =
            calls::end(&self.db, id, began.elapsed(), size(answer), answer.outcome).await
        {
            eprintln!("Could not write down call {id}: {e:#}");
        }
    }
}

fn still_working(job: i64) -> Arc<Answer> {
    let text = format!(
        "Still working on it, as job {job}. Do not run it again. Get the result with the search tool: \"job {job}\"."
    );
    Arc::new(Answer {
        outcome: "still_working",
        worked: true,
        parts: vec![Part::Text { text }],
    })
}

fn size(answer: &Answer) -> usize {
    let one = |p: &Part| match p {
        Part::Text { text } => text.len(),
        Part::Picture { data, .. } => data.len(),
    };
    answer.parts.iter().map(one).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_questions_are_told_apart_from_other_searches() {
        assert_eq!(job_number(" Job 17"), Some(17));
        assert_eq!(job_number("job #17"), Some(17));
        assert_eq!(job_number("job of the editor"), None);
        assert_eq!(job_number("make_clip"), None);
    }

    #[test]
    fn the_first_descriptions_never_talk_about_buying() {
        for text in [FIRST_SEARCH, FIRST_EXECUTE] {
            for word in ["buy", "credit", "price", "pay"] {
                assert!(!text.to_lowercase().contains(word));
            }
        }
    }
}
