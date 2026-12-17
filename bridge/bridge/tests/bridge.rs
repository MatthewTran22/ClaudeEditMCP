//! The bridge with a real MCP client on one side and a pretend app on the other.
use std::sync::Arc;
use std::time::Duration;

use bridge::{Settings, access, serve};
use futures_util::{SinkExt, StreamExt};
use protocol::{
    Descriptions, FromApp, FromBridge, JobState, Leaving, NewLink, NewPerson, NewSecret, Outcome,
    PROTOCOL, Part, PermitJob,
};
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, ContentBlock};
use rmcp::transport::StreamableHttpClientTransport;
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Running {
    address: String,
    settings: Settings,
}

/// The tests may only use a few ports, so they wait until one is free.
async fn start(change: impl FnOnce(&mut Settings)) -> Running {
    let listener = loop {
        let mut found = None;
        for port in 4361..=4369 {
            if let Ok(l) = bridge::listen(port).await {
                found = Some((port, l));
                break;
            }
        }
        if let Some(found) = found {
            break found;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let database = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "{:x}.db",
        bridge::now() as u128 * 1000 + rand::random::<u32>() as u128
    ));
    let mut settings = Settings {
        address: format!("http://127.0.0.1:{}", listener.0),
        database,
        ..Default::default()
    };
    change(&mut settings);
    tokio::spawn(serve(settings.clone(), listener.1));
    Running {
        address: settings.address.clone(),
        settings,
    }
}

impl Running {
    async fn person(&self) -> NewPerson {
        reqwest::Client::new()
            .post(format!("{}/people", self.address))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    async fn db(&self) -> bridge::Db {
        bridge::open_database(&self.settings.database)
            .await
            .unwrap()
    }

    async fn socket(&self, secret: &str) -> Result<Socket, tokio_tungstenite::tungstenite::Error> {
        let mut request = format!("{}/app", self.address.replacen("http", "ws", 1))
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("authorization", format!("Bearer {secret}").parse().unwrap());
        Ok(tokio_tungstenite::connect_async(request).await?.0)
    }

    async fn app(&self, p: &NewPerson, computer: &str) -> App {
        self.app_version(p, computer, "0.1.0").await
    }

    async fn app_version(&self, p: &NewPerson, computer: &str, version: &str) -> App {
        self.app_named(p, computer, computer, version).await
    }

    async fn app_named(&self, p: &NewPerson, id: &str, name: &str, version: &str) -> App {
        let mut app = App(self.socket(&p.helper_secret).await.unwrap());
        app.say(FromApp::Hello {
            protocol: PROTOCOL,
            app_version: version.into(),
            computer_id: id.into(),
            computer_name: name.into(),
            tools: Some(Descriptions {
                search: "Look up.".into(),
                execute: format!("Run a script on {name}."),
            }),
        })
        .await;
        app
    }
}

fn wants(job: &str, edit: &str) -> PermitJob {
    PermitJob {
        job: job.into(),
        edit: edit.into(),
    }
}

struct App(Socket);

impl App {
    async fn say(&mut self, m: FromApp) {
        self.0
            .send(Message::text(serde_json::to_string(&m).unwrap()))
            .await
            .unwrap();
    }

    /// The next message that is not a heartbeat. None when the connection is over.
    async fn hear(&mut self) -> Option<FromBridge> {
        loop {
            match self.0.next().await? {
                Ok(Message::Text(t)) => return Some(serde_json::from_str(&t).unwrap()),
                Ok(Message::Close(_)) | Err(_) => return None,
                _ => {}
            }
        }
    }

    async fn welcome(mut self) -> App {
        assert!(matches!(
            self.hear().await,
            Some(FromBridge::Welcome { .. })
        ));
        self
    }

    /// Answers every call with the name of this computer and what was asked.
    async fn echo(mut self, name: String) {
        while let Some(m) = self.hear().await {
            if let FromBridge::Call { id, input, .. } = m {
                self.say(FromApp::Result {
                    id,
                    outcome: Outcome::Worked,
                    parts: vec![text(format!("{name}: {input}"))],
                })
                .await;
            }
        }
    }
}

fn text(text: impl Into<String>) -> Part {
    Part::Text { text: text.into() }
}

/// Calls a tool as Claude would. Returns whether it worked, and the text.
async fn claude(link: &str, tool: &'static str, input: &str) -> (bool, String) {
    let client = ().serve(StreamableHttpClientTransport::from_uri(link)).await.unwrap();
    let field = if tool == "search" { "query" } else { "code" };
    let arguments = serde_json::json!({ field: input })
        .as_object()
        .cloned()
        .unwrap();
    let result = client
        .call_tool(CallToolRequestParams::new(tool).with_arguments(arguments))
        .await
        .unwrap();
    let _ = client.cancel().await;
    let texts: Vec<String> = result
        .content
        .into_iter()
        .filter_map(|c| {
            if let ContentBlock::Text(t) = c {
                Some(t.text)
            } else {
                None
            }
        })
        .collect();
    (result.is_error != Some(true), texts.join("\n"))
}

async fn tools(link: &str) -> Vec<(String, String)> {
    let client = ().serve(StreamableHttpClientTransport::from_uri(link)).await.unwrap();
    let tools = client.list_all_tools().await.unwrap();
    let _ = client.cancel().await;
    tools
        .into_iter()
        .map(|t| {
            (
                t.name.to_string(),
                t.description.unwrap_or_default().to_string(),
            )
        })
        .collect()
}

#[tokio::test]
async fn always_two_tools_also_when_the_computer_is_off() {
    let b = start(|_| {}).await;
    let p = b.person().await;
    let before = tools(&p.link).await;
    assert_eq!(
        before.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(),
        ["search", "execute"]
    );
    assert!(before.iter().all(|t| !t.1.is_empty()));
    let mut app = b.app(&p, "Desk").await.welcome().await;
    assert_eq!(tools(&p.link).await[1].1, "Run a script on Desk.");
    // A text that sells is not taken over, and the good one is kept.
    app.say(FromApp::Tools {
        tools: Descriptions {
            search: "x".into(),
            execute: "Buy credits!".into(),
        },
    })
    .await;
    app.say(FromApp::Bye {
        reason: Leaving::Closed,
    })
    .await;
    assert!(app.hear().await.is_none());
    assert_eq!(tools(&p.link).await[1].1, "Run a script on Desk.");
}

#[tokio::test]
async fn everyone_only_reaches_their_own_computer() {
    let b = Arc::new(start(|_| {}).await);
    let mut all = Vec::new();
    for i in 0..20 {
        let p = b.person().await;
        let app = b.app(&p, "same id everywhere").await.welcome().await;
        tokio::spawn(app.echo(format!("computer {i}")));
        all.push((i, p));
    }
    let calls = all.into_iter().map(|(i, p)| {
        tokio::spawn(async move {
            for n in 0..5 {
                assert_eq!(
                    claude(&p.link, "execute", &format!("{n}")).await,
                    (true, format!("computer {i}: {n}"))
                );
            }
        })
    });
    for c in calls.collect::<Vec<_>>() {
        c.await.unwrap();
    }
}

#[tokio::test]
async fn an_app_cannot_answer_or_settle_for_someone_else() {
    let b = start(|s| s.answer_within = Duration::from_secs(2)).await;
    let (victim, thief) = (b.person().await, b.person().await);
    let mut theirs = b.app(&victim, "a").await.welcome().await;
    let mut other = b.app(&thief, "b").await.welcome().await;
    theirs
        .say(FromApp::Permit {
            jobs: vec![wants("job", "edit")],
        })
        .await;
    assert!(matches!(
        theirs.hear().await,
        Some(FromBridge::PermitAnswer { allowed: true, .. })
    ));
    other.say(FromApp::Finished { job: "job".into() }).await;
    assert!(matches!(
        other.hear().await,
        Some(FromBridge::Settled {
            state: JobState::Unknown,
            ..
        })
    ));

    let link = victim.link.clone();
    let call = tokio::spawn(async move { claude(&link, "execute", "1").await });
    let Some(FromBridge::Call { id, .. }) = theirs.hear().await else {
        panic!()
    };
    other
        .say(FromApp::Result {
            id,
            outcome: Outcome::Worked,
            parts: vec![text("false")],
        })
        .await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    theirs
        .say(FromApp::Result {
            id,
            outcome: Outcome::Worked,
            parts: vec![text("true")],
        })
        .await;
    assert_eq!(call.await.unwrap(), (true, "true".into()));
}

#[tokio::test]
async fn every_state_has_a_plain_sentence() {
    let b = start(|s| s.oldest_app = "0.1.0".into()).await;
    let p = b.person().await;
    let problem = async |words: &str| {
        let (worked, text) = claude(&p.link, "execute", "return 1").await;
        assert!(
            !worked && text.contains(words),
            "expected \"{words}\" in: {text}"
        );
    };
    problem("has not connected yet").await;

    let mut app = b.app(&p, "Desk").await.welcome().await;
    app.say(FromApp::Bye {
        reason: Leaving::Closed,
    })
    .await;
    assert!(app.hear().await.is_none());
    problem("The editor is not running").await;

    let mut app = b.app(&p, "Desk").await.welcome().await;
    app.say(FromApp::Bye {
        reason: Leaving::Sleep,
    })
    .await;
    assert!(app.hear().await.is_none());
    problem("Your computer is asleep").await;

    drop(b.app(&p, "Desk").await.welcome().await);
    tokio::time::sleep(Duration::from_millis(300)).await;
    problem("cannot be reached").await;

    let one = b.app(&p, "Desk").await.welcome().await;
    let mut two = b.app(&p, "Laptop").await.welcome().await;
    problem("open on 2 computers: Desk (connected just now, code Desk) and Laptop (connected just now, code Lapt)").await;
    problem("helper new-secret").await;
    two.say(FromApp::Bye {
        reason: Leaving::Closed,
    })
    .await;
    assert!(two.hear().await.is_none());
    tokio::spawn(one.echo("Desk".into()));
    assert!(claude(&p.link, "execute", "1").await.0);

    // The same computer coming back is not a second computer.
    let again = b.app(&p, "Desk").await.welcome().await;
    tokio::spawn(again.echo("Desk again".into()));
    assert_eq!(claude(&p.link, "execute", "1").await.1, "Desk again: 1");

    let mut old = b.app_version(&p, "Desk", "0.0.9").await;
    assert!(matches!(
        old.hear().await,
        Some(FromBridge::UpdateNeeded { .. })
    ));
    problem("too old").await;
}

#[tokio::test]
async fn slow_work_gets_a_job_number() {
    let b = start(|s| s.answer_within = Duration::from_millis(700)).await;
    let (p, other) = (b.person().await, b.person().await);
    let mut app = b.app(&p, "Desk").await.welcome().await;
    let worker = tokio::spawn(async move {
        let Some(FromBridge::Call { id, .. }) = app.hear().await else {
            panic!()
        };
        tokio::time::sleep(Duration::from_millis(1000)).await;
        app.say(FromApp::Result {
            id,
            outcome: Outcome::Worked,
            parts: vec![text("at last")],
        })
        .await;
        app
    });
    let (worked, first) = claude(&p.link, "execute", "slow()").await;
    assert!(worked && first.contains("Still working"), "{first}");
    let job = first.split('"').nth(1).unwrap().to_string();
    let _app = worker.await.unwrap();
    assert!(
        claude(&other.link, "search", &job)
            .await
            .1
            .contains("There is no result")
    );
    // Asking twice gives the same, in case the first answer got lost.
    assert_eq!(
        claude(&p.link, "search", &job).await,
        (true, "at last".into())
    );
    assert_eq!(
        claude(&p.link, "search", &job).await,
        (true, "at last".into())
    );
}

#[tokio::test]
async fn a_computer_that_drops_in_the_middle_is_said_at_once() {
    let b = start(|_| {}).await;
    let p = b.person().await;
    let mut app = b.app(&p, "Desk").await.welcome().await;
    let link = p.link.clone();
    let call = tokio::spawn(async move { claude(&link, "execute", "1").await });
    assert!(matches!(app.hear().await, Some(FromBridge::Call { .. })));
    drop(app);
    let answer = tokio::time::timeout(Duration::from_secs(5), call)
        .await
        .unwrap()
        .unwrap();
    assert!(
        !answer.0 && answer.1.contains("dropped in the middle"),
        "{}",
        answer.1
    );
}

#[tokio::test]
async fn a_silent_computer_is_noticed() {
    let b = start(|s| {
        (s.heartbeat, s.silence) = (Duration::from_millis(100), Duration::from_millis(400))
    })
    .await;
    let p = b.person().await;
    // Its line stays open, but nobody reads or answers, as when a computer falls asleep.
    let _asleep = b.app(&p, "Desk").await.welcome().await;
    let answer = tokio::time::timeout(Duration::from_secs(5), claude(&p.link, "execute", "1"))
        .await
        .unwrap();
    assert!(answer.1.contains("dropped in the middle"), "{}", answer.1);
    assert!(
        claude(&p.link, "execute", "1")
            .await
            .1
            .contains("asleep or offline")
    );
}

#[tokio::test]
async fn secrets_can_be_replaced() {
    let b = start(|_| {}).await;
    let mut p = b.person().await;
    let mut app = b.app(&p, "Desk").await.welcome().await;
    let ask = async |path: &str, secret: &str| {
        reqwest::Client::new()
            .post(format!("{}{path}", b.address))
            .bearer_auth(secret)
            .send()
            .await
            .unwrap()
    };
    let status = async |link: &str| {
        reqwest::Client::new()
            .post(link)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16()
    };

    let old_link = p.link.clone();
    p.link = ask("/people/link", &p.helper_secret)
        .await
        .json::<NewLink>()
        .await
        .unwrap()
        .link;
    assert_eq!(status(&old_link).await, 404);
    assert_eq!(tools(&p.link).await.len(), 2);

    let old = p.helper_secret.clone();
    p.helper_secret = ask("/people/secret", &old)
        .await
        .json::<NewSecret>()
        .await
        .unwrap()
        .helper_secret;
    assert!(app.hear().await.is_none(), "the old connection must end");
    assert_eq!(ask("/people/link", &old).await.status().as_u16(), 401);
    assert!(b.socket(&old).await.is_err());
    b.app(&p, "Desk").await.welcome().await;
    // The secret of the link does not work for an app, nor the other way round.
    let link_secret = p.link.split('/').nth(4).unwrap().to_string();
    assert!(b.socket(&link_secret).await.is_err());
    assert_eq!(
        status(&format!("{}/c/{}/mcp", b.address, p.helper_secret)).await,
        404
    );
}

#[tokio::test]
async fn limits_hold() {
    let b = start(|_| {}).await;
    let p = b.person().await;
    let mut app = b.app(&p, "Desk").await.welcome().await;
    assert!(
        claude(&p.link, "execute", &"x".repeat(100_001))
            .await
            .1
            .contains("too long")
    );
    let huge = reqwest::Client::new()
        .post(&p.link)
        .body("x".repeat(300_000))
        .send()
        .await
        .unwrap();
    assert_eq!(huge.status().as_u16(), 413);
    let mut calls = Vec::new();
    for _ in 0..4 {
        let link = p.link.clone();
        calls.push(tokio::spawn(
            async move { claude(&link, "execute", "1").await },
        ));
        assert!(matches!(app.hear().await, Some(FromBridge::Call { .. })));
    }
    assert!(
        claude(&p.link, "execute", "1")
            .await
            .1
            .contains("running already")
    );
    // A message far over the limit ends the connection instead of filling the memory.
    let _ = app.0.send(Message::text("x".repeat(5 * 1024 * 1024))).await;
    for c in calls {
        assert!(c.await.unwrap().1.contains("dropped in the middle"));
    }
}

#[tokio::test]
async fn nothing_private_is_written_down() {
    let b = start(|_| {}).await;
    let p = b.person().await;
    let app = b.app(&p, "Desk").await.welcome().await;
    tokio::spawn(app.echo("Desk".into()));
    assert!(
        claude(&p.link, "execute", "PRIVATEWORDS")
            .await
            .1
            .contains("PRIVATEWORDS")
    );
    let db = b.db().await;
    let row: (String, String, i64, i64, String) =
        sqlx::query_as("SELECT person, tool, bytes_in, bytes_out, outcome FROM calls")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(
        row,
        (p.person.clone(), "execute".into(), 12, 18, "worked".into())
    );
    // Look through the files themselves, so no table can be forgotten.
    let wal = b.settings.database.with_extension("db-wal");
    let bytes = [
        std::fs::read(&b.settings.database).unwrap(),
        std::fs::read(wal).unwrap_or_default(),
    ]
    .concat();
    let link_secret = p.link.split('/').nth(4).unwrap();
    let has = |words: &str| bytes.windows(words.len()).any(|w| w == words.as_bytes());
    assert!(has(&p.person), "looked in the wrong place");
    for private in ["PRIVATEWORDS", p.helper_secret.as_str(), link_secret] {
        assert!(!has(private));
    }
}

#[tokio::test]
async fn a_video_that_is_never_reported_stops_counting_by_itself() {
    let b =
        start(|s| (s.longest_hold, s.sweep) = (Duration::from_secs(1), Duration::from_millis(200)))
            .await;
    let p = b.person().await;
    let mut app = b.app(&p, "Desk").await.welcome().await;
    app.say(FromApp::Permit {
        jobs: vec![wants("a", "x")],
    })
    .await;
    assert!(matches!(
        app.hear().await,
        Some(FromBridge::PermitAnswer { allowed: true, .. })
    ));
    let person = bridge::who::Person(p.person.clone());
    let free = || async {
        access::standing(&b.db().await, &person, 1)
            .await
            .unwrap()
            .free_left
    };
    assert_eq!(free().await, 0);
    tokio::time::sleep(Duration::from_millis(3000)).await;
    assert_eq!(free().await, 1);
}

#[tokio::test]
async fn a_restarted_bridge_does_not_wait_for_a_computer_that_is_not_there() {
    let first = start(|_| {}).await;
    let p = first.person().await;
    // A bridge that was killed leaves "connected" behind, and the time is recent.
    sqlx::query("UPDATE people SET presence = 'connected', presence_at = ? WHERE id = ?")
        .bind(bridge::now())
        .bind(&p.person)
        .execute(&first.db().await)
        .await
        .unwrap();
    let again = start(|s| s.database = first.settings.database.clone()).await;
    let link = format!(
        "{}/c/{}/mcp",
        again.address,
        p.link.split('/').nth(4).unwrap()
    );
    let (worked, text) = claude(&link, "search", "anything").await;
    assert!(!worked && text.contains("cannot be reached"), "{text}");
}

#[tokio::test]
async fn two_computers_with_the_same_name_can_be_told_apart() {
    let b = start(|_| {}).await;
    let p = b.person().await;
    let _one = b
        .app_named(&p, "1a2b-first", "MATTHEWPC", "0.1.0")
        .await
        .welcome()
        .await;
    let _two = b
        .app_named(&p, "9f3c-second", "MATTHEWPC", "0.1.0")
        .await
        .welcome()
        .await;
    let (_, text) = claude(&p.link, "search", "x").await;
    assert!(text.contains("MATTHEWPC (connected just now, code 1a2b) and MATTHEWPC (connected just now, code 9f3c)"), "{text}");
}

#[tokio::test]
async fn a_new_computer_replaces_one_that_went_silent() {
    let b = start(|s| s.heartbeat = Duration::from_millis(100)).await;
    let p = b.person().await;
    // Nobody reads or answers, as when a computer falls asleep without saying goodbye.
    let _asleep = b
        .app_named(&p, "old", "Desk", "0.1.0")
        .await
        .welcome()
        .await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let new = b
        .app_named(&p, "new", "Desk", "0.1.0")
        .await
        .welcome()
        .await;
    tokio::spawn(new.echo("new".into()));
    assert_eq!(
        claude(&p.link, "execute", "1").await,
        (true, "new: 1".into())
    );
}

#[tokio::test]
async fn questions_about_a_job_cannot_pile_up() {
    let b = start(|s| s.answer_within = Duration::from_millis(600)).await;
    let p = b.person().await;
    let mut app = b.app(&p, "Desk").await.welcome().await;
    let link = p.link.clone();
    let slow = tokio::spawn(async move { claude(&link, "execute", "slow()").await });
    assert!(matches!(app.hear().await, Some(FromBridge::Call { .. })));
    let first = slow.await.unwrap().1;
    let job = first.split('"').nth(1).unwrap().to_string();
    let asks: Vec<_> = (0..7)
        .map(|_| {
            let (link, job) = (p.link.clone(), job.clone());
            tokio::spawn(async move { claude(&link, "search", &job).await.1 })
        })
        .collect();
    let mut refused = 0;
    for a in asks {
        refused += a.await.unwrap().contains("waiting already") as usize;
    }
    assert_eq!(refused, 3, "four may wait, the rest are told at once");
    drop(app);
}

/// Asks for one permit and returns the bridge's answer.
async fn permit(app: &mut App, jobs: &[(&str, &str)]) -> (bool, String) {
    app.say(FromApp::Permit {
        jobs: jobs.iter().map(|(j, e)| wants(j, e)).collect(),
    })
    .await;
    match app.hear().await {
        Some(FromBridge::PermitAnswer {
            allowed, message, ..
        }) => (allowed, message),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn the_welcome_says_what_access_there_is() {
    let b = start(|_| {}).await;
    let p = b.person().await;
    let mut app = b.app(&p, "Desk").await;
    assert!(matches!(
        app.hear().await,
        Some(FromBridge::Welcome {
            access_until: None,
            free_left: 1,
            ..
        })
    ));
    let until = access::grant(&b.db().await, &p.person, 30).await.unwrap();
    let mut again = b.app(&p, "Desk").await;
    assert!(matches!(
        again.hear().await,
        Some(FromBridge::Welcome { access_until: Some(u), .. }) if u == until
    ));
}

#[tokio::test]
async fn one_free_video_and_then_access_is_asked_for() {
    let b = start(|s| s.access_page = "https://example.com/get".into()).await;
    let p = b.person().await;
    let mut app = b.app(&p, "Desk").await.welcome().await;
    assert_eq!(permit(&mut app, &[("a", "x")]).await, (true, String::new()));
    let (allowed, message) = permit(&mut app, &[("b", "y")]).await;
    assert!(
        !allowed && message.contains("https://example.com/get"),
        "{message}"
    );
    assert!(!message.to_lowercase().contains("credit"));
    // Asking twice, the same edit under another job and another name for the same clips: all free.
    assert!(permit(&mut app, &[("a", "x")]).await.0);
    assert!(permit(&mut app, &[("c", "x")]).await.0);
    // A new edit needs access, and with it the permit comes through, also after a restart of the app.
    access::grant(&b.db().await, &p.person, 1).await.unwrap();
    assert!(permit(&mut app, &[("b", "y")]).await.0);
    access::end(&b.db().await, &p.person).await.unwrap();
    let (allowed, message) = permit(&mut app, &[("d", "z")]).await;
    assert!(!allowed && message.contains("has ended"), "{message}");
}

#[tokio::test]
async fn an_app_cannot_give_itself_access_or_time() {
    let b = start(|_| {}).await;
    let p = b.person().await;
    let mut app = b.app(&p, "Desk").await.welcome().await;
    // A time or an edit in a message that is not in the protocol ends the connection.
    app.0
        .send(Message::text(
            r#"{"type":"grant","access_until":9999999999}"#,
        ))
        .await
        .unwrap();
    assert!(app.hear().await.is_none());
    let person = bridge::who::Person(p.person.clone());
    let s = access::standing(&b.db().await, &person, 1).await.unwrap();
    assert_eq!((s.until, s.ended), (None, false));
}

#[tokio::test]
async fn the_apps_own_clock_changes_nothing() {
    // No message of the protocol has a time. The end date is only compared with the bridge's own clock,
    // so an app whose clock is set back gets nothing.
    let b = start(|_| {}).await;
    let p = b.person().await;
    let mut app = b.app(&p, "Desk").await.welcome().await;
    permit(&mut app, &[("a", "x")]).await;
    access::end(&b.db().await, &p.person).await.unwrap();
    assert!(!permit(&mut app, &[("b", "y")]).await.0);
}

#[tokio::test]
async fn a_third_computer_is_turned_away() {
    let b = start(|_| {}).await;
    let p = b.person().await;
    let _one = b.app(&p, "one").await.welcome().await;
    let _two = b.app(&p, "two").await.welcome().await;
    let mut three = b.app(&p, "three").await;
    assert!(three.hear().await.is_none());
    // Another person is not affected, and one of the two coming back (same id) is not a third.
    let q = b.person().await;
    b.app(&q, "one").await.welcome().await;
    b.app(&p, "one").await.welcome().await;
}

#[tokio::test]
async fn the_computers_that_may_be_connected_can_be_set() {
    let b = start(|s| s.max_computers = 1).await;
    let p = b.person().await;
    let _one = b.app(&p, "one").await.welcome().await;
    assert!(b.app(&p, "two").await.hear().await.is_none());
}

#[tokio::test]
async fn an_old_app_is_asked_to_update() {
    let b = start(|_| {}).await;
    let p = b.person().await;
    let mut app = App(b.socket(&p.helper_secret).await.unwrap());
    app.say(FromApp::Hello {
        protocol: 1,
        app_version: "0.1.0".into(),
        computer_id: "old".into(),
        computer_name: "old".into(),
        tools: None,
    })
    .await;
    assert!(matches!(
        app.hear().await,
        Some(FromBridge::UpdateNeeded { .. })
    ));
}
