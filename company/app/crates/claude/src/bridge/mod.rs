//! The app's side of the connection to the bridge. Taken over from bridge/helper: the connection, its
//! messages, the retry rules and the store are the same code. Only what stood in for the app is replaced:
//! `lab` calls our own door instead of a lab over MCP, and `videos` asks for a permit where a video is
//! really made. Off unless the person sets a bridge address.
mod lab;
mod store;
mod videos;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use futures_util::{SinkExt, StreamExt};
use protocol::{
    CLOSED_NEW_SECRET, CLOSED_REPLACED, FromApp, FromBridge, LARGEST_ANSWER, LARGEST_MESSAGE,
    Leaving, NewLink, NewPerson, NewSecret, Outcome, PROTOCOL, PermitJob,
};
use tokio::sync::{mpsc, oneshot, watch};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{self, Message, protocol::WebSocketConfig};

use lab::Lab;
use store::{Secrets, Stage, Store};
use videos::{Done, say};

#[derive(Clone)]
pub struct Settings {
    pub bridge: String,
    pub home: PathBuf,
    pub lab: Lab,
    pub version: String,
    pub computer_name: String,
    /// The bridge sends a sign of life every 20 seconds. After this much silence the connection is dead.
    pub silence: Duration,
    pub first_retry: Duration,
}

impl Settings {
    /// `home` is where the helper keeps its secret and its jobs.
    pub fn new(lab: Lab, bridge: &str, home: PathBuf) -> Settings {
        Settings {
            bridge: bridge.trim_end_matches('/').to_string(),
            home,
            lab,
            version: env!("CARGO_PKG_VERSION").into(),
            computer_name: std::env::var("COMPUTERNAME").unwrap_or("this computer".into()),
            silence: Duration::from_secs(50),
            first_retry: Duration::from_secs(1),
        }
    }
}

/// Allowed or not, and the sentence that goes with it
type PermitAnswer = (bool, String);

pub struct Helper {
    settings: Settings,
    lab: Lab,
    store: Mutex<Store>,
    script_line: tokio::sync::Mutex<()>,
    /// Where messages for the bridge go. Empty while there is no connection.
    outbox: Mutex<Option<mpsc::UnboundedSender<FromApp>>>,
    permits: Mutex<HashMap<Vec<String>, oneshot::Sender<PermitAnswer>>>,
    descriptions_sent: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn closed(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|s| *s).await;
}

/// Why a connection ended
enum End {
    /// Try again
    Lost,
    NewSecret,
    /// The person closed the helper
    Closed,
}

/// Gets a person from the bridge the very first time.
pub async fn sign_up(settings: &Settings) -> Result<Secrets> {
    if let Some(known) = store::secrets(&settings.home)? {
        return Ok(known);
    }
    let reply = reqwest::Client::new()
        .post(format!("{}/people", settings.bridge))
        .send()
        .await
        .context("the bridge cannot be reached")?;
    let new: NewPerson = reply.error_for_status()?.json().await?;
    let secrets = Secrets {
        person: new.person,
        helper_secret: new.helper_secret,
        link: new.link,
    };
    store::save_secrets(&settings.home, &secrets)?;
    Ok(secrets)
}

async fn ask<T: serde::de::DeserializeOwned>(
    settings: &Settings,
    secrets: &Secrets,
    path: &str,
) -> Result<T> {
    let request = reqwest::Client::new()
        .post(format!("{}{path}", settings.bridge))
        .bearer_auth(&secrets.helper_secret);
    Ok(request
        .send()
        .await
        .context("the bridge cannot be reached")?
        .error_for_status()?
        .json()
        .await?)
}

pub async fn new_link(settings: &Settings) -> Result<String> {
    let mut secrets = sign_up(settings).await?;
    secrets.link = ask::<NewLink>(settings, &secrets, "/people/link")
        .await?
        .link;
    store::save_secrets(&settings.home, &secrets)?;
    Ok(secrets.link)
}

pub async fn new_secret(settings: &Settings) -> Result<()> {
    let mut secrets = sign_up(settings).await?;
    secrets.helper_secret = ask::<NewSecret>(settings, &secrets, "/people/secret")
        .await?
        .helper_secret;
    store::save_secrets(&settings.home, &secrets)
}

/// Keeps one connection open until "stop" turns true. Returns an error when trying again makes no sense.
pub async fn run(settings: Settings, mut stop: watch::Receiver<bool>) -> Result<()> {
    let mut secrets = sign_up(&settings).await?;
    let helper = Arc::new(Helper {
        lab: settings.lab.clone(),
        store: Mutex::new(Store::open(&settings.home)?),
        script_line: Default::default(),
        outbox: Default::default(),
        permits: Default::default(),
        descriptions_sent: AtomicBool::new(false),
        settings,
    });
    // Jobs left open by a crash or a quit. Exports are not taken up again after a restart, so each one
    // is judged by whether its finished video is on the disk: then the bridge hears "finished", else "failed".
    let open: Vec<_> = lock(&helper.store)
        .jobs()
        .iter()
        .filter(|j| j.stage == Stage::Open)
        .cloned()
        .collect();
    for job in open {
        let stage = if videos::video_is_there(&job) {
            Stage::Made
        } else {
            Stage::Failed
        };
        videos::end(&helper, &job, stage);
    }
    let mut pause = helper.settings.first_retry;
    loop {
        let mut welcomed = false;
        let end = helper.connect(&secrets, &mut stop, &mut welcomed).await;
        *lock(&helper.outbox) = None;
        lock(&helper.permits).clear();
        match end? {
            End::Closed => return Ok(()),
            End::Lost => {}
            End::NewSecret => {
                // "helper new-secret" needs a moment to write the new one down.
                tokio::time::sleep(Duration::from_secs(1)).await;
                let newer = store::secrets(&helper.settings.home)?
                    .filter(|s| s.helper_secret != secrets.helper_secret);
                let Some(newer) = newer else {
                    bail!("The secret of this computer was replaced and does not work any more.")
                };
                secrets = newer;
            }
        }
        if welcomed {
            pause = helper.settings.first_retry;
        }
        // The random part keeps thousands of computers from returning in the same second after a restart of the bridge.
        let wait = pause.mul_f64(rand::random_range(0.5..1.5));
        println!(
            "Not connected. Trying again in {:.1} seconds.",
            wait.as_secs_f64()
        );
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = closed(&mut stop) => return Ok(()),
        }
        pause = (pause * 2).min(Duration::from_secs(30));
    }
}

impl Helper {
    fn send(&self, message: FromApp) {
        if let Some(outbox) = lock(&self.outbox).as_ref() {
            let _ = outbox.send(message);
        }
    }

    /// None when the bridge did not answer.
    async fn ask_permit(&self, jobs: Vec<PermitJob>) -> Option<PermitAnswer> {
        let (tell, told) = oneshot::channel();
        lock(&self.permits).insert(jobs.iter().map(|j| j.job.clone()).collect(), tell);
        self.send(FromApp::Permit { jobs });
        tokio::time::timeout(Duration::from_secs(20), told)
            .await
            .ok()?
            .ok()
    }

    async fn connect(
        self: &Arc<Self>,
        secrets: &Secrets,
        stop: &mut watch::Receiver<bool>,
        welcomed: &mut bool,
    ) -> Result<End> {
        let address = format!("{}/app", self.settings.bridge.replacen("http", "ws", 1));
        let mut request = address
            .into_client_request()
            .context("the address of the bridge is wrong")?;
        request.headers_mut().insert(
            "authorization",
            format!("Bearer {}", secrets.helper_secret).parse()?,
        );
        let limits = WebSocketConfig::default()
            .max_message_size(Some(LARGEST_MESSAGE))
            .max_frame_size(Some(LARGEST_MESSAGE));
        let connecting = tokio_tungstenite::connect_async_with_config(request, Some(limits), true);
        let mut socket = match tokio::time::timeout(Duration::from_secs(15), connecting).await {
            Ok(Ok((socket, _))) => socket,
            Ok(Err(tungstenite::Error::Http(reply))) if reply.status() == 401 => {
                return Ok(End::NewSecret);
            }
            _ => return Ok(End::Lost),
        };
        // The bridge waits 10 seconds for our hello, and a lab that hangs must not use them up.
        let tools = tokio::time::timeout(Duration::from_secs(5), self.lab.descriptions())
            .await
            .ok()
            .flatten();
        self.descriptions_sent
            .store(tools.is_some(), Ordering::Relaxed);
        let hello = FromApp::Hello {
            protocol: PROTOCOL,
            app_version: self.settings.version.clone(),
            computer_id: store::computer_id(&self.settings.home)?,
            computer_name: self.settings.computer_name.clone(),
            tools,
        };
        let (outbox, mut letters) = mpsc::unbounded_channel();
        let _ = outbox.send(hello);
        {
            // What the bridge may have missed. Hearing it twice does no harm.
            // Our place for messages is set under the same lock, so a video that ends right now is never forgotten.
            let store = lock(&self.store);
            for j in store
                .jobs()
                .iter()
                .filter(|j| matches!(j.stage, Stage::Made | Stage::Failed))
            {
                let _ = outbox.send(videos::news(&j.id, j.stage));
            }
            *lock(&self.outbox) = Some(outbox);
        }
        loop {
            tokio::select! {
                Some(message) = letters.recv() => {
                    if socket.send(Message::text(serde_json::to_string(&message)?)).await.is_err() {
                        return Ok(End::Lost);
                    }
                }
                // Reading also answers the signs of life from the bridge.
                incoming = tokio::time::timeout(self.settings.silence, socket.next()) => match incoming {
                    Ok(Some(Ok(Message::Text(text)))) => match serde_json::from_str(&text) {
                        Ok(message) => {
                            *welcomed |= matches!(message, FromBridge::Welcome { .. });
                            self.hear(message);
                        }
                        Err(_) => println!("The bridge said something this version does not know."),
                    },
                    Ok(Some(Ok(Message::Close(Some(frame))))) => match u16::from(frame.code) {
                        CLOSED_REPLACED => bail!("A second helper was started on this computer, so this one stops."),
                        CLOSED_NEW_SECRET => return Ok(End::NewSecret),
                        _ => return Ok(End::Lost),
                    },
                    Ok(Some(Ok(_))) => {}
                    _ => return Ok(End::Lost),
                },
                _ = closed(stop) => {
                    let bye = serde_json::to_string(&FromApp::Bye { reason: Leaving::Closed })?;
                    let _ = socket.send(Message::text(bye)).await;
                    let _ = socket.close(None).await;
                    return Ok(End::Closed);
                }
            }
        }
    }

    fn hear(self: &Arc<Self>, message: FromBridge) {
        match message {
            FromBridge::Welcome {
                access_until,
                free_left,
                ..
            } => println!(
                "Connected. {}. Free videos left: {free_left}.",
                if access_until.is_some() {
                    "There is access"
                } else {
                    "There is no access"
                }
            ),
            FromBridge::UpdateNeeded { message, .. } => println!("{message}"),
            FromBridge::PermitAnswer {
                jobs,
                allowed,
                message,
                ..
            } => {
                if let Some(tell) = lock(&self.permits).remove(&jobs) {
                    let _ = tell.send((allowed, message));
                }
            }
            FromBridge::Settled { job, .. } => {
                if let Err(e) = lock(&self.store).settled(&job) {
                    eprintln!("Could not write down a job: {e:#}");
                }
            }
            FromBridge::Call { id, tool, input } => {
                let helper = self.clone();
                tokio::spawn(async move {
                    let done: Done = match tool.as_str() {
                        "search" => helper.lab.call("search", "query", &input).await.into(),
                        "execute" => videos::execute(&helper, &input).await,
                        _ => say(
                            Outcome::Failed,
                            "This version of the editor does not know that tool.",
                        ),
                    };
                    helper.reply(id, done).await;
                });
            }
        }
    }

    async fn reply(&self, id: i64, done: Done) {
        // The editor was started after us, so tell the bridge now what its tools say.
        let missing =
            !self.descriptions_sent.load(Ordering::Relaxed) && done.outcome != Outcome::EditorOff;
        if missing && let Some(tools) = self.lab.descriptions().await {
            self.descriptions_sent.store(true, Ordering::Relaxed);
            self.send(FromApp::Tools { tools });
        }
        let mut result = FromApp::Result {
            id,
            outcome: done.outcome,
            parts: done.parts,
        };
        if serde_json::to_string(&result).map_or(0, |t| t.len()) > LARGEST_ANSWER {
            let sorry = say(
                Outcome::Failed,
                "The script ran, but the answer was too big to send. Return less, or fewer pictures.",
            );
            result = FromApp::Result {
                id,
                outcome: sorry.outcome,
                parts: sorry.parts,
            };
        }
        self.send(result);
    }
}

// ---- Part of the app, not of the helper: starting and stopping it ----

/// The running connection, so that it can be stopped without closing the app.
pub struct Running {
    stop: watch::Sender<bool>,
}

/// Starts the connection again at launch, if the person set one up. Otherwise nothing is connected.
pub fn resume(claude: &Arc<crate::Claude>) {
    let address = crate::lock(&claude.settings).bridge.clone();
    if let Some(address) = address {
        start(claude, &address);
    }
}

fn start(claude: &Arc<crate::Claude>, address: &str) {
    stop(claude);
    let settings = Settings::new(
        Lab {
            claude: claude.clone(),
        },
        address,
        claude.folder.join("bridge"),
    );
    let (tell_stop, stopped) = watch::channel(false);
    *crate::lock(&claude.bridge) = Some(Running { stop: tell_stop });
    claude.runtime.spawn(async move {
        if let Err(e) = run(settings, stopped).await {
            eprintln!("The connection to the bridge ended: {e:#}");
        }
    });
}

fn stop(claude: &crate::Claude) {
    if let Some(running) = crate::lock(&claude.bridge).take() {
        let _ = running.stop.send(true);
    }
}

/// `editor-do bridge on <address>`, `off` and `status`. Remembered in settings.json.
pub fn set(claude: &Arc<crate::Claude>, order: &str) -> String {
    let mut parts = order.split_whitespace();
    match (parts.next(), parts.next()) {
        (Some("on"), Some(address)) => {
            let mut settings = crate::lock(&claude.settings);
            settings.bridge = Some(address.to_string());
            settings.save(&claude.folder);
            drop(settings);
            start(claude, address);
            format!("Connecting to {address}.")
        }
        (Some("off"), _) => {
            let mut settings = crate::lock(&claude.settings);
            settings.bridge = None;
            settings.save(&claude.folder);
            drop(settings);
            stop(claude);
            "Not connected to any bridge.".into()
        }
        (Some(which @ ("link" | "new-link" | "new-secret")), _) => {
            // The helper's own commands. The link is only for testing on this computer: it must never go online.
            let settings = Settings::new(
                Lab {
                    claude: claude.clone(),
                },
                &crate::lock(&claude.settings)
                    .bridge
                    .clone()
                    .unwrap_or_default(),
                claude.folder.join("bridge"),
            );
            let done = claude.runtime.handle().block_on(async {
                match which {
                    "link" => sign_up(&settings).await.map(|s| s.link),
                    "new-link" => new_link(&settings).await,
                    _ => new_secret(&settings)
                        .await
                        .map(|()| "This computer has a new secret.".to_string()),
                }
            });
            done.unwrap_or_else(|e| format!("{e:#}"))
        }
        _ => match crate::lock(&claude.settings).bridge.clone() {
            Some(address) => format!("Set up: {address}"),
            None => "Off. Nothing is connected. Use: editor-do bridge on <address>".into(),
        },
    }
}

#[cfg(test)]
mod tests;
