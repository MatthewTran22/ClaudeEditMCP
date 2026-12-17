use std::path::Path;

use anyhow::{Context, Result, bail};
use bridge::{Settings, credits, listen, open_database, serve};

const HELP: &str = "bridge                                  start the bridge
bridge people                           everyone, with their credits
bridge add-credits <person> <number>    give credits to someone
bridge check                            see whether every ledger adds up
bridge calls                            the last 20 calls

Settings (environment): BRIDGE_PORT, BRIDGE_DATABASE, BRIDGE_ADDRESS, BRIDGE_CREDITS_PAGE, BRIDGE_OLDEST_APP, BRIDGE_ANSWER_SECONDS";

#[tokio::main]
async fn main() -> Result<()> {
    let port = setting("BRIDGE_PORT")
        .map_or(Ok(4360), |p| p.parse())
        .context("BRIDGE_PORT is not a port")?;
    let settings = settings(port)?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] => start(settings, port).await,
        ["people"] => people(&settings.database).await,
        ["add-credits", person, number] => {
            let number = number
                .parse()
                .context("the number of credits must be a whole number")?;
            let left = credits::add(
                &open_database(&settings.database).await?,
                person,
                number,
                "added by hand",
            )
            .await?;
            println!("Added {number}. {person} has {left} credits now.");
            Ok(())
        }
        ["check"] => check(&settings.database).await,
        ["calls"] => calls(&settings.database).await,
        _ => {
            println!("{HELP}");
            Ok(())
        }
    }
}

fn setting(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn settings(port: u16) -> Result<Settings> {
    let mut s = Settings {
        address: format!("http://127.0.0.1:{port}"),
        ..Default::default()
    };
    if let Some(v) = setting("BRIDGE_DATABASE") {
        s.database = v.into();
    }
    if let Some(v) = setting("BRIDGE_ADDRESS") {
        s.address = v.trim_end_matches('/').into();
    }
    if let Some(v) = setting("BRIDGE_CREDITS_PAGE") {
        s.credits_page = v;
    }
    if let Some(v) = setting("BRIDGE_OLDEST_APP") {
        s.oldest_app = v;
    }
    if let Some(v) = setting("BRIDGE_ANSWER_SECONDS") {
        let seconds = v.parse().context("BRIDGE_ANSWER_SECONDS is not a number")?;
        if !(1..=230).contains(&seconds) {
            bail!("BRIDGE_ANSWER_SECONDS must be 1 to 230, because Claude gives up after 240.");
        }
        s.answer_within = std::time::Duration::from_secs(seconds);
    }
    Ok(s)
}

async fn start(settings: Settings, port: u16) -> Result<()> {
    let listener = listen(port).await?;
    println!("Bridge open on {}", settings.address);
    tokio::select! {
        result = serve(settings, listener) => result,
        _ = tokio::signal::ctrl_c() => Ok(()),
    }
}

async fn ids(db: &bridge::Db) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar("SELECT id FROM people ORDER BY made_at")
        .fetch_all(db)
        .await?)
}

async fn people(database: &Path) -> Result<()> {
    let db = open_database(database).await?;
    for id in ids(&db).await? {
        let p = credits::pots(&db, &id).await?;
        let presence: String = sqlx::query_scalar("SELECT presence FROM people WHERE id = ?")
            .bind(&id)
            .fetch_one(&db)
            .await?;
        println!(
            "{id}  given {}, left {}, put aside {}, spent {}  ({presence})",
            p.given, p.free, p.held, p.spent
        );
    }
    Ok(())
}

async fn check(database: &Path) -> Result<()> {
    let db = open_database(database).await?;
    let ids = ids(&db).await?;
    for id in &ids {
        credits::pots(&db, id).await?;
    }
    println!("All {} ledgers add up.", ids.len());
    Ok(())
}

async fn calls(database: &Path) -> Result<()> {
    let db = open_database(database).await?;
    type Row = (
        i64,
        String,
        String,
        i64,
        Option<i64>,
        Option<i64>,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as("SELECT id, person, tool, bytes_in, bytes_out, ms, outcome FROM calls ORDER BY id DESC LIMIT 20").fetch_all(&db).await?;
    for (id, person, tool, bytes_in, bytes_out, ms, outcome) in rows.into_iter().rev() {
        println!(
            "{id}  {person}  {tool}  in {bytes_in}  out {}  {} ms  {}",
            bytes_out.unwrap_or(0),
            ms.unwrap_or(0),
            outcome.as_deref().unwrap_or("not finished")
        );
    }
    Ok(())
}
