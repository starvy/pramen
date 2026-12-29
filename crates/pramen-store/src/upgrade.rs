//! Older project files are brought to the present format when they are opened.
//!
//! A step is never changed once it was released. It must treat the bodies in `change` like those in
//! `entity`, otherwise older changes can no longer be undone; [`rewrite`] does both.

use rusqlite::{Connection, Transaction, TransactionBehavior};
use serde_json::{Map, Value};

use crate::{Result, StoreError, user_version};

pub type Step = fn(&Transaction<'_>) -> Result<()>;

/// `STEPS[0]` turns format 1 into format 2, and so on.
pub const STEPS: &[Step] = &[];

/// The format this program writes, kept in `PRAGMA user_version`.
#[allow(clippy::cast_possible_wrap)] // a handful of steps
pub const VERSION: i64 = STEPS.len() as i64 + 1;

/// Runs the steps that are missing, all or none.
pub fn run(db: &mut Connection, steps: &[Step]) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Another process may have been faster.
    let done = usize::try_from(user_version(&tx)? - 1).unwrap_or(0);
    let version = i64::try_from(steps.len() + 1).unwrap_or(i64::MAX);
    for step in steps.iter().skip(done) {
        step(&tx)?;
    }
    tx.pragma_update(None, "user_version", version)?;
    tx.commit()?;
    Ok(())
}

/// Changes every body of a kind, now and in history.
#[cfg_attr(not(test), expect(dead_code, reason = "for the first upgrade"))]
pub fn rewrite(
    tx: &Transaction<'_>,
    kind: pramen_core::Kind,
    mut change: impl FnMut(&mut Map<String, Value>),
) -> Result<()> {
    let ids = format!("{}[0-9]*", kind.prefix());
    for (select, update, filter) in [
        (
            "SELECT number, body FROM entity WHERE kind = ?1",
            "UPDATE entity SET body = ?2 WHERE kind = ?3 AND number = ?1",
            kind.as_str(),
        ),
        (
            "SELECT set_number * 1000000 + position, before FROM change WHERE entity GLOB ?1 AND before NOT NULL",
            "UPDATE change SET before = ?2 WHERE entity GLOB ?3 AND set_number * 1000000 + position = ?1",
            ids.as_str(),
        ),
        (
            "SELECT set_number * 1000000 + position, after FROM change WHERE entity GLOB ?1 AND after NOT NULL",
            "UPDATE change SET after = ?2 WHERE entity GLOB ?3 AND set_number * 1000000 + position = ?1",
            ids.as_str(),
        ),
    ] {
        let rows: Vec<(i64, String)> = tx
            .prepare(select)?
            .query_map([filter], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (row, text) in rows {
            let mut body: Map<String, Value> = serde_json::from_str(&text)
                .map_err(|e| StoreError::Corrupt(kind.to_string(), e.to_string()))?;
            change(&mut body);
            let text = Value::Object(body).to_string();
            tx.execute(update, rusqlite::params![row, text, filter])?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use pramen_core::{Actor, ActorKind, Kind, Op, change};
    use serde_json::json;

    use super::*;
    use crate::{Store, backup};

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::create(dir.path(), "Novák").unwrap();
        for note in ["one", "two"] {
            let ops: Vec<Op> = serde_json::from_value(if note == "one" {
                json!([{"op": "create", "kind": "person", "data": {"name": "Jan", "note": note}}])
            } else {
                json!([{"op": "update", "id": "P1", "set": {"note": note}}])
            })
            .unwrap();
            let actor = Actor {
                kind: ActorKind::Agent,
                name: "x".to_owned(),
            };
            store
                .write(|w| {
                    let applied = change::apply(w.project, &ops, |_| 1).unwrap();
                    let counters = BTreeMap::from([(Kind::Person, 1)]);
                    w.record(&actor, "x", None, false, &applied, &counters)
                })
                .unwrap();
        }
        dir
    }

    fn louder(tx: &Transaction<'_>) -> Result<()> {
        rewrite(tx, Kind::Person, |body| {
            let note = body["note"].as_str().unwrap().to_uppercase();
            body.insert("note".to_owned(), note.into());
        })
    }

    fn failing(tx: &Transaction<'_>) -> Result<()> {
        louder(tx)?;
        Err(StoreError::NoChange(9))
    }

    #[test]
    fn an_upgrade_changes_state_and_history_and_leaves_a_backup() {
        let dir = project();
        // The upgraded file is newer than this program knows, so it is only looked at with SQL.
        let store = Store::open_with(dir.path(), &[louder]).unwrap();
        let all = "SELECT group_concat(x) FROM (SELECT body ->> 'note' x FROM entity
                   UNION ALL SELECT after ->> 'note' FROM change UNION ALL SELECT before ->> 'note' FROM change)";
        let notes: String = store.db.query_row(all, [], |r| r.get(0)).unwrap();
        assert_eq!(notes, "TWO,ONE,TWO,ONE");
        assert_eq!(backup::copies(dir.path(), "format-1-").unwrap().len(), 1);
    }

    #[test]
    fn a_failed_upgrade_changes_nothing() {
        let dir = project();
        Store::open_with(dir.path(), &[failing]).unwrap_err();
        let mut store = Store::open(dir.path()).unwrap();
        let project = store.project().unwrap();
        assert_eq!(project.persons().next().unwrap().1.note, "two");
    }

    #[test]
    fn a_running_program_stops_when_the_file_was_upgraded() {
        let dir = project();
        let mut running = Store::open(dir.path()).unwrap();
        running.project().unwrap();
        Store::open_with(dir.path(), &[louder]).unwrap();
        assert!(matches!(
            running.project(),
            Err(StoreError::TooNew { found: 2 })
        ));
    }
}
