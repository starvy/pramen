//! Tokens with which programs identify themselves.

use jiff::Timestamp;
use rusqlite::{OptionalExtension as _, Row, params};
use serde::Serialize;

use crate::{Result, Store, StoreError, now};

/// What is known about a token. The secret itself is not kept anywhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Token {
    pub number: u32,
    /// The program, as it appears in the history.
    pub name: String,
    pub scope: String,
    /// RFC 3339, UTC.
    pub created: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires: Option<String>,
}

const COLUMNS: &str = "number, name, scope, created, expires";

fn token(row: &Row<'_>) -> rusqlite::Result<Token> {
    Ok(Token {
        number: row.get(0)?,
        name: row.get(1)?,
        scope: row.get(2)?,
        created: row.get(3)?,
        expires: row.get(4)?,
    })
}

impl Store {
    pub fn add_token(
        &mut self,
        name: &str,
        scope: &str,
        hash: &str,
        days: Option<u16>,
    ) -> Result<Token> {
        let expires = days.and_then(|days| {
            let end = Timestamp::now().as_second() + i64::from(days) * 24 * 60 * 60;
            Some(Timestamp::from_second(end).ok()?.to_string())
        });
        Ok(self.db.query_row(
            &format!(
                "INSERT INTO token (name, scope, hash, created, expires) VALUES (?1, ?2, ?3, ?4, ?5)
                 RETURNING {COLUMNS}"
            ),
            params![name, scope, hash, now(), expires],
            token,
        )?)
    }

    pub fn tokens(&self) -> Result<Vec<Token>> {
        Ok(self
            .db
            .prepare(&format!("SELECT {COLUMNS} FROM token ORDER BY number"))?
            .query_map([], token)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// The token with this hash, unless it has expired.
    pub fn token(&self, hash: &str) -> Result<Option<Token>> {
        let found = self
            .db
            .prepare_cached(&format!("SELECT {COLUMNS} FROM token WHERE hash = ?1"))?
            .query_row([hash], token)
            .optional()?;
        // A date that cannot be read lets nobody in.
        let valid = |t: &Token| {
            t.expires.as_ref().is_none_or(|at| {
                at.parse::<Timestamp>()
                    .is_ok_and(|at| at > Timestamp::now())
            })
        };
        Ok(found.filter(valid))
    }

    pub fn remove_token(&mut self, number: u32) -> Result<()> {
        match self
            .db
            .execute("DELETE FROM token WHERE number = ?1", [number])?
        {
            0 => Err(StoreError::NoToken(number)),
            _ => Ok(()),
        }
    }
}
