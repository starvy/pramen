//! Pages that somebody is reading and questions somebody works on, so that nobody else starts on them.

use jiff::Timestamp;
use pramen_core::Id;
use rusqlite::{Connection, params};

use crate::{Result, Store, Writer};

/// Long enough to read a page of old handwriting twice; a reader who is gone blocks nobody for longer.
const HOLD_SECONDS: i64 = 60 * 60;

/// A scan of a source, or with `scan` 0 an entry to be read again or a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reservation {
    pub about: Id,
    pub scan: u32,
    pub by: String,
}

/// Everything that is reserved now.
fn reservations(db: &Connection) -> Result<Vec<Reservation>> {
    db.prepare_cached(
        "SELECT about, scan, reader FROM reservation WHERE until > ?1 ORDER BY about, scan",
    )?
    .query_map([Timestamp::now().as_second()], |r| {
        Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, String>(2)?))
    })?
    .map(|row| {
        let (about, scan, by) = row?;
        let about = crate::erase::parse_id(&about)?;
        Ok(Reservation { about, scan, by })
    })
    .collect()
}

impl Store {
    pub fn reservations(&self) -> Result<Vec<Reservation>> {
        reservations(&self.db)
    }
}

impl Writer<'_> {
    pub fn reservations(&self) -> Result<Vec<Reservation>> {
        reservations(&self.tx)
    }

    pub fn reserve(&mut self, reservation: &Reservation) -> Result<()> {
        let now = Timestamp::now().as_second();
        self.tx
            .execute("DELETE FROM reservation WHERE until <= ?1", [now])?;
        self.tx
            .prepare_cached("INSERT OR REPLACE INTO reservation VALUES (?1, ?2, ?3, ?4)")?
            .execute(params![
                reservation.about.to_string(),
                reservation.scan,
                reservation.by,
                now + HOLD_SECONDS
            ])?;
        Ok(())
    }

    /// Lets go of the scans from `first` to `last`, because they were read.
    pub fn release(&mut self, about: Id, [first, last]: [u32; 2]) -> Result<()> {
        self.tx.execute(
            "DELETE FROM reservation WHERE about = ?1 AND scan BETWEEN ?2 AND ?3",
            params![about.to_string(), first, last],
        )?;
        Ok(())
    }
}
