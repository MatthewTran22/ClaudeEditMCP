//! The computers that are connected right now. Each holds one WebSocket open to us.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anyhow::{Result, bail};
use axum::extract::State;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use protocol::{
    CLOSED_BAD_MESSAGE, CLOSED_NEW_SECRET, CLOSED_REPLACED, CLOSED_TAKEN_OVER, CLOSED_TOO_MANY,
    Descriptions, FromApp, FromBridge, LARGEST_MESSAGE, Leaving, MOST_JOBS, Outcome, PROTOCOL,
    Part,
};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, timeout};

use crate::{Bridge, Db, access, now, who, who::Person};

/// Computers of one account that may be connected at the same time.
pub const MAX_COMPUTERS: usize = 2;

/// What a call ended with. "outcome" goes into the call log.
pub struct Answer {
    pub outcome: &'static str,
    pub worked: bool,
    pub parts: Vec<Part>,
}

impl Answer {
    /// A plain sentence Claude can repeat to the person.
    pub fn sorry(outcome: &'static str, text: impl Into<String>) -> Answer {
        Answer {
            outcome,
            worked: false,
            parts: vec![Part::Text { text: text.into() }],
        }
    }
}

enum Order {
    Send(FromBridge),
    Close(u16, &'static str),
}

struct Connection {
    number: u64,
    computer_id: String,
    computer_name: String,
    /// When it connected, so two computers with the same name can be told apart
    since: i64,
    /// The last time anything came from it, answers to our pings included
    heard: Mutex<Instant>,
    too_old: bool,
    orders: mpsc::Sender<Order>,
    /// Calls this computer has not answered yet. Kept per connection, so nobody can answer for another.
    waiting: Mutex<HashMap<i64, oneshot::Sender<Answer>>>,
}

#[derive(Default)]
pub struct Computers {
    people: Mutex<HashMap<Person, Vec<Arc<Connection>>>>,
    count: AtomicU64,
}

/// A panic elsewhere must not lock everyone out, and these maps are never left half changed.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Computers {
    /// Asks the person's own computer, and waits for as long as it takes.
    pub async fn call(
        &self,
        db: &Db,
        person: &Person,
        id: i64,
        tool: &str,
        input: String,
    ) -> Answer {
        let connections = lock(&self.people).get(person).cloned().unwrap_or_default();
        let connection = match connections.as_slice() {
            [] => return not_connected(db, person).await,
            [one] => one,
            many => return Answer::sorry("two_computers", two_computers(many)),
        };
        if connection.too_old {
            return Answer::sorry(
                "too_old",
                "The editor on your computer is too old to work with Claude. Update it, then try again.",
            );
        }
        let (tell, told) = oneshot::channel();
        lock(&connection.waiting).insert(id, tell);
        let order = Order::Send(FromBridge::Call {
            id,
            tool: tool.into(),
            input,
        });
        let sent = connection.orders.send(order).await.is_ok();
        let answer = if sent { told.await.ok() } else { None };
        // We never repeat a call by ourselves: the script may have run already.
        answer.unwrap_or_else(|| Answer::sorry("dropped", "The connection to your computer dropped in the middle. The work may or may not be done, so check the state of the project with status() before doing it again."))
    }

    pub fn close_all(&self, person: &Person) {
        for c in lock(&self.people).get(person).into_iter().flatten() {
            let _ = c
                .orders
                .try_send(Order::Close(CLOSED_NEW_SECRET, "the secret was replaced"));
        }
    }

    /// The same computer connecting again takes the place of its old connection, which may be half dead.
    /// So does a connection that has been silent for longer than a heartbeat can explain: the computer
    /// probably went to sleep, and its owner must not be locked out until the silence runs out.
    /// Fails when the person already has `most` computers connected that are alive.
    fn add(
        &self,
        person: &Person,
        new: Arc<Connection>,
        stale: Duration,
        most: usize,
    ) -> Result<(), ()> {
        let mut people = lock(&self.people);
        let list = people.entry(person.clone()).or_default();
        list.retain(|old| {
            let same = old.computer_id == new.computer_id;
            let silent = !same && lock(&old.heard).elapsed() > stale;
            if same || silent {
                let order = if same {
                    Order::Close(CLOSED_REPLACED, "this computer connected again")
                } else {
                    Order::Close(
                        CLOSED_TAKEN_OVER,
                        "another computer took your place while this one was silent",
                    )
                };
                let _ = old.orders.try_send(order);
                lock(&old.waiting).clear(); // tells the calls that it dropped
            }
            !(same || silent)
        });
        if list.len() >= most {
            return Err(());
        }
        list.push(new);
        Ok(())
    }

    /// Returns true when this was the person's last connection.
    fn remove(&self, person: &Person, number: u64) -> bool {
        let mut people = lock(&self.people);
        let Some(list) = people.get_mut(person) else {
            return false;
        };
        let before = list.len();
        list.retain(|c| c.number != number);
        let last = before > list.len() && list.is_empty();
        if list.is_empty() {
            people.remove(person);
        }
        last
    }
}

/// Which computers are open, with something that tells two of the same name apart.
fn two_computers(all: &[Arc<Connection>]) -> String {
    let now = now();
    let each: Vec<String> = all
        .iter()
        .map(|c| {
            let minutes = (now - c.since) / 60;
            let id: String = c
                .computer_id
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .take(4)
                .collect();
            format!(
                "{} (connected {}, code {id})",
                c.computer_name,
                if minutes < 1 {
                    "just now".to_string()
                } else {
                    format!("{minutes} min ago")
                }
            )
        })
        .collect();
    format!(
        "The editor is open on {} computers: {}. Close it on the ones you do not want to use, then try again. If one of them is not yours, run \"helper new-secret\" on your own computer to cut the others off.",
        all.len(),
        each.join(" and ")
    )
}

/// "connected" is only true while a connection is open. Older than this without one, it is a leftover.
const CONNECTED_FOR_REAL: i64 = 60;

/// What we know about a computer that has no connection now.
fn presence_without_connection(presence: &str, at: i64, now: i64) -> &str {
    if presence == "connected" && now - at > CONNECTED_FOR_REAL {
        "lost"
    } else {
        presence
    }
}

async fn not_connected(db: &Db, person: &Person) -> Answer {
    let row: Result<(String, i64), _> =
        sqlx::query_as("SELECT presence, presence_at FROM people WHERE id = ?")
            .bind(&person.0)
            .fetch_one(db)
            .await;
    let (presence, at) = row.unwrap_or(("lost".into(), now()));
    let presence = presence_without_connection(&presence, at, now()).to_string();
    let ago = match (now() - at) / 60 {
        ..=0 => "less than a minute ago".to_string(),
        1 => "a minute ago".to_string(),
        m @ 2..=119 => format!("{m} minutes ago"),
        m => format!("{} hours ago", m / 60),
    };
    match presence.as_str() {
        "never" => Answer::sorry(
            "never_connected",
            "The editor has not connected yet. Open it on your computer, then try again.",
        ),
        "closed" => Answer::sorry(
            "editor_off",
            format!(
                "The editor is not running. It was closed {ago}. Open it on your computer, then try again."
            ),
        ),
        "sleep" => Answer::sorry(
            "asleep",
            format!("Your computer is asleep. It went to sleep {ago}. Wake it up, then try again."),
        ),
        "connected" => Answer::sorry(
            "reconnecting",
            "Your computer is connecting again. Try again in half a minute.",
        ),
        _ => Answer::sorry(
            "asleep",
            format!(
                "Your computer cannot be reached. It was last there {ago} and is probably asleep or offline. Wake it up, check that the editor is open, then try again."
            ),
        ),
    }
}

async fn remember(db: &Db, person: &Person, presence: &str) -> Result<()> {
    sqlx::query("UPDATE people SET presence = ?, presence_at = ? WHERE id = ?")
        .bind(presence)
        .bind(now())
        .bind(&person.0)
        .execute(db)
        .await?;
    Ok(())
}

/// What Claude reads about a tool may never talk about buying. Such a text is not taken over.
fn acceptable(d: &Descriptions) -> bool {
    const NOT_HERE: [&str; 31] = [
        "buy",
        "buying",
        "credit",
        "credits",
        "price",
        "prices",
        "pricing",
        "purchase",
        "payment",
        "subscribe",
        "subscription",
        "pay",
        "pays",
        "paying",
        "paid",
        "cost",
        "costs",
        "costing",
        "upgrade",
        "upgrades",
        "checkout",
        "plan",
        "plans",
        "token",
        "tokens",
        "billing",
        "bill",
        "fee",
        "fees",
        "discount",
        "coupon",
    ];
    [&d.search, &d.execute].iter().all(|text| {
        let lower = text.to_lowercase();
        let sells = lower.contains(['$', '€', '£'])
            || lower
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| NOT_HERE.contains(&w));
        !text.trim().is_empty() && text.len() <= 10_000 && !sells
    })
}

async fn save_descriptions(db: &Db, person: &Person, d: &Descriptions) -> Result<()> {
    if !acceptable(d) {
        println!(
            "{}: kept the old tool descriptions, the new ones are empty, too long or talk about buying",
            person.0
        );
        return Ok(());
    }
    sqlx::query("UPDATE people SET search_text = ?, execute_text = ? WHERE id = ?")
        .bind(&d.search)
        .bind(&d.execute)
        .bind(&person.0)
        .execute(db)
        .await?;
    Ok(())
}

fn version(text: &str) -> Vec<u32> {
    text.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

pub async fn connect(
    State(bridge): State<Arc<Bridge>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    match who::from_app(&bridge.db, &headers).await {
        Err(no) => no.into_response(),
        Ok(person) => upgrade
            .max_message_size(LARGEST_MESSAGE)
            .max_frame_size(LARGEST_MESSAGE)
            .on_upgrade(move |mut socket| async move {
                let end = serve(&bridge, &person, &mut socket).await;
                let (code, reason) = end.unwrap_or_else(|e| {
                    println!("{}: connection ended: {e}", person.0);
                    (CLOSED_BAD_MESSAGE, "that message was not understood")
                });
                let goodbye = Message::Close(Some(CloseFrame {
                    code,
                    reason: reason.into(),
                }));
                let _ = timeout(Duration::from_secs(5), socket.send(goodbye)).await;
            }),
    }
}

const NORMAL: (u16, &str) = (1000, "bye");

async fn send(socket: &mut WebSocket, message: &FromBridge) -> Result<()> {
    let text = serde_json::to_string(message)?;
    // A computer that stops reading must not hold us up for ever.
    timeout(Duration::from_secs(30), socket.send(Message::text(text))).await??;
    Ok(())
}

/// The whole life of one connection. Returns how to close it.
async fn serve(
    bridge: &Bridge,
    person: &Person,
    socket: &mut WebSocket,
) -> Result<(u16, &'static str)> {
    let db = &bridge.db;
    let first = timeout(Duration::from_secs(10), socket.recv()).await?;
    let Some(Ok(Message::Text(first))) = first else {
        bail!("no hello")
    };
    let FromApp::Hello {
        protocol,
        app_version,
        computer_id,
        computer_name,
        tools,
    } = read(&first)?
    else {
        bail!("the first message must be hello")
    };
    if computer_id.is_empty() || computer_id.len() > 100 {
        bail!("bad computer_id");
    }
    let too_old =
        protocol < PROTOCOL || version(&app_version) < version(&bridge.settings.oldest_app);
    if let Some(tools) = tools.filter(|_| !too_old) {
        save_descriptions(db, person, &tools).await?;
    }
    let (orders, mut inbox) = mpsc::channel(32);
    let connection = Arc::new(Connection {
        number: bridge.computers.count.fetch_add(1, Ordering::Relaxed),
        computer_id,
        computer_name: computer_name
            .chars()
            .filter(|c| !c.is_control())
            .take(40)
            .collect(),
        since: now(),
        heard: Mutex::new(Instant::now()),
        too_old,
        orders,
        waiting: Default::default(),
    });
    let room = bridge.computers.add(
        person,
        connection.clone(),
        bridge.settings.heartbeat * 3 / 2,
        bridge.settings.max_computers,
    );
    if room.is_err() {
        return Ok((
            CLOSED_TOO_MANY,
            "this account already has the most computers",
        ));
    }

    let mut left = "lost";
    let end = talk(bridge, person, socket, &connection, &mut inbox, &mut left).await;

    // Closing the inbox first makes a call that is being handed over right now fail too, instead of waiting for ever.
    inbox.close();
    let last = bridge.computers.remove(person, connection.number);
    lock(&connection.waiting).clear();
    if last {
        remember(db, person, left).await?;
    }
    end
}

async fn talk(
    bridge: &Bridge,
    person: &Person,
    socket: &mut WebSocket,
    me: &Connection,
    inbox: &mut mpsc::Receiver<Order>,
    left: &mut &'static str,
) -> Result<(u16, &'static str)> {
    remember(&bridge.db, person, "connected").await?;
    if me.too_old {
        let at_least = bridge.settings.oldest_app.clone();
        let message =
            format!("This version is too old to work with Claude. Update to {at_least} or newer.");
        send(socket, &FromBridge::UpdateNeeded { at_least, message }).await?;
    } else {
        let standing = access::standing(&bridge.db, person, bridge.settings.free_videos).await?;
        send(
            socket,
            &FromBridge::Welcome {
                person: person.0.clone(),
                access_until: standing.until,
                free_left: standing.free_left,
            },
        )
        .await?;
    }
    let mut heartbeat = tokio::time::interval(bridge.settings.heartbeat);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            order = inbox.recv() => match order {
                Some(Order::Send(message)) => send(socket, &message).await?,
                Some(Order::Close(code, reason)) => return Ok((code, reason)),
                None => return Ok(NORMAL),
            },
            _ = heartbeat.tick() => {
                if heard.elapsed() > bridge.settings.silence {
                    return Ok((1001, "silent for too long"));
                }
                timeout(Duration::from_secs(30), socket.send(Message::Ping(Default::default()))).await??;
            }
            incoming = socket.recv() => {
                heard = Instant::now();
                *lock(&me.heard) = heard;
                let text = match incoming {
                    Some(Ok(Message::Text(text))) => text,
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    Some(Ok(Message::Binary(_))) => bail!("a binary message"),
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return Ok(NORMAL),
                };
                match read(&text)? {
                    FromApp::Bye { reason } => {
                        *left = match reason { Leaving::Closed => "closed", Leaving::Sleep => "sleep" };
                        return Ok(NORMAL);
                    }
                    FromApp::Hello { .. } => bail!("a second hello"),
                    // Old apps may still report how their jobs ended, so a video is not lost by updating late.
                    FromApp::Permit { .. } | FromApp::Tools { .. } if me.too_old => {}
                    message => if let Some(reply) = handle(bridge, person, me, message).await? {
                        send(socket, &reply).await?;
                    },
                }
            }
        }
    }
}

/// The error never repeats the message, because that could hold the person's words.
fn read(text: &str) -> Result<FromApp> {
    serde_json::from_str(text).map_err(|e| {
        anyhow::anyhow!(
            "a message that does not follow the protocol, at letter {}",
            e.column()
        )
    })
}

async fn handle(
    bridge: &Bridge,
    person: &Person,
    me: &Connection,
    message: FromApp,
) -> Result<Option<FromBridge>> {
    let db = &bridge.db;
    match message {
        FromApp::Result { id, outcome, parts } => {
            let answer = match outcome {
                Outcome::Worked => Answer {
                    outcome: "worked",
                    worked: true,
                    parts,
                },
                Outcome::Failed => Answer {
                    outcome: "failed",
                    worked: false,
                    parts,
                },
                Outcome::NoAccess => Answer {
                    outcome: "no_access",
                    worked: false,
                    parts,
                },
                Outcome::EditorOff => Answer::sorry(
                    "editor_off",
                    "The editor is not running on your computer. Open it, then try again.",
                ),
            };
            // An answer to a call nobody waits for any more is dropped.
            if let Some(tell) = lock(&me.waiting).remove(&id) {
                let _ = tell.send(answer);
            }
            Ok(None)
        }
        FromApp::Tools { tools } => {
            save_descriptions(db, person, &tools).await?;
            Ok(None)
        }
        FromApp::Permit { jobs } => {
            if jobs.is_empty()
                || jobs.len() > MOST_JOBS
                || jobs.iter().any(|j| {
                    j.job.is_empty() || j.job.len() > 100 || j.edit.is_empty() || j.edit.len() > 200
                })
            {
                bail!("a permit for no jobs, too many jobs, or a bad job or edit name");
            }
            let settings = &bridge.settings;
            let message = match access::ask(db, person, &jobs, settings.free_videos).await? {
                access::Permit::Allowed => String::new(),
                access::Permit::NoAccess { ended } => {
                    no_access(ended, jobs.len(), &settings.access_page)
                }
                access::Permit::Over => "This video was given up before. Start it again.".into(),
                access::Permit::OtherEdit => {
                    "This job belongs to another video. Every video needs its own job.".into()
                }
            };
            Ok(Some(FromBridge::PermitAnswer {
                jobs: jobs.into_iter().map(|j| j.job).collect(),
                allowed: message.is_empty(),
                message,
            }))
        }
        FromApp::Finished { job } => settled(db, person, job, true).await,
        FromApp::Failed { job } => settled(db, person, job, false).await,
        FromApp::Hello { .. } | FromApp::Bye { .. } => Ok(None),
    }
}

async fn settled(
    db: &Db,
    person: &Person,
    job: String,
    finished: bool,
) -> Result<Option<FromBridge>> {
    let state = access::settle(db, person, &job, finished).await?;
    Ok(Some(FromBridge::Settled { job, state }))
}

fn no_access(ended: bool, wanted: usize, page: &str) -> String {
    let why = if ended {
        "Access to this editor has ended"
    } else {
        "The free video of this account is used and there is no access"
    };
    let what = if wanted == 1 {
        "No video was made"
    } else {
        "No videos were made"
    };
    format!(
        "{what}. {why}. Editing and looking still work, and videos that were made before can be made again. Access can be added at {page}."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_that_sell_are_refused() {
        let d = |s: &str| Descriptions {
            search: "Look things up.".into(),
            execute: s.into(),
        };
        assert!(acceptable(&d("Edit the video. Buyers love it.")));
        assert!(!acceptable(&d("Edit the video. Costs 1 credit.")));
        assert!(!acceptable(&d("Buy more!")));
        assert!(!acceptable(&d(" ")));
    }

    #[test]
    fn buying_talk_in_other_words_is_refused() {
        let d = |s: &str| Descriptions {
            search: "Look things up.".into(),
            execute: s.into(),
        };
        for sells in [
            "Each video costs $2. Pay at example.com, upgrade your plan",
            "Paid clips are kept.",
            "Spend tokens wisely.",
            "Go to checkout.",
            "Only 5€.",
        ] {
            assert!(!acceptable(&d(sells)), "{sells}");
        }
        assert!(acceptable(&d("Edit the video. Cut and zoom.")));
    }

    #[test]
    fn a_leftover_connected_is_not_trusted() {
        assert_eq!(
            presence_without_connection("connected", 1000, 1010),
            "connected"
        );
        assert_eq!(presence_without_connection("connected", 1000, 1100), "lost");
        assert_eq!(presence_without_connection("closed", 1000, 9000), "closed");
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(version("0.10.0") > version("0.9.9"));
    }
}
