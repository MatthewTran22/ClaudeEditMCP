use std::path::Path;

use anyhow::{Context, Result, bail};
use bridge::{Settings, access, listen, open_database, serve};

const HELP: &str = "bridge                                  start the bridge
bridge people                           everyone, with their access
bridge give-access <person> <days>      access for that many more days
bridge end-access <person>              access ends now
bridge calls                            the last 20 calls

Settings (environment): BRIDGE_PORT, BRIDGE_DATABASE, BRIDGE_ADDRESS, BRIDGE_ACCESS_PAGE, BRIDGE_FREE_VIDEOS, BRIDGE_MAX_COMPUTERS, BRIDGE_OLDEST_APP, BRIDGE_ANSWER_SECONDS";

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
        ["people"] => people(&settings.database, settings.free_videos).await,
        ["give-access", person, days] => {
            let days = days
                .parse()
                .context("the number of days must be a whole number")?;
            let until =
                access::grant(&open_database(&settings.database).await?, person, days).await?;
            println!("{person} has access until {}.", date(until));
            Ok(())
        }
        ["end-access", person] => {
            access::end(&open_database(&settings.database).await?, person).await?;
            println!("{person} has no access any more.");
            Ok(())
        }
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
    if let Some(v) = setting("BRIDGE_ACCESS_PAGE") {
        s.access_page = v;
    }
    if let Some(v) = setting("BRIDGE_FREE_VIDEOS") {
        s.free_videos = v.parse().context("BRIDGE_FREE_VIDEOS is not a number")?;
    }
    if let Some(v) = setting("BRIDGE_MAX_COMPUTERS") {
        s.max_computers = v
            .parse()
            .ok()
            .filter(|n| *n >= 1)
            .context("BRIDGE_MAX_COMPUTERS must be 1 or more")?;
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

/// The day, as year-month-day in UTC.
fn date(seconds: i64) -> String {
    // Days since 1970 to a calendar day (Howard Hinnant's civil_from_days).
    let z = seconds.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year}-{month:02}-{day:02}")
}

async fn people(database: &Path, free_videos: usize) -> Result<()> {
    let db = open_database(database).await?;
    for id in ids(&db).await? {
        let person = bridge::who::Person(id.clone());
        let s = access::standing(&db, &person, free_videos).await?;
        let presence: String = sqlx::query_scalar("SELECT presence FROM people WHERE id = ?")
            .bind(&id)
            .fetch_one(&db)
            .await?;
        let access = match (s.until, s.ended) {
            (Some(until), _) => format!("access until {}", date(until)),
            (None, true) => "access ended".to_string(),
            (None, false) => "no access".to_string(),
        };
        println!("{id}  {access}, {} free left  ({presence})", s.free_left);
    }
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

#[cfg(test)]
mod tests {
    use super::date;

    #[test]
    fn days_are_written_as_dates() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(1_782_000_000), "2026-06-21");
        assert_eq!(date(951_782_400), "2000-02-29");
    }
}
