//! One row per call: who, which tool, how long, how big, worked or not. Never words, pictures or secrets.
use std::time::Duration;

use anyhow::Result;

use crate::{Db, now, who::Person};

/// Written down before the work starts, so a crash leaves a trace. The number is also the job number.
pub async fn begin(db: &Db, person: &Person, tool: &'static str, bytes_in: usize) -> Result<i64> {
    let row = sqlx::query("INSERT INTO calls (person, tool, at, bytes_in) VALUES (?, ?, ?, ?)")
        .bind(&person.0)
        .bind(tool)
        .bind(now())
        .bind(bytes_in as i64)
        .execute(db)
        .await?;
    Ok(row.last_insert_rowid())
}

/// "outcome" is one of our own fixed words, so no text of the person can slip in.
pub async fn end(
    db: &Db,
    id: i64,
    took: Duration,
    bytes_out: usize,
    outcome: &'static str,
) -> Result<()> {
    sqlx::query("UPDATE calls SET ms = ?, bytes_out = ?, outcome = ? WHERE id = ?")
        .bind(took.as_millis() as i64)
        .bind(bytes_out as i64)
        .bind(outcome)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}
