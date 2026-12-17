//! The bridge between Claude and the editor on a person's computer.
pub mod access;
pub mod calls;
pub mod claude;
pub mod computers;
pub mod who;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use protocol::{NewLink, NewPerson, NewSecret};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

pub type Db = sqlx::SqlitePool;

#[derive(Clone, Debug)]
pub struct Settings {
    pub database: PathBuf,
    /// How people reach the bridge. Personal links start with it.
    pub address: String,
    /// Where access can be had
    pub access_page: String,
    /// Different edits an account without access may export
    pub free_videos: usize,
    /// Computers of one account that may be connected at the same time
    pub max_computers: usize,
    /// Older apps are asked to update
    pub oldest_app: String,
    /// Claude gives up after 240 seconds, so every answer comes well before that.
    pub answer_within: Duration,
    /// Work that takes longer than this is given up.
    pub longest_call: Duration,
    pub heartbeat: Duration,
    /// A computer that is silent for this long is gone.
    pub silence: Duration,
    /// A video that is allowed but never reported on stops counting after this long.
    pub longest_hold: Duration,
    /// How often old holds and old results are cleared
    pub sweep: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            database: "data/bridge.db".into(),
            address: "http://127.0.0.1:4360".into(),
            access_page: "https://example.com/access".into(),
            free_videos: access::FREE_VIDEOS,
            max_computers: computers::MAX_COMPUTERS,
            oldest_app: "0.1.0".into(),
            answer_within: Duration::from_secs(220),
            longest_call: Duration::from_secs(30 * 60),
            heartbeat: Duration::from_secs(20),
            silence: Duration::from_secs(50),
            longest_hold: Duration::from_secs(60 * 60),
            sweep: Duration::from_secs(30),
        }
    }
}

/// Everything the parts of the bridge share.
pub struct Bridge {
    pub settings: Settings,
    pub db: Db,
    pub computers: computers::Computers,
    pub jobs: claude::Jobs,
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_secs() as i64)
}

pub async fn open_database(path: &std::path::Path) -> Result<Db> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        // What was allowed must survive a power cut, so every write waits for the disk.
        .synchronous(SqliteSynchronous::Full)
        .busy_timeout(Duration::from_secs(10));
    let db = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await
        .context("could not open the database")?;
    sqlx::raw_sql(include_str!("schema.sql"))
        .execute(&db)
        .await?;
    access::migrate(&db).await?;
    Ok(db)
}

/// Runs until the program stops.
pub async fn serve(settings: Settings, listener: tokio::net::TcpListener) -> Result<()> {
    let db = open_database(&settings.database).await?;
    // No computer is connected to a bridge that has just started. A crash would have left "connected" behind.
    sqlx::query("UPDATE people SET presence = 'lost' WHERE presence = 'connected'")
        .execute(&db)
        .await?;
    let bridge = Arc::new(Bridge {
        settings,
        db,
        computers: Default::default(),
        jobs: Default::default(),
    });
    let sweeper = tokio::spawn(sweep(bridge.clone()));
    let app = Router::new()
        .route("/people", post(new_person))
        .route("/people/link", post(new_link))
        .route("/people/secret", post(new_secret))
        .route("/app", get(computers::connect))
        .with_state(bridge.clone())
        .merge(claude::routes(bridge));
    let result = axum::serve(listener, app).await;
    sweeper.abort();
    Ok(result?)
}

/// Only this computer can reach the bridge for now.
pub async fn listen(port: u16) -> Result<tokio::net::TcpListener> {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    tokio::net::TcpListener::bind(address)
        .await
        .with_context(|| format!("could not listen on {address}"))
}

async fn sweep(bridge: Arc<Bridge>) {
    loop {
        if let Err(e) = access::expire(
            &bridge.db,
            now() - bridge.settings.longest_hold.as_secs() as i64,
        )
        .await
        {
            eprintln!("Could not clear old videos: {e}");
        }
        bridge.jobs.forget_old();
        tokio::time::sleep(bridge.settings.sweep).await;
    }
}

type Reply<T> = Result<Json<T>, (StatusCode, &'static str)>;

fn broken(e: anyhow::Error) -> (StatusCode, &'static str) {
    eprintln!("Error: {e:#}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "The bridge had a problem. Try again.",
    )
}

fn personal_link(bridge: &Bridge, secret: &str) -> String {
    format!("{}/c/{secret}/mcp", bridge.settings.address)
}

async fn new_person(State(bridge): State<Arc<Bridge>>) -> Reply<NewPerson> {
    let new = who::new_person(&bridge.db).await.map_err(broken)?;
    Ok(Json(NewPerson {
        link: personal_link(&bridge, &new.link_secret),
        person: new.id,
        helper_secret: new.helper_secret,
    }))
}

async fn new_link(State(bridge): State<Arc<Bridge>>, headers: HeaderMap) -> Reply<NewLink> {
    let person = who::from_app(&bridge.db, &headers).await?;
    let secret = who::replace_link(&bridge.db, &person)
        .await
        .map_err(broken)?;
    Ok(Json(NewLink {
        link: personal_link(&bridge, &secret),
    }))
}

async fn new_secret(State(bridge): State<Arc<Bridge>>, headers: HeaderMap) -> Reply<NewSecret> {
    let person = who::from_app(&bridge.db, &headers).await?;
    let helper_secret = who::replace_helper_secret(&bridge.db, &person)
        .await
        .map_err(broken)?;
    // Whoever is connected with the old secret may be the reason it was replaced.
    bridge.computers.close_all(&person);
    Ok(Json(NewSecret { helper_secret }))
}
