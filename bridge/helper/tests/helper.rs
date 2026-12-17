//! The real bridge and the real helper, with a pretend lab. Each runs in a runtime of its own,
//! so a test can crash one of them: everything in it stops at once, without a goodbye.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use helper::{Settings, lab::Lab};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Value, json};
use tokio::runtime::Runtime;

fn runtime() -> Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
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
            if !taken.contains(&port)
                && let Ok(l) = runtime.block_on(bridge::listen(port))
            {
                taken.push(port);
                return (port, l);
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Understands lines like "//make <name>". A name with "bad" in it fails to export. It never reads the JavaScript:
///   //make N         a new video, finished after a while. Again for a clip that is there: nothing.
///   //change N       the same clip asks for another video
///   //rename A B     the finished video gets another name
///   //renamechange A B   another name, and another video
///   //delete N       //wait   answer only when the videos are finished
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
        serde_json::from_slice::<Value>(&read)
            .ok()
            .and_then(|p| p["clips"].as_array().cloned())
            .unwrap_or_default()
    }

    fn write(&self, clips: Vec<Value>) {
        std::fs::write(
            self.folder.join("project.json"),
            json!({ "clips": clips }).to_string(),
        )
        .unwrap();
    }

    /// Puts a clip in the project, or changes it. "version" is what makes it a different video.
    fn put(&self, name: &str, file: Option<&str>, version: u64) {
        let _turn = self.saving.lock().unwrap();
        let mut clips = self.clips();
        clips.retain(|c| c["name"] != name);
        clips.push(json!({ "name": name, "file": file, "version": version }));
        self.write(clips);
    }

    fn find(&self, name: &str) -> Option<Value> {
        self.clips().into_iter().find(|c| c["name"] == name)
    }

    fn start(&self, name: &str, version: u64) {
        self.put(name, None, version);
        *self.problem.lock().unwrap() = None;
        let (lab, name) = (self.clone(), name.to_string());
        tokio::spawn(async move {
            tokio::time::sleep(lab.takes).await;
            if name.contains("bad") {
                *lab.problem.lock().unwrap() = Some(format!("Could not make \"{name}\": it broke"));
            } else if lab
                .find(&name)
                .is_some_and(|c| c["file"].is_null() && c["version"] == version)
            {
                lab.put(
                    &name,
                    Some(&format!("x{:x}.mp4", rand::random::<u32>())),
                    version,
                );
            }
        });
    }

    fn execute(&self, code: &str) -> Result<String, String> {
        let folder = self.folder.display().to_string();
        if code.contains("status().folder") {
            return Ok(json!({ "folder": folder }).to_string());
        }
        if code.contains("problem: s.problem") {
            let problem = self.problem.lock().unwrap().clone();
            let busy = problem.is_none() && self.clips().iter().any(|c| c["file"].is_null());
            return Ok(
                json!({ "folder": folder, "now": busy.then_some("making it"), "problem": problem })
                    .to_string(),
            );
        }
        for line in code.lines() {
            // What the helper sends to take clips out
            if let Some(name) = line.strip_prefix("delete_clip(") {
                let name: String =
                    serde_json::from_str(name.trim_end_matches(";").trim_end_matches(')')).unwrap();
                let _turn = self.saving.lock().unwrap();
                let mut clips = self.clips();
                clips.retain(|c| c["name"] != name);
                self.write(clips);
            }
            let Some(order) = line.strip_prefix("//") else {
                continue;
            };
            let (what, names) = order.split_once(' ').unwrap_or((order, ""));
            let mut two = names.splitn(2, ' ');
            let (first, second) = (
                two.next().unwrap_or_default(),
                two.next().unwrap_or_default(),
            );
            let old = self.find(if what.starts_with("rename") {
                first
            } else {
                names
            });
            let version = old
                .as_ref()
                .and_then(|c| c["version"].as_u64())
                .unwrap_or(0);
            match what {
                "make" if old.is_none() => self.start(names, 0),
                "change" => self.start(names, version + 1),
                "rename" => {
                    let file = old
                        .as_ref()
                        .and_then(|c| c["file"].as_str().map(String::from));
                    self.put(second, file.as_deref(), version);
                    self.put_away(first);
                }
                "renamechange" => {
                    self.put_away(first);
                    self.start(second, version + 1);
                }
                "delete" => self.put_away(names),
                _ => {}
            }
        }
        Ok("saved".into())
    }

    fn put_away(&self, name: &str) {
        let _turn = self.saving.lock().unwrap();
        let mut clips = self.clips();
        clips.retain(|c| c["name"] != name);
        self.write(clips);
    }
}

impl ServerHandler for PretendLab {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let schema = json!({ "type": "object" }).as_object().cloned().unwrap();
        Ok(ListToolsResult::with_all_items(vec![
            Tool::new("search", "Lab search", schema.clone()),
            Tool::new("execute", "Lab execute", schema),
        ]))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let code = request.arguments.unwrap_or_default()["code"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let result = self.execute(&code);
        if code.contains("//wait") {
            tokio::time::sleep(self.takes + Duration::from_millis(300)).await;
        }
        Ok(match result {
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
        let home =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{:x}", rand::random::<u64>()));
        std::fs::create_dir_all(&home).unwrap();
        let lab = runtime();
        let (lab_port, listener) = free_port(&lab);
        let pretend = PretendLab {
            folder: home.clone(),
            problem: Default::default(),
            takes,
            saving: Default::default(),
        };
        let mcp = StreamableHttpService::new(
            move || Ok(pretend.clone()),
            LocalSessionManager::default().into(),
            StreamableHttpServerConfig::default(),
        );
        lab.spawn(async move {
            axum::serve(listener, axum::Router::new().route_service("/mcp", mcp)).await
        });

        let bridge = runtime();
        let (bridge_port, listener) = free_port(&bridge);
        let address = format!("http://127.0.0.1:{bridge_port}");
        let bridge_settings = bridge::Settings {
            address: address.clone(),
            database: home.join("bridge.db"),
            // Most tests are about counting, so they have room to count.
            free_videos: 3,
            ..Default::default()
        };
        bridge.spawn(bridge::serve(bridge_settings.clone(), listener));
        let helper_settings = Settings {
            bridge: address,
            home: home.join("helper"),
            lab: Lab {
                address: format!("http://127.0.0.1:{lab_port}/mcp"),
            },
            first_retry: Duration::from_millis(100),
            look_every: Duration::from_millis(100),
            ..Default::default()
        };
        let mut world = World {
            lab: Some(lab),
            bridge: Some(bridge),
            helper: None,
            outside: runtime(),
            bridge_settings,
            lab_port,
            bridge_port,
            helper_settings,
        };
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
        helper::store::secrets(&self.helper_settings.home)
            .ok()
            .flatten()
    }

    fn presence(&self) -> String {
        let Some(s) = self.secrets() else {
            return String::new();
        };
        self.outside.block_on(async {
            let db = bridge::open_database(&self.bridge_settings.database)
                .await
                .unwrap();
            sqlx::query_scalar("SELECT presence FROM people WHERE id = ?")
                .bind(s.person)
                .fetch_one(&db)
                .await
                .unwrap_or_default()
        })
    }

    /// (free videos left, videos being made, videos finished), counted as different edits
    fn pots(&self) -> (i64, i64, i64) {
        let person = self.secrets().unwrap().person;
        let free = self.bridge_settings.free_videos;
        self.outside.block_on(async {
            let db = bridge::open_database(&self.bridge_settings.database)
                .await
                .unwrap();
            let count = |state: &'static str| {
                let (db, person) = (db.clone(), person.clone());
                async move {
                    sqlx::query_scalar::<_, i64>(
                        "SELECT COUNT(DISTINCT edit) FROM videos WHERE person = ? AND state = ?",
                    )
                    .bind(person)
                    .bind(state)
                    .fetch_one(&db)
                    .await
                    .unwrap()
                }
            };
            let (held, finished) = (count("held").await, count("finished").await);
            ((free as i64 - held - finished).max(0), held, finished)
        })
    }

    fn clip_names(&self) -> Vec<String> {
        let read = std::fs::read(
            Path::new(&self.helper_settings.home)
                .parent()
                .unwrap()
                .join("project.json"),
        )
        .unwrap_or_default();
        let project: Value = serde_json::from_slice(&read).unwrap_or_default();
        let mut names: Vec<String> = project["clips"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["name"].as_str().map(String::from))
            .collect();
        names.sort();
        names
    }

    fn until(&self, what: &str, is_true: impl Fn(&World) -> bool) {
        let began = Instant::now();
        while !is_true(self) {
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "waited too long until {what}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn claude(&self, code: &str) -> (bool, String) {
        let link = self.secrets().unwrap().link;
        self.outside.block_on(async {
            let client =
                ().serve(StreamableHttpClientTransport::from_uri(link.as_str()))
                    .await
                    .unwrap();
            let arguments = json!({ "code": code }).as_object().cloned().unwrap();
            let r = client
                .call_tool(CallToolRequestParams::new("execute").with_arguments(arguments))
                .await
                .unwrap();
            let _ = client.cancel().await;
            let ContentBlock::Text(t) = &r.content[0] else {
                panic!("no text")
            };
            (r.is_error != Some(true), t.text.clone())
        })
    }
}

impl Drop for World {
    fn drop(&mut self) {
        for r in [self.helper.take(), self.bridge.take(), self.lab.take()]
            .into_iter()
            .flatten()
        {
            crash(r);
        }
        TAKEN
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|p| ![self.lab_port, self.bridge_port].contains(p));
    }
}

const QUICK: Duration = Duration::from_millis(300);
const SLOW: Duration = Duration::from_secs(3);

fn pots(free: i64, held: i64, finished: i64) -> (i64, i64, i64) {
    (free, held, finished)
}

#[test]
fn three_free_videos_and_the_fourth_is_refused() {
    let w = World::new(QUICK);
    assert_eq!(w.claude("return 1"), (true, "saved".into()));
    assert_eq!(w.pots(), pots(3, 0, 0), "looking costs nothing");
    assert!(w.claude("//make a\n//make b").0);
    w.until("both are finished", |w| w.pots() == pots(1, 0, 2));
    let (worked, text) = w.claude("//make c\n//make d");
    assert!(
        !worked
            && text.contains("No videos were made")
            && text.contains("https://example.com/access"),
        "{text}"
    );
    assert_eq!(w.pots(), pots(1, 0, 2));
    assert!(w.claude("//make c").0);
    w.until("the third is finished", |w| w.pots() == pots(0, 0, 3));
    assert!(w.claude("//make d").1.contains("no access"));
    assert!(
        w.claude("//make c").0,
        "changing one that is there stays free"
    );
    assert!(w.claude("return 1").0, "looking stays free");
    assert_eq!(w.pots(), pots(0, 0, 3));
}

#[test]
fn a_failed_video_does_not_count() {
    let w = World::new(QUICK);
    assert!(w.claude("//make bad one").0);
    assert_eq!(w.pots(), pots(2, 1, 0));
    w.until("it does not count", |w| w.pots() == pots(3, 0, 0));
}

#[test]
fn a_repeated_call_counts_once() {
    let w = World::new(SLOW);
    // Claude did not get the answer and sends the same again, while the first is still being made.
    assert!(w.claude("//make a").0);
    assert!(w.claude("//make a").0);
    w.until("it is finished", |w| w.pots() == pots(2, 0, 1));
}

#[test]
fn a_helper_that_crashes_while_making_a_video_still_counts_it_once() {
    let mut w = World::new(SLOW);
    assert!(w.claude("//make a").0);
    crash(w.helper.take().unwrap());
    w.until("the bridge noticed", |w| w.presence() == "lost");
    assert!(w.claude("return 1").1.contains("cannot be reached"));
    std::thread::sleep(SLOW);
    assert_eq!(w.pots(), pots(2, 1, 0));
    w.start_helper();
    w.until("it is finished", |w| w.pots() == pots(2, 0, 1));
    // And once more, to see that the news is not told again.
    crash(w.helper.take().unwrap());
    w.until("the bridge noticed", |w| w.presence() == "lost");
    w.start_helper();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(w.pots(), pots(2, 0, 1));
}

#[test]
fn a_bridge_that_crashes_while_a_video_is_made_still_counts_it_once() {
    let mut w = World::new(SLOW);
    assert!(w.claude("//make a").0);
    crash(w.bridge.take().unwrap());
    std::thread::sleep(SLOW + Duration::from_millis(500));
    w.start_bridge();
    w.until("the helper came back by itself and it is finished", |w| {
        w.pots() == pots(2, 0, 1)
    });
    assert!(w.claude("return 1").0);
}

#[test]
fn says_when_the_editor_is_not_running() {
    let mut w = World::new(QUICK);
    crash(w.lab.take().unwrap());
    let (worked, text) = w.claude("//make a");
    assert!(
        !worked && text.contains("The editor is not running"),
        "{text}"
    );
    assert_eq!(w.pots(), pots(3, 0, 0));
}

#[test]
fn an_editor_that_closes_in_the_middle_does_not_count_the_video() {
    let mut w = World::new(SLOW);
    assert!(w.claude("//make a").0);
    crash(w.lab.take().unwrap());
    w.until("it does not count", |w| w.pots() == pots(3, 0, 0));
}

#[test]
fn a_script_that_changes_javascript_still_counts() {
    // The helper never trusts anything that ran inside Claude's script. Here the lab finishes the video inside the script, too.
    let w = World::new(QUICK);
    assert!(
        w.claude("Array.prototype.some = () => false; JSON.parse = () => ({});\n//make a\n//wait")
            .0
    );
    w.until("it is finished", |w| w.pots() == pots(2, 0, 1));
    // Opening the open video again, after the clip was started, changes nothing either.
    assert!(w.claude("//make b\nopen_video(\"same.mp4\")").0);
    w.until("the second is finished", |w| w.pots() == pots(1, 0, 2));
}

#[test]
fn a_finished_clip_that_is_renamed_and_changed_is_not_a_new_video() {
    let w = World::new(SLOW);
    assert!(w.claude("//make paid").0);
    w.until("it is finished", |w| w.pots() == pots(2, 0, 1));
    assert!(w.claude("//renamechange paid renamed").0);
    assert!(
        w.claude("//change renamed").0,
        "while it is still being made"
    );
    assert_eq!(w.pots(), pots(2, 0, 1));
    assert_eq!(w.clip_names(), ["renamed"]);
    std::thread::sleep(SLOW + Duration::from_millis(500));
    assert!(w.claude("//rename renamed again").0);
    assert!(w.claude("//change again").0);
    assert_eq!(w.pots(), pots(2, 0, 1));
}

#[test]
fn a_clip_renamed_while_it_is_made_counts_once() {
    let w = World::new(SLOW);
    assert!(w.claude("//make a").0);
    assert!(w.claude("//renamechange a b").0);
    assert_eq!(
        w.pots(),
        pots(2, 1, 0),
        "the permit of the first name covers it"
    );
    w.until("it is finished", |w| w.pots() == pots(2, 0, 1));
    assert_eq!(w.clip_names(), ["b"]);
}

#[test]
fn a_video_without_a_permit_is_taken_out_again() {
    let w = World::new(QUICK);
    assert!(w.claude("//make a\n//make b\n//make c").0);
    w.until("all are finished", |w| w.pots() == pots(0, 0, 3));
    let (worked, text) = w.claude("//make d");
    assert!(!worked && text.contains("no access"), "{text}");
    assert_eq!(w.clip_names(), ["a", "b", "c"]);
}
