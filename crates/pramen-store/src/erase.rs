//! Forgetting for good, for somebody who asks to be removed.

use std::{collections::BTreeSet, time::Duration};

use pramen_core::{Entity, Id, cite, name::FullNames};
use rusqlite::params;
use serde_json::Value;

use crate::{PATIENCE, Result, Store, StoreError, Writer, backup, now, upgrade, user_version};

/// What was cut out of the past.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cut {
    /// Change sets that lost changes or their reason.
    pub sets: BTreeSet<u32>,
    pub suggestions: usize,
    /// `(hash, extension)` of the files in those changes.
    pub files: BTreeSet<(String, String)>,
}

impl Writer<'_> {
    /// Everything the entity ever was.
    pub fn versions(&self, id: Id) -> Result<Vec<Entity>> {
        let bodies: Vec<[Option<String>; 2]> = self
            .tx
            .prepare_cached("SELECT before, after FROM change WHERE entity = ?1")?
            .query_map([id.to_string()], |r| Ok([r.get(0)?, r.get(1)?]))?
            .collect::<rusqlite::Result<_>>()?;
        let parse = |body: String| {
            Entity::parse(id.kind, &body)
                .map_err(|e| StoreError::Corrupt(id.to_string(), e.to_string()))
        };
        bodies.into_iter().flatten().flatten().map(parse).collect()
    }

    /// What was merged into the entity and is gone since.
    pub fn merged_into(&self, id: Id) -> Result<Vec<Id>> {
        self.tx
            .prepare_cached(
                "SELECT entity FROM change c WHERE merged_into = ?1 AND after IS NULL
                 AND set_number = (SELECT max(set_number) FROM change WHERE entity = c.entity)",
            )?
            .query_map([id.to_string()], |r| r.get::<_, String>(0))?
            .map(|entity| parse_id(&entity?))
            .collect()
    }

    /// Cuts entities, which must be deleted already, and whatever has one of `names` in it from history
    /// and suggestions. [`Store::finish_erasing`] has to follow.
    pub fn erase(&mut self, ids: &BTreeSet<Id>, names: &FullNames) -> Result<Cut> {
        let mut cut = Cut::default();
        self.cut_changes(ids, names, &mut cut)?;
        self.cut_reasons(names, &mut cut)?;
        self.cut_suggestions(ids, names, &mut cut)?;
        self.tx
            .execute("INSERT OR REPLACE INTO meta VALUES ('erasing', '')", [])?;
        Ok(cut)
    }

    fn cut_changes(&self, ids: &BTreeSet<Id>, names: &FullNames, cut: &mut Cut) -> Result<()> {
        let rows: Vec<(u32, u32, String, [Option<String>; 2])> = self
            .tx
            .prepare("SELECT set_number, position, entity, before, after FROM change")?
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, [r.get(3)?, r.get(4)?]))
            })?
            .collect::<rusqlite::Result<_>>()?;
        for (set, position, entity, bodies) in rows {
            let id = parse_id(&entity)?;
            let bodies: Vec<_> = bodies
                .iter()
                .flatten()
                .map(|text| Entity::parse(id.kind, text))
                .collect();
            let concerns = |body: &Result<Entity, serde_json::Error>| match body {
                Ok(e) => {
                    e.references().iter().any(|r| ids.contains(&r.id))
                        || names.is_in_json(&e.to_json())
                }
                // What cannot be read cannot be shown to be harmless.
                Err(_) => true,
            };
            if !ids.contains(&id) && !bodies.iter().any(concerns) {
                continue;
            }
            self.tx.execute(
                "DELETE FROM change WHERE set_number = ?1 AND position = ?2",
                [set, position],
            )?;
            // Without all its changes it can no longer be undone.
            self.tx.execute(
                "UPDATE change_set SET erased = 1, reason = '(erased)', reviewed_at = coalesce(reviewed_at, ?2) WHERE number = ?1",
                params![set, now()],
            )?;
            cut.sets.insert(set);
            for body in bodies.into_iter().flatten() {
                if let Entity::File(file) = body {
                    cut.files.insert((file.hash, file.extension));
                }
            }
        }
        Ok(())
    }

    fn cut_reasons(&self, names: &FullNames, cut: &mut Cut) -> Result<()> {
        for (number, reason) in self.texts("SELECT number, reason FROM change_set")? {
            if names.is_in(&reason) {
                self.tx.execute(
                    "UPDATE change_set SET reason = '(erased)' WHERE number = ?1",
                    [number],
                )?;
                cut.sets.insert(number);
            }
        }
        Ok(())
    }

    /// Suggestions are few and can be made again, so one that concerns the erased goes as a whole.
    fn cut_suggestions(&self, ids: &BTreeSet<Id>, names: &FullNames, cut: &mut Cut) -> Result<()> {
        let mut doomed = BTreeSet::new();
        for (number, reason) in self.texts("SELECT number, reason FROM suggestion")? {
            if names.is_in(&reason) {
                doomed.insert(number);
            }
        }
        for (number, ops) in self.texts("SELECT number, ops FROM suggestion")? {
            let harmless = serde_json::from_str::<Value>(&ops)
                .is_ok_and(|ops| !names.is_in_json(&ops) && !refers_to(&ops, ids));
            if !harmless {
                doomed.insert(number);
            }
        }
        for number in &doomed {
            self.tx
                .execute("DELETE FROM suggestion WHERE number = ?1", [number])?;
        }
        cut.suggestions = doomed.len();
        Ok(())
    }

    fn texts(&self, sql: &str) -> Result<Vec<(u32, String)>> {
        Ok(self
            .tx
            .prepare(sql)?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }
}

impl Store {
    /// Removes what [`Writer::erase`] cut from the unused parts of the file and from the backups, if that
    /// was not done yet.
    pub fn finish_erasing(&self) -> Result<()> {
        let waiting = "SELECT EXISTS (SELECT 1 FROM meta WHERE key = 'erasing')";
        let waiting: bool = self.db.query_row(waiting, [], |r| r.get(0))?;
        if !waiting || user_version(&self.db)? != upgrade::VERSION {
            return Ok(());
        }
        backup::start_over(&self.db, &self.dir)?;
        self.db.execute_batch("VACUUM")?;
        // Somebody who reads for seconds may read for hours.
        self.db.busy_timeout(Duration::from_secs(3))?;
        let busy = self
            .db
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0));
        self.db.busy_timeout(PATIENCE)?;
        let busy = busy?;
        if busy {
            return Err(StoreError::StillRead);
        }
        self.db
            .execute("DELETE FROM meta WHERE key = 'erasing'", [])?;
        Ok(())
    }
}

pub(crate) fn parse_id(text: &str) -> Result<Id> {
    text.parse()
        .map_err(|e: pramen_core::id::IdError| StoreError::Corrupt(text.to_owned(), e.to_string()))
}

/// Whether one of `ids` stands anywhere in the value, alone or as a citation.
fn refers_to(value: &Value, ids: &BTreeSet<Id>) -> bool {
    match value {
        Value::String(text) => {
            text.parse().is_ok_and(|id| ids.contains(&id))
                || cite::citations(text).iter().any(|(_, id)| ids.contains(id))
        }
        Value::Array(items) => items.iter().any(|v| refers_to(v, ids)),
        Value::Object(fields) => fields.values().any(|v| refers_to(v, ids)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, fs};

    use pramen_core::{Actor, ActorKind, change};
    use rusqlite::Connection;
    use serde_json::json;

    use super::*;
    use crate::FILE_NAME;

    #[test]
    fn an_erasure_disturbed_by_a_reader_is_finished_on_opening() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::create(dir.path(), "Novák").unwrap();
        let actor = Actor {
            kind: ActorKind::Human,
            name: "x".to_owned(),
        };
        for op in [
            json!({"op": "create", "kind": "person", "data": {"name": "Eva Secret"}}),
            json!({"op": "delete", "id": "P1"}),
        ] {
            let ops = [serde_json::from_value(op).unwrap()];
            store
                .write(|w| {
                    let applied = change::apply(w.project, &ops, |_| 1).unwrap();
                    w.record(&actor, "x", None, true, &applied, &BTreeMap::new())
                })
                .unwrap();
        }
        let path = dir.path().join(FILE_NAME);
        let secret_in = |path: &std::path::Path| {
            let bytes = fs::read(path).unwrap();
            bytes.windows(6).any(|w| w == b"Secret")
        };
        let reader = Connection::open(&path).unwrap();
        reader
            .execute_batch("BEGIN; SELECT count(*) FROM entity;")
            .unwrap();
        let ids = ["P1".parse().unwrap()].into();
        store
            .write(|w| w.erase(&ids, &FullNames::default()))
            .unwrap();
        assert!(matches!(store.finish_erasing(), Err(StoreError::StillRead)));
        let log = dir.path().join("pramen.db-wal");
        assert!(secret_in(&log));
        drop(reader);
        let _opened = Store::open(dir.path()).unwrap();
        assert!(!secret_in(&log) && !secret_in(&path));
    }
}
