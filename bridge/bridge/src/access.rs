//! Access. An account has access until a date, or it does not. Without access it may still export
//! `FREE_VIDEOS` different edits. Exporting an edit it has exported before is always free.
//! Only the bridge's own clock decides: nothing a computer sends is a time.
use anyhow::{Result, bail};
use protocol::{JobState, PermitJob};
use sqlx::SqliteConnection;

use crate::{Db, now, who::Person};

/// Different edits an account without access may export.
pub const FREE_VIDEOS: usize = 1;

#[derive(Debug, PartialEq)]
pub enum Permit {
    Allowed,
    /// No access, and the free videos are used. Nothing was allowed.
    NoAccess {
        ended: bool,
    },
    /// This job failed or ran out of time before. A new try needs a new job.
    Over,
    /// The job name belongs to another edit. Every video needs its own job.
    OtherEdit,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    /// Seconds since 1970, only when access has not run out yet
    pub until: Option<i64>,
    /// Access was there once and has run out
    pub ended: bool,
    pub free_left: i64,
}

async fn access_until(tx: &mut SqliteConnection, person: &str) -> Result<Option<i64>> {
    Ok(
        sqlx::query_scalar("SELECT access_until FROM people WHERE id = ?")
            .bind(person)
            .fetch_one(tx)
            .await?,
    )
}

/// Edits of this account that were made, or are being made. Failed and timed out ones do not count.
async fn edits_used(tx: &mut SqliteConnection, person: &str) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT edit FROM videos WHERE person = ? AND state IN ('held', 'finished')",
    )
    .bind(person)
    .fetch_all(tx)
    .await?)
}

pub async fn standing(db: &Db, person: &Person, free_videos: usize) -> Result<Standing> {
    let mut tx = db.acquire().await?;
    let until = access_until(&mut tx, &person.0).await?;
    let used = edits_used(&mut tx, &person.0).await?.len();
    Ok(Standing {
        until: until.filter(|&u| u > now()),
        ended: until.is_some_and(|u| u <= now()),
        free_left: free_videos.saturating_sub(used) as i64,
    })
}

/// For the command on the bridge machine: access for this many more days, counted from today or
/// from the end of the access that is still there. Returns when it ends.
pub async fn grant(db: &Db, person: &str, days: i64) -> Result<i64> {
    if !(1..=3660).contains(&days) {
        bail!("The number of days must be between 1 and 3660.");
    }
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    known(&mut tx, person).await?;
    let from = access_until(&mut tx, person)
        .await?
        .map_or(now(), |u| u.max(now()));
    let until = from + days * 86_400;
    set_until(&mut tx, person, Some(until)).await?;
    tx.commit().await?;
    Ok(until)
}

/// Access ends now.
pub async fn end(db: &Db, person: &str) -> Result<()> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    known(&mut tx, person).await?;
    set_until(&mut tx, person, Some(now())).await?;
    tx.commit().await?;
    Ok(())
}

async fn known(tx: &mut SqliteConnection, person: &str) -> Result<()> {
    let known: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM people WHERE id = ?")
        .bind(person)
        .fetch_one(tx)
        .await?;
    if known == 0 {
        bail!("There is no person {person}. \"bridge people\" shows everyone.");
    }
    Ok(())
}

async fn set_until(tx: &mut SqliteConnection, person: &str, until: Option<i64>) -> Result<()> {
    sqlx::query("UPDATE people SET access_until = ? WHERE id = ?")
        .bind(until)
        .bind(person)
        .execute(tx)
        .await?;
    Ok(())
}

async fn state_of(
    tx: &mut SqliteConnection,
    person: &str,
    job: &str,
) -> Result<Option<(JobState, String)>> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT state, edit FROM videos WHERE person = ? AND job = ?")
            .bind(person)
            .bind(job)
            .fetch_optional(tx)
            .await?;
    let Some((state, edit)) = row else {
        return Ok(None);
    };
    let state = match state.as_str() {
        "held" => JobState::Held,
        "finished" => JobState::Finished,
        "given_back" => JobState::GivenBack,
        "expired" => JobState::Expired,
        other => bail!("a video has the odd state {other}"),
    };
    Ok(Some((state, edit)))
}

async fn set_state(tx: &mut SqliteConnection, person: &str, job: &str, state: &str) -> Result<()> {
    sqlx::query("UPDATE videos SET state = ? WHERE person = ? AND job = ?")
        .bind(state)
        .bind(person)
        .bind(job)
        .execute(tx)
        .await?;
    Ok(())
}

/// Allow every video, or none of them: leaving early drops the transaction, which undoes it.
/// Asking again for the same jobs changes nothing.
pub async fn ask(
    db: &Db,
    person: &Person,
    jobs: &[PermitJob],
    free_videos: usize,
) -> Result<Permit> {
    // IMMEDIATE takes the write lock first, so two requests can never both use the last free video.
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let until = access_until(&mut tx, &person.0).await?;
    let has_access = until.is_some_and(|u| u > now());
    let mut known = edits_used(&mut tx, &person.0).await?;
    let used = known.len();
    let mut new_edits = 0;
    let mut fresh = Vec::new();
    for PermitJob { job, edit } in jobs {
        match state_of(&mut tx, &person.0, job).await? {
            Some((_, other)) if other != *edit => return Ok(Permit::OtherEdit),
            // A lost answer can be asked for again. A finished video may be made again: it is the same edit.
            Some((JobState::Held | JobState::Finished, _)) => continue,
            Some(_) => return Ok(Permit::Over),
            None => {}
        }
        if !known.contains(edit) {
            known.push(edit.clone());
            new_edits += 1;
        }
        fresh.push((job, edit));
    }
    if !has_access && new_edits > 0 && used + new_edits > free_videos {
        return Ok(Permit::NoAccess {
            ended: until.is_some(),
        });
    }
    for (job, edit) in fresh {
        sqlx::query(
            "INSERT INTO videos (person, job, edit, state, made_at) VALUES (?, ?, ?, 'held', ?)",
        )
        .bind(&person.0)
        .bind(job)
        .bind(edit)
        .bind(now())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Permit::Allowed)
}

/// The end of a job. Hearing the same news again changes nothing.
pub async fn settle(db: &Db, person: &Person, job: &str, finished: bool) -> Result<JobState> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let id = &person.0;
    match (state_of(&mut tx, id, job).await?.map(|s| s.0), finished) {
        (Some(JobState::Held), true) => set_state(&mut tx, id, job, "finished").await?,
        (Some(JobState::Held), false) => set_state(&mut tx, id, job, "given_back").await?,
        // The computer was away for long, but the video did get finished, so it exists and counts.
        (Some(JobState::Expired), true) => set_state(&mut tx, id, job, "finished").await?,
        _ => {}
    }
    let after = state_of(&mut tx, id, job).await?.map(|s| s.0);
    tx.commit().await?;
    Ok(after.unwrap_or(JobState::Unknown))
}

/// Stop waiting for every video that was allowed before this time.
pub async fn expire(db: &Db, before: i64) -> Result<u64> {
    let done =
        sqlx::query("UPDATE videos SET state = 'expired' WHERE state = 'held' AND made_at < ?")
            .bind(before)
            .execute(db)
            .await?;
    Ok(done.rows_affected())
}

/// Moves a database that still has credits over to access, without losing any person. Videos that
/// were paid for or are still going count as exported; credits that were left over are gone.
pub async fn migrate(db: &Db) -> Result<()> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let columns: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info('people')")
        .fetch_all(&mut *tx)
        .await?;
    if !columns.iter().any(|c| c == "access_until") {
        sqlx::query("ALTER TABLE people ADD COLUMN access_until INTEGER")
            .execute(&mut *tx)
            .await?;
    }
    let old: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE name = 'permits'")
        .fetch_one(&mut *tx)
        .await?;
    if old > 0 {
        // An old job has no edit that is known, so its own name stands for it.
        sqlx::query("INSERT OR IGNORE INTO videos (person, job, edit, state, made_at) SELECT person, job, job, CASE state WHEN 'charged' THEN 'finished' ELSE state END, made_at FROM permits")
            .execute(&mut *tx)
            .await?;
        sqlx::query("DROP TABLE permits").execute(&mut *tx).await?;
        sqlx::query("DROP TABLE IF EXISTS ledger")
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::who;

    async fn start(name: &str) -> (Db, Person) {
        let path = std::env::temp_dir().join(format!(
            "edbridge/test-{name}-{:x}.db",
            rand::random::<u64>()
        ));
        let db = crate::open_database(&path).await.unwrap();
        let person = Person(who::new_person(&db).await.unwrap().id);
        (db, person)
    }

    fn job(job: &str, edit: &str) -> PermitJob {
        PermitJob {
            job: job.into(),
            edit: edit.into(),
        }
    }

    async fn give_access(db: &Db, p: &Person, until: i64) {
        sqlx::query("UPDATE people SET access_until = ? WHERE id = ?")
            .bind(until)
            .bind(&p.0)
            .execute(db)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn one_free_video_then_no_access() {
        let (db, p) = start("free").await;
        assert_eq!(
            ask(&db, &p, &[job("a", "x")], 1).await.unwrap(),
            Permit::Allowed
        );
        assert_eq!(
            ask(&db, &p, &[job("b", "y")], 1).await.unwrap(),
            Permit::NoAccess { ended: false }
        );
        // The same edit under a new job is the same video.
        assert_eq!(
            ask(&db, &p, &[job("c", "x")], 1).await.unwrap(),
            Permit::Allowed
        );
        assert_eq!(
            settle(&db, &p, "a", true).await.unwrap(),
            JobState::Finished
        );
        assert_eq!(
            ask(&db, &p, &[job("d", "x")], 1).await.unwrap(),
            Permit::Allowed
        );
        assert_eq!(standing(&db, &p, 1).await.unwrap().free_left, 0);
    }

    #[tokio::test]
    async fn a_failed_video_does_not_use_the_free_one() {
        let (db, p) = start("failed").await;
        ask(&db, &p, &[job("a", "x")], 1).await.unwrap();
        assert_eq!(
            settle(&db, &p, "a", false).await.unwrap(),
            JobState::GivenBack
        );
        assert_eq!(
            ask(&db, &p, &[job("a", "x")], 1).await.unwrap(),
            Permit::Over
        );
        assert_eq!(
            ask(&db, &p, &[job("b", "y")], 1).await.unwrap(),
            Permit::Allowed
        );
    }

    #[tokio::test]
    async fn access_decides_and_the_end_date_is_the_bridges_own() {
        let (db, p) = start("until").await;
        let day = 86_400;
        give_access(&db, &p, now() + day).await;
        let many: Vec<_> = (0..5)
            .map(|i| job(&format!("j{i}"), &format!("e{i}")))
            .collect();
        assert_eq!(ask(&db, &p, &many, 1).await.unwrap(), Permit::Allowed);
        let s = standing(&db, &p, 1).await.unwrap();
        assert!(s.until.is_some() && !s.ended);
        // The date passes: new edits are refused, edits that were made stay free.
        give_access(&db, &p, now() - 1).await;
        assert_eq!(
            ask(&db, &p, &[job("n", "new")], 1).await.unwrap(),
            Permit::NoAccess { ended: true }
        );
        assert_eq!(
            ask(&db, &p, &[job("m", "e1")], 1).await.unwrap(),
            Permit::Allowed
        );
        assert!(standing(&db, &p, 1).await.unwrap().ended);
    }

    #[tokio::test]
    async fn all_videos_of_a_script_are_allowed_or_none() {
        let (db, p) = start("all").await;
        assert_eq!(
            ask(&db, &p, &[job("a", "x"), job("b", "y")], 1)
                .await
                .unwrap(),
            Permit::NoAccess { ended: false }
        );
        // Nothing was written down, so the free video is still there.
        assert_eq!(standing(&db, &p, 1).await.unwrap().free_left, 1);
        // Two jobs of one edit need one free video.
        assert_eq!(
            ask(&db, &p, &[job("a", "x"), job("b", "x")], 1)
                .await
                .unwrap(),
            Permit::Allowed
        );
    }

    #[tokio::test]
    async fn asking_twice_changes_nothing_and_a_job_stays_with_its_edit() {
        let (db, p) = start("twice").await;
        for _ in 0..3 {
            assert_eq!(
                ask(&db, &p, &[job("a", "x")], 1).await.unwrap(),
                Permit::Allowed
            );
        }
        // Using the job of a finished video for another edit is no way to a second video.
        settle(&db, &p, "a", true).await.unwrap();
        for _ in 0..3 {
            assert_eq!(
                settle(&db, &p, "a", true).await.unwrap(),
                JobState::Finished
            );
        }
        assert_eq!(
            ask(&db, &p, &[job("a", "y")], 1).await.unwrap(),
            Permit::OtherEdit
        );
        assert_eq!(
            settle(&db, &p, "a", false).await.unwrap(),
            JobState::Finished
        );
        assert_eq!(
            settle(&db, &p, "unknown", true).await.unwrap(),
            JobState::Unknown
        );
    }

    #[tokio::test]
    async fn a_late_finish_still_counts() {
        let (db, p) = start("late").await;
        ask(&db, &p, &[job("a", "x")], 1).await.unwrap();
        assert_eq!(expire(&db, now() + 1).await.unwrap(), 1);
        assert_eq!(standing(&db, &p, 1).await.unwrap().free_left, 1);
        assert_eq!(
            settle(&db, &p, "a", true).await.unwrap(),
            JobState::Finished
        );
        assert_eq!(standing(&db, &p, 1).await.unwrap().free_left, 0);
    }

    #[tokio::test]
    async fn many_at_once_never_allow_more_than_the_free_videos() {
        let (db, p) = start("many").await;
        let tries = (0..20).map(|i| {
            let (db, p) = (db.clone(), p.clone());
            tokio::spawn(async move {
                let one = job(&format!("job {i}"), &format!("edit {}", i / 4));
                ask(&db, &p, &[one], 2).await.unwrap() == Permit::Allowed
            })
        });
        let mut allowed = 0;
        for t in tries.collect::<Vec<_>>() {
            allowed += t.await.unwrap() as usize;
        }
        // Five edits asked for four times each: only two edits get in, with all four jobs of each.
        assert_eq!(allowed, 8);
        assert_eq!(
            edits_used(&mut db.acquire().await.unwrap(), &p.0)
                .await
                .unwrap()
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn the_command_adds_days_and_ends_access() {
        let (db, p) = start("grant").await;
        let first = grant(&db, &p.0, 30).await.unwrap();
        let second = grant(&db, &p.0, 30).await.unwrap();
        assert_eq!(second - first, 30 * 86_400);
        end(&db, &p.0).await.unwrap();
        assert!(standing(&db, &p, 1).await.unwrap().ended);
        assert!(grant(&db, "nobody", 1).await.is_err());
        assert!(grant(&db, &p.0, 0).await.is_err());
        assert!(grant(&db, &p.0, 100_000).await.is_err());
    }

    #[tokio::test]
    async fn an_old_database_moves_over_with_its_people() {
        let path =
            std::env::temp_dir().join(format!("edbridge/old-{:x}.db", rand::random::<u64>()));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true);
        let old = sqlx::SqlitePool::connect_with(options).await.unwrap();
        sqlx::raw_sql(
            "CREATE TABLE people (id TEXT PRIMARY KEY, made_at INTEGER NOT NULL, helper_hash TEXT NOT NULL UNIQUE, link_hash TEXT NOT NULL UNIQUE, search_text TEXT, execute_text TEXT, presence TEXT NOT NULL DEFAULT 'never', presence_at INTEGER NOT NULL DEFAULT 0) STRICT;
             CREATE TABLE permits (person TEXT NOT NULL, job TEXT NOT NULL, state TEXT NOT NULL, made_at INTEGER NOT NULL, PRIMARY KEY (person, job)) STRICT;
             CREATE TABLE ledger (id INTEGER PRIMARY KEY, at INTEGER NOT NULL, person TEXT NOT NULL, amount INTEGER NOT NULL, from_pot TEXT NOT NULL, to_pot TEXT NOT NULL, job TEXT, note TEXT NOT NULL) STRICT;
             CREATE TABLE calls (id INTEGER PRIMARY KEY AUTOINCREMENT, person TEXT NOT NULL, tool TEXT NOT NULL, at INTEGER NOT NULL, bytes_in INTEGER NOT NULL, bytes_out INTEGER, ms INTEGER, outcome TEXT) STRICT;
             INSERT INTO people (id, made_at, helper_hash, link_hash) VALUES ('p_1', 5, 'h', 'l');
             INSERT INTO permits VALUES ('p_1', 'paid', 'charged', 5), ('p_1', 'back', 'given_back', 6);
             INSERT INTO ledger (at, person, amount, from_pot, to_pot, note) VALUES (5, 'p_1', 3, 'outside', 'free', 'x');",
        )
        .execute(&old)
        .await
        .unwrap();
        old.close().await;
        let db = crate::open_database(&path).await.unwrap();
        // Opening it again must not change anything.
        drop(db);
        let db = crate::open_database(&path).await.unwrap();
        let p = Person("p_1".into());
        // The video that was paid for counts, the one that failed does not.
        assert_eq!(standing(&db, &p, 1).await.unwrap().free_left, 0);
        assert_eq!(
            ask(&db, &p, &[job("paid", "paid")], 1).await.unwrap(),
            Permit::Allowed
        );
        assert!(grant(&db, "p_1", 1).await.is_ok());
    }
}
