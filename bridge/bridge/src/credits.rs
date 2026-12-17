//! Credits. One credit is one finished video. Every change is a move between two pots in the ledger.
use anyhow::{Result, bail};
use protocol::JobState;
use sqlx::SqliteConnection;

use crate::{Db, now, who::Person};

pub const FREE_AT_START: i64 = 3;

#[derive(Debug, PartialEq)]
pub enum Permit {
    Allowed {
        left: i64,
    },
    /// Not enough credits. Nothing was put aside.
    TooFew {
        left: i64,
    },
    /// This job failed or ran out of time before. A new try needs a new job.
    Over {
        left: i64,
    },
    /// This job was finished and paid for already. A permit is for a new video, so it needs a new job.
    Paid {
        left: i64,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pots {
    pub given: i64,
    pub free: i64,
    pub held: i64,
    pub spent: i64,
}

async fn pot(tx: &mut SqliteConnection, person: &str, pot: &str) -> Result<i64> {
    let sql = "SELECT COALESCE(SUM(CASE WHEN to_pot = ?1 THEN amount ELSE 0 END) - SUM(CASE WHEN from_pot = ?1 THEN amount ELSE 0 END), 0) FROM ledger WHERE person = ?2";
    Ok(sqlx::query_scalar(sql)
        .bind(pot)
        .bind(person)
        .fetch_one(tx)
        .await?)
}

async fn move_credits(
    tx: &mut SqliteConnection,
    person: &str,
    amount: i64,
    from: &str,
    to: &str,
    job: Option<&str>,
    note: &str,
) -> Result<()> {
    sqlx::query("INSERT INTO ledger (at, person, amount, from_pot, to_pot, job, note) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(now())
        .bind(person)
        .bind(amount)
        .bind(from)
        .bind(to)
        .bind(job)
        .bind(note)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn give(tx: &mut SqliteConnection, person: &str, amount: i64, note: &str) -> Result<()> {
    move_credits(tx, person, amount, "outside", "free", None, note).await
}

/// For the command on the bridge machine. Returns what the person can use now.
pub async fn add(db: &Db, person: &str, amount: i64, note: &str) -> Result<i64> {
    if !(1..=100_000).contains(&amount) {
        bail!("The number of credits must be between 1 and 100000.");
    }
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let known: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM people WHERE id = ?")
        .bind(person)
        .fetch_one(&mut *tx)
        .await?;
    if known == 0 {
        bail!("There is no person {person}. \"bridge people\" shows everyone.");
    }
    give(&mut tx, person, amount, note).await?;
    let left = pot(&mut tx, person, "free").await?;
    tx.commit().await?;
    Ok(left)
}

pub async fn left(db: &Db, person: &Person) -> Result<i64> {
    pot(&mut *db.acquire().await?, &person.0, "free").await
}

async fn state_of(tx: &mut SqliteConnection, person: &str, job: &str) -> Result<JobState> {
    let state: Option<String> =
        sqlx::query_scalar("SELECT state FROM permits WHERE person = ? AND job = ?")
            .bind(person)
            .bind(job)
            .fetch_optional(tx)
            .await?;
    Ok(match state.as_deref() {
        None => JobState::Unknown,
        Some("held") => JobState::Held,
        Some("charged") => JobState::Charged,
        Some("given_back") => JobState::GivenBack,
        Some("expired") => JobState::Expired,
        Some(other) => bail!("a permit has the odd state {other}"),
    })
}

async fn set_state(tx: &mut SqliteConnection, person: &str, job: &str, state: &str) -> Result<()> {
    sqlx::query("UPDATE permits SET state = ? WHERE person = ? AND job = ?")
        .bind(state)
        .bind(person)
        .bind(job)
        .execute(tx)
        .await?;
    Ok(())
}

/// Put one credit aside for every job, or for none of them: leaving early
/// drops the transaction, which undoes it. Asking again for the same jobs changes nothing.
pub async fn hold(db: &Db, person: &Person, jobs: &[String]) -> Result<Permit> {
    // IMMEDIATE takes the write lock first, so two requests can never both use the last credit.
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let before = pot(&mut tx, &person.0, "free").await?;
    let mut left = before;
    for job in jobs {
        match state_of(&mut tx, &person.0, job).await? {
            // Asking again for a held job changes nothing, so a lost answer can be asked for again.
            JobState::Held => continue,
            // A paid job must not be a permit again, or one charge could cover many videos.
            JobState::Charged => return Ok(Permit::Paid { left: before }),
            JobState::GivenBack | JobState::Expired => return Ok(Permit::Over { left: before }),
            JobState::Unknown => {}
        }
        if left < 1 {
            return Ok(Permit::TooFew { left: before });
        }
        sqlx::query("INSERT INTO permits (person, job, state, made_at) VALUES (?, ?, 'held', ?)")
            .bind(&person.0)
            .bind(job)
            .bind(now())
            .execute(&mut *tx)
            .await?;
        move_credits(&mut tx, &person.0, 1, "free", "held", Some(job), "permit").await?;
        left -= 1;
    }
    tx.commit().await?;
    Ok(Permit::Allowed { left })
}

/// The end of a job: a charge when the video was finished, the credit back when it was not.
/// Hearing the same news again changes nothing.
pub async fn settle(
    db: &Db,
    person: &Person,
    job: &str,
    finished: bool,
) -> Result<(JobState, i64)> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let id = &person.0;
    match (state_of(&mut tx, id, job).await?, finished) {
        (JobState::Held, true) => {
            move_credits(&mut tx, id, 1, "held", "spent", Some(job), "finished").await?;
            set_state(&mut tx, id, job, "charged").await?;
        }
        (JobState::Held, false) => {
            move_credits(&mut tx, id, 1, "held", "free", Some(job), "failed").await?;
            set_state(&mut tx, id, job, "given_back").await?;
        }
        // The computer was away for long, but the video did get finished. Charged if a credit is left, else it was free.
        (JobState::Expired, true) if pot(&mut tx, id, "free").await? > 0 => {
            move_credits(&mut tx, id, 1, "free", "spent", Some(job), "finished late").await?;
            set_state(&mut tx, id, job, "charged").await?;
        }
        _ => {}
    }
    let after = (
        state_of(&mut tx, id, job).await?,
        pot(&mut tx, id, "free").await?,
    );
    tx.commit().await?;
    Ok(after)
}

/// Give back every credit that was put aside before this time.
pub async fn expire(db: &Db, before: i64) -> Result<usize> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let old: Vec<(String, String)> =
        sqlx::query_as("SELECT person, job FROM permits WHERE state = 'held' AND made_at < ?")
            .bind(before)
            .fetch_all(&mut *tx)
            .await?;
    for (person, job) in &old {
        move_credits(&mut tx, person, 1, "held", "free", Some(job), "timed out").await?;
        set_state(&mut tx, person, job, "expired").await?;
    }
    tx.commit().await?;
    Ok(old.len())
}

pub async fn pots(db: &Db, person: &str) -> Result<Pots> {
    let mut tx = db.begin().await?;
    let pots = Pots {
        given: -pot(&mut tx, person, "outside").await?,
        free: pot(&mut tx, person, "free").await?,
        held: pot(&mut tx, person, "held").await?,
        spent: pot(&mut tx, person, "spent").await?,
    };
    let count = "SELECT COUNT(*) FROM permits WHERE person = ? AND state = ?";
    let held: i64 = sqlx::query_scalar(count)
        .bind(person)
        .bind("held")
        .fetch_one(&mut *tx)
        .await?;
    let charged: i64 = sqlx::query_scalar(count)
        .bind(person)
        .bind("charged")
        .fetch_one(&mut *tx)
        .await?;
    if pots.given != pots.free + pots.held + pots.spent
        || pots.free < 0
        || held != pots.held
        || charged != pots.spent
    {
        bail!(
            "the ledger of {person} does not add up: {pots:?}, but {held} permits are held and {charged} are charged"
        );
    }
    Ok(pots)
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

    fn jobs(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[tokio::test]
    async fn a_job_is_charged_once_however_often_it_is_reported() {
        let (db, p) = start("once").await;
        for _ in 0..3 {
            assert_eq!(
                hold(&db, &p, &jobs(&["a"])).await.unwrap(),
                Permit::Allowed { left: 2 }
            );
        }
        for _ in 0..3 {
            assert_eq!(
                settle(&db, &p, "a", true).await.unwrap(),
                (JobState::Charged, 2)
            );
        }
        // Calling it failed afterwards changes nothing, and a paid job is no permit for another video.
        assert_eq!(
            hold(&db, &p, &jobs(&["a"])).await.unwrap(),
            Permit::Paid { left: 2 }
        );
        assert_eq!(
            hold(&db, &p, &jobs(&["b", "a"])).await.unwrap(),
            Permit::Paid { left: 2 }
        );
        assert_eq!(
            settle(&db, &p, "a", false).await.unwrap(),
            (JobState::Charged, 2)
        );
        assert_eq!(
            pots(&db, &p.0).await.unwrap(),
            Pots {
                given: 3,
                free: 2,
                held: 0,
                spent: 1
            }
        );
    }

    #[tokio::test]
    async fn failed_and_late_jobs_give_the_credit_back() {
        let (db, p) = start("back").await;
        hold(&db, &p, &jobs(&["a", "b"])).await.unwrap();
        assert_eq!(
            settle(&db, &p, "a", false).await.unwrap(),
            (JobState::GivenBack, 2)
        );
        assert_eq!(
            hold(&db, &p, &jobs(&["a"])).await.unwrap(),
            Permit::Over { left: 2 }
        );
        assert_eq!(expire(&db, now() + 1).await.unwrap(), 1);
        assert_eq!(pots(&db, &p.0).await.unwrap().free, 3);
        // The video turned out to be finished after all.
        assert_eq!(
            settle(&db, &p, "b", true).await.unwrap(),
            (JobState::Charged, 2)
        );
        assert_eq!(
            settle(&db, &p, "b", true).await.unwrap(),
            (JobState::Charged, 2)
        );
        assert_eq!(
            settle(&db, &p, "never heard of", true).await.unwrap(),
            (JobState::Unknown, 2)
        );
        pots(&db, &p.0).await.unwrap();
    }

    #[tokio::test]
    async fn all_videos_of_a_script_get_a_credit_or_none_do() {
        let (db, p) = start("all").await;
        assert_eq!(
            hold(&db, &p, &jobs(&["a", "b", "c", "d"])).await.unwrap(),
            Permit::TooFew { left: 3 }
        );
        assert_eq!(
            pots(&db, &p.0).await.unwrap(),
            Pots {
                given: 3,
                free: 3,
                held: 0,
                spent: 0
            }
        );
        assert_eq!(add(&db, &p.0, 1, "test").await.unwrap(), 4);
        assert_eq!(
            hold(&db, &p, &jobs(&["a", "b", "c", "d"])).await.unwrap(),
            Permit::Allowed { left: 0 }
        );
        assert!(add(&db, "nobody", 1, "test").await.is_err());
        assert!(add(&db, &p.0, -1, "test").await.is_err());
    }

    #[tokio::test]
    async fn many_at_once_never_use_more_than_there_is() {
        let (db, p) = start("many").await;
        let tries = (0..20).map(|i| {
            let (db, p) = (db.clone(), p.clone());
            tokio::spawn(async move {
                let job = format!("job {}", i / 2); // every job is asked for twice
                let allowed = matches!(
                    hold(&db, &p, std::slice::from_ref(&job)).await.unwrap(),
                    Permit::Allowed { .. }
                );
                if allowed {
                    settle(&db, &p, &job, i % 4 < 2).await.unwrap();
                }
            })
        });
        for t in tries.collect::<Vec<_>>() {
            t.await.unwrap();
        }
        let pots = pots(&db, &p.0).await.unwrap();
        assert_eq!((pots.given, pots.held), (3, 0));
        assert!(pots.spent <= 3);
    }
}
