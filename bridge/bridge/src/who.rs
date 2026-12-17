//! Who is who. REAL SIGN-IN (OAuth) TAKES OVER HERE, and nowhere else:
//! `from_claude` and `from_app` are the only two ways a request becomes a person.
//! With OAuth they look at a token instead of a secret, and the rest of the bridge stays the same.
use anyhow::Result;
use axum::http::{HeaderMap, StatusCode, header};
use sha2::{Digest, Sha256};

use crate::{Db, credits, now};

/// Safe to write in logs. It opens nothing.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Person(pub String);

pub struct NewPerson {
    pub id: String,
    pub helper_secret: String,
    pub link_secret: String,
}

/// 32 random bytes as text. Too many to guess.
fn secret() -> String {
    hex(&rand::random::<[u8; 32]>())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A plain fast hash is enough here. Slow ones are for passwords, which people can guess.
fn hash(secret: &str) -> String {
    hex(&Sha256::digest(secret.as_bytes()))
}

pub async fn new_person(db: &Db) -> Result<NewPerson> {
    let new = NewPerson {
        id: format!("p_{}", hex(&rand::random::<[u8; 8]>())),
        helper_secret: secret(),
        link_secret: secret(),
    };
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query("INSERT INTO people (id, made_at, helper_hash, link_hash) VALUES (?, ?, ?, ?)")
        .bind(&new.id)
        .bind(now())
        .bind(hash(&new.helper_secret))
        .bind(hash(&new.link_secret))
        .execute(&mut *tx)
        .await?;
    credits::give(
        &mut tx,
        &new.id,
        credits::FREE_AT_START,
        "free at the start",
    )
    .await?;
    tx.commit().await?;
    Ok(new)
}

/// The person a personal link belongs to.
pub async fn from_claude(db: &Db, link_secret: &str) -> Result<Option<Person>> {
    let id = sqlx::query_scalar("SELECT id FROM people WHERE link_hash = ?")
        .bind(hash(link_secret))
        .fetch_optional(db)
        .await?;
    Ok(id.map(Person))
}

/// The person whose app this is. It sends "Authorization: Bearer <helper secret>".
pub async fn from_app(db: &Db, headers: &HeaderMap) -> Result<Person, (StatusCode, &'static str)> {
    let secret = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    let Some(secret) = secret else {
        return Err((
            StatusCode::UNAUTHORIZED,
            "This needs the secret of the app.",
        ));
    };
    let id = sqlx::query_scalar("SELECT id FROM people WHERE helper_hash = ?")
        .bind(hash(secret))
        .fetch_optional(db)
        .await;
    match id {
        Ok(Some(id)) => Ok(Person(id)),
        Ok(None) => Err((
            StatusCode::UNAUTHORIZED,
            "This secret does not work any more.",
        )),
        Err(e) => {
            eprintln!("Error: {e}");
            Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "The bridge had a problem. Try again.",
            ))
        }
    }
}

/// The old link stops working at once.
pub async fn replace_link(db: &Db, person: &Person) -> Result<String> {
    let new = secret();
    sqlx::query("UPDATE people SET link_hash = ? WHERE id = ?")
        .bind(hash(&new))
        .bind(&person.0)
        .execute(db)
        .await?;
    Ok(new)
}

pub async fn replace_helper_secret(db: &Db, person: &Person) -> Result<String> {
    let new = secret();
    sqlx::query("UPDATE people SET helper_hash = ? WHERE id = ?")
        .bind(hash(&new))
        .bind(&person.0)
        .execute(db)
        .await?;
    Ok(new)
}
