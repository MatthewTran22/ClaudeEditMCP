//! The real bridge and the real helper, with a pretend lab. Each runs in a runtime of its own,
//! so a test can crash one of them: everything in it stops at once, without a goodbye.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bridge::credits::{self, Pots};
use helper::{Settings, lab::Lab};
use rmcp::model::{CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool};
use rmcp::service::RequestContext;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager};
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Value, json};
use tokio::runtime::Runtime;

fn runtime() -> Runtime {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
}

fn crash(runtime: Runtime) {
    runtime.shutdown_timeout(Duration::from_secs(2));
}

/// A test keeps its ports while something of it has crashed, or another test would move in there.
static TAKEN: Mutex<Vec<u16>> = Mutex::new(Vec::new());

fn free_port(runtime: &Runtime) -> (u16, tokio::net::TcpListener) {
    loop {
        for port in 4361..=4369 {
            let mut taken = TAKEN.lock().unwrap();
            if !taken.contains(&port) && let Ok(l) = runtime.block_on(bridge::listen(port)) {
                taken.push(port);
                return (port, l);
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Understands one kind of line: "//make <name>". A name with "bad" in it fails to export.
#[derive(Clone)]
struct PretendLab {
    folder: PathBuf,
    problem: Arc<Mutex<Option<String>>>,
    takes: Duration,
    /// Two videos can be finished at the same moment.
    saving: Arc<Mutex<()>>,
}

impl PretendLab {
    fn clips(&self) -> Vec<Value> {
        let read = std::fs::read(self.folder.join("project.json")).unwrap_or_default();
        serde_json::from_slice::<Value>(&read).ok().and_then(|p| p["clips"].as_array().cloned()).unwrap_or_default()
    }

    fn save(&self, name: &str, file: Option<&str>) {
        let _turn = self.saving.lock().unwrap();
        let mut clips = self.clips();
        clips.retain(|c| c["name"] != name);
        clips.push(json!({ "name": name, "file": file }));
        std::fs::write(self.folder.join("project.json"), json!({ "clips": clips }).to_string()).unwrap();
    }

    fn execute(&self, code: &str) -> Result<String, String> {
        let folder = self.folder.display().to_string();
        if code.contains("problem: s.problem") {
            let problem = self.problem.lock().unwrap().clone();
            let busy = problem.is_none() && self.clips().iter().any(|c| c["file"].is_null());
            return Ok(json!({ "folder": folder, "now": busy.then_some("making it"), "problem": problem }).to_string());
        }
        let names: Vec<String> = code.lines().filter_map(|l| l.strip_prefix("//make ")).map(String::from).collect();
        let lists = code.lines().find_map(|l| l.trim().strip_prefix("const known = ")).unwrap();
        let (known, allowed) = lists.trim_end_matches(';').split_once(", allowed = ").unwrap();
        let known: Value = serde_json::from_str(known).unwrap();
        let allowed: Vec<String> = serde_json::from_str(allowed).unwrap();
        let has = |n: &String| self.clips().iter().any(|c| c["name"] == **n && (c["file"].is_string() || known[&folder].as_array().is_some_and(|k| k.contains(&json!(n)))));
        let new: Vec<&String> = names.iter().filter(|n| !has(n)).collect();
        if new.iter().any(|n| !allowed.contains(n)) {
            return Err(format!("@@NEW{}@@\nNothing was changed.", json!({ "folder": folder, "names": new })));
        }
        *self.problem.lock().unwrap() = None;
        for name in names.clone() {
            self.save(&name, None);
            let lab = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep(lab.takes).await;
                if name.contains("bad") {
                    *lab.problem.lock().unwrap() = Some(format!("Could not make \"{name}\": it broke"));
                } else {
                    lab.save(&name, Some("x.mp4"));
                }
            });
        }
        Ok("saved".into())
    }
}

impl ServerHandler for PretendLab {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn list_tools(&self, _: Option<PaginatedRequestParams>, _: RequestContext<RoleServer>) -> Result<ListToolsResult, ErrorData> {
        let schema = json!({ "type": "object" }).as_object().cloned().unwrap();
        Ok(ListToolsResult::with_all_items(vec![Tool::new("search", "Lab search", schema.clone()), Tool::new("execute", "Lab execute", schema)]))
    }

    async fn call_tool(&self, request: CallToolRequestParams, _: RequestContext<RoleServer>) -> Result<CallToolResponse, ErrorData> {
        let code = request.arguments.unwrap_or_default()["code"].as_str().unwrap_or_default().to_string();
        Ok(match self.execute(&code) {
            Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
            Err(text) => CallToolResult::error(vec![ContentBlock::text(text)]),
        }
        .into())
    }
}

struct World {
    lab: Option<Runtime>,
    bridge: Option<Runtime>,
    helper: Option<Runtime>,
    outside: Runtime,
    bridge_settings: bridge::Settings,
    lab_port: u16,
    bridge_port: u16,
    helper_settings: Settings,
}

impl World {
    /// "takes" is how long the lab needs for one video.
    fn new(takes: Duration) -> World {
        let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{:x}", rand::random::<u64>()));
        std::fs::create_dir_all(&home).unwrap();
        let lab = runtime();
        let (lab_port, listener) = free_port(&lab);
        let pretend = PretendLab { folder: home.clone(), problem: Default::default(), takes, saving: Default::default() };
        let mcp = StreamableHttpService::new(move || Ok(pretend.clone()), LocalSessionManager::default().into(), StreamableHttpServerConfig::default());
        lab.spawn(async move { axum::serve(listener, axum::Router::new().route_service("/mcp", mcp)).await });

        let bridge = runtime();
        let (bridge_port, listener) = free_port(&bridge);
        let address = format!("http://127.0.0.1:{bridge_port}");
        let bridge_settings = bridge::Settings { address: address.clone(), database: home.join("bridge.db"), ..Default::default() };
        bridge.spawn(bridge::serve(bridge_settings.clone(), listener));
        let helper_settings = Settings {
            bridge: address,
            home: home.join("helper"),
            lab: Lab { address: format!("http://127.0.0.1:{lab_port}/mcp") },
            first_retry: Duration::from_millis(100),
            look_every: Duration::from_millis(100),
            ..Default::default()
        };
        let mut world = World { lab: Some(lab), bridge: Some(bridge), helper: None, outside: runtime(), bridge_settings, lab_port, bridge_port, helper_settings };
        world.start_helper();
        world
    }

    fn start_helper(&mut self) {
        let helper = runtime();
        let (stop, stopped) = tokio::sync::watch::channel(false);
        let settings = self.helper_settings.clone();
        helper.spawn(async move {
            let _keep = stop;
            helper::run(settings, stopped).await.unwrap();
        });
        self.helper = Some(helper);
        self.until("the helper is connected", |w| w.presence() == "connected");
    }

    fn start_bridge(&mut self) {
        let bridge = runtime();
        let listener = loop {
            if let Ok(l) = bridge.block_on(bridge::listen(self.bridge_port)) {
                break l;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        bridge.spawn(bridge::serve(self.bridge_settings.clone(), listener));
        self.bridge = Some(bridge);
    }

    fn secrets(&self) -> Option<helper::store::Secrets> {
        helper::store::secrets(&self.helper_settings.home).ok().flatten()
    }

    fn presence(&self) -> String {
        let Some(s) = self.secrets() else { return String::new() };
        self.outside.block_on(async {
            let db = bridge::open_database(&self.bridge_settings.database).await.unwrap();
            sqlx::query_scalar("SELECT presence FROM people WHERE id = ?").bind(s.person).fetch_one(&db).await.unwrap_or_default()
        })
    }

    fn pots(&self) -> Pots {
        let person = self.secrets().unwrap().person;
        self.outside.block_on(async { credits::pots(&bridge::open_database(&self.bridge_settings.database).await.unwrap(), &person).await.unwrap() })
    }

    fn until(&self, what: &str, is_true: impl Fn(&World) -> bool) {
        let began = Instant::now();
        while !is_true(self) {
            assert!(began.elapsed() < Duration::from_secs(20), "waited too long until {what}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn claude(&self, code: &str) -> (bool, String) {
        let link = self.secrets().unwrap().link;
        self.outside.block_on(async {
            let client = ().serve(StreamableHttpClientTransport::from_uri(link.as_str())).await.unwrap();
            let arguments = json!({ "code": code }).as_object().cloned().unwrap();
            let r = client.call_tool(CallToolRequestParams::new("execute").with_arguments(arguments)).await.unwrap();
            let _ = client.cancel().await;
            let ContentBlock::Text(t) = &r.content[0] else { panic!("no text") };
            (r.is_error != Some(true), t.text.clone())
        })
    }
}

impl Drop for World {
    fn drop(&mut self) {
        for r in [self.helper.take(), self.bridge.take(), self.lab.take()].into_iter().flatten() {
            crash(r);
        }
        TAKEN.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| ![self.lab_port, self.bridge_port].contains(p));
    }
}

const QUICK: Duration = Duration::from_millis(300);
const SLOW: Duration = Duration::from_secs(3);

fn pots(free: i64, held: i64, spent: i64) -> Pots {
    Pots { given: 3, free, held, spent }
}

#[test]
fn three_videos_are_free_and_the_fourth_is_refused() {
    let w = World::new(QUICK);
    assert_eq!(w.claude("return 1"), (true, "saved".into()));
    assert_eq!(w.pots(), pots(3, 0, 0), "looking costs nothing");
    assert!(w.claude("//make a\n//make b").0);
    w.until("both are charged", |w| w.pots() == pots(1, 0, 2));
    let (worked, text) = w.claude("//make c\n//make d");
    assert!(!worked && text.contains("2 videos need 2 credits and only 1 is left") && text.contains("https://example.com/credits"), "{text}");
    assert_eq!(w.pots(), pots(1, 0, 2));
    assert!(w.claude("//make c").0);
    w.until("the third is charged", |w| w.pots() == pots(0, 0, 3));
    assert!(w.claude("//make d").1.contains("no credits left"));
    assert!(w.claude("//make c").0, "changing one that is there stays free");
    assert!(w.claude("return 1").0, "looking stays free");
    assert_eq!(w.pots(), pots(0, 0, 3));
}

#[test]
fn a_failed_video_costs_nothing() {
    let w = World::new(QUICK);
    assert!(w.claude("//make bad one").0);
    assert_eq!(w.pots(), pots(2, 1, 0));
    w.until("the credit is back", |w| w.pots() == pots(3, 0, 0));
}

#[test]
fn a_repeated_call_is_charged_once() {
    let w = World::new(SLOW);
    // Claude did not get the answer and sends the same again, while the first is still being made.
    assert!(w.claude("//make a").0);
    assert!(w.claude("//make a").0);
    w.until("it is charged", |w| w.pots() == pots(2, 0, 1));
}

#[test]
fn a_helper_that_crashes_while_making_a_video_still_pays_once() {
    let mut w = World::new(SLOW);
    assert!(w.claude("//make a").0);
    crash(w.helper.take().unwrap());
    w.until("the bridge noticed", |w| w.presence() == "lost");
    assert!(w.claude("return 1").1.contains("cannot be reached"));
    std::thread::sleep(SLOW);
    assert_eq!(w.pots(), pots(2, 1, 0));
    w.start_helper();
    w.until("it is charged", |w| w.pots() == pots(2, 0, 1));
    // And once more, to see that the news is not told again.
    crash(w.helper.take().unwrap());
    w.until("the bridge noticed", |w| w.presence() == "lost");
    w.start_helper();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(w.pots(), pots(2, 0, 1));
}

#[test]
fn a_bridge_that_crashes_while_a_video_is_made_still_charges_once() {
    let mut w = World::new(SLOW);
    assert!(w.claude("//make a").0);
    crash(w.bridge.take().unwrap());
    std::thread::sleep(SLOW + Duration::from_millis(500));
    w.start_bridge();
    w.until("the helper came back by itself and it is charged", |w| w.pots() == pots(2, 0, 1));
    assert!(w.claude("return 1").0);
}

#[test]
fn says_when_the_editor_is_not_running() {
    let mut w = World::new(QUICK);
    crash(w.lab.take().unwrap());
    let (worked, text) = w.claude("//make a");
    assert!(!worked && text.contains("The editor is not running"), "{text}");
    assert_eq!(w.pots(), pots(3, 0, 0));
}

#[test]
fn an_editor_that_closes_in_the_middle_gives_the_credit_back() {
    let mut w = World::new(SLOW);
    assert!(w.claude("//make a").0);
    crash(w.lab.take().unwrap());
    w.until("the credit is back", |w| w.pots() == pots(3, 0, 0));
}
