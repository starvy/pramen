//! Older project files are brought to the present format when they are opened.
//!
//! A step is never changed once it was released. It must treat the bodies in `change` like those in
//! `entity`, otherwise older changes can no longer be undone, and those in suggestions; [`rewrite`] does all.

use pramen_core::{Id, Kind, Op};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use serde_json::{Map, Value};

use crate::{Result, StoreError, user_version};

pub type Step = fn(&Transaction<'_>) -> Result<()>;

/// `STEPS[0]` turns format 1 into format 2, and so on.
pub const STEPS: &[Step] = &[format_2];

/// The format this program writes, kept in `PRAGMA user_version`.
#[allow(clippy::cast_possible_wrap)] // a handful of steps
pub const VERSION: i64 = STEPS.len() as i64 + 1;

/// Runs the steps that are missing, all or none.
pub fn run(db: &mut Connection, steps: &[Step]) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Another process may have been faster, even one that knows more steps than this program.
    let done = usize::try_from(user_version(&tx)? - 1).unwrap_or(0);
    if done >= steps.len() {
        return Ok(());
    }
    let version = i64::try_from(steps.len() + 1).unwrap_or(i64::MAX);
    for step in steps.iter().skip(done) {
        step(&tx)?;
    }
    tx.pragma_update(None, "user_version", version)?;
    tx.commit()?;
    Ok(())
}

/// Programs can be let in over HTTP, readers can reserve pages, and history says into what an entity was merged. For merges made
/// before, it is told by the name, which the other one got as a variant.
fn format_2(tx: &Transaction<'_>) -> Result<()> {
    tx.execute_batch(
        "CREATE TABLE token (
             number  INTEGER PRIMARY KEY AUTOINCREMENT,
             name    TEXT NOT NULL,
             scope   TEXT NOT NULL,
             hash    TEXT NOT NULL UNIQUE,
             created TEXT NOT NULL,
             expires TEXT
         ) STRICT;
         CREATE TABLE reservation (
             about  TEXT    NOT NULL,
             scan   INTEGER NOT NULL,
             reader TEXT    NOT NULL,
             until  INTEGER NOT NULL,
             PRIMARY KEY (about, scan)
         ) STRICT, WITHOUT ROWID;
         ALTER TABLE change ADD COLUMN merged_into TEXT;
         UPDATE change SET merged_into = (
             SELECT other.entity FROM change other
             WHERE other.set_number = change.set_number
                 AND other.entity <> change.entity
                 AND substr(other.entity, 1, 1) = substr(change.entity, 1, 1)
                 AND other.before IS NOT NULL
                 AND (change.before ->> 'name' = other.after ->> 'name'
                     OR change.before ->> 'name' IN (SELECT value FROM json_each(other.after, '$.variants')))
         ) WHERE after IS NULL AND entity GLOB '[PG][0-9]*';",
    )?;
    Ok(())
}

/// Changes every body of a kind: now, in history and in suggestions. Those of suggestions have only the
/// fields to be set or added to.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "for the first upgrade that changes a body")
)]
pub fn rewrite(
    tx: &Transaction<'_>,
    kind: Kind,
    mut change: impl FnMut(&mut Map<String, Value>),
) -> Result<()> {
    let corrupt = |e: serde_json::Error| StoreError::Corrupt(kind.to_string(), e.to_string());
    let ids = format!("{}[0-9]*", kind.prefix());
    for (select, update, filter) in [
        (
            "SELECT number, 0, body FROM entity WHERE kind = ?1",
            "UPDATE entity SET body = ?3 WHERE number = ?1 AND kind = ?4",
            kind.as_str(),
        ),
        (
            "SELECT set_number, position, before FROM change WHERE entity GLOB ?1 AND before NOT NULL",
            "UPDATE change SET before = ?3 WHERE set_number = ?1 AND position = ?2 AND entity GLOB ?4",
            ids.as_str(),
        ),
        (
            "SELECT set_number, position, after FROM change WHERE entity GLOB ?1 AND after NOT NULL",
            "UPDATE change SET after = ?3 WHERE set_number = ?1 AND position = ?2 AND entity GLOB ?4",
            ids.as_str(),
        ),
    ] {
        let rows: Vec<(u32, u32, String)> = tx
            .prepare(select)?
            .query_map([filter], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut update = tx.prepare(update)?;
        for (number, position, text) in rows {
            let mut body = serde_json::from_str(&text).map_err(corrupt)?;
            change(&mut body);
            let text = Value::Object(body).to_string();
            update.execute(rusqlite::params![number, position, text, filter])?;
        }
    }

    let suggestions: Vec<(u32, String)> = tx
        .prepare("SELECT number, ops FROM suggestion")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (number, text) in suggestions {
        let mut ops: Vec<Op> = serde_json::from_str(&text).map_err(corrupt)?;
        for op in &mut ops {
            match op {
                Op::Create { kind: k, data, .. } if *k == kind => change(data),
                Op::Update { id, set, add, .. }
                    if id.parse().is_ok_and(|id: Id| id.kind == kind) =>
                {
                    change(set);
                    change(add);
                }
                _ => {}
            }
        }
        let text = serde_json::to_string(&ops).map_err(corrupt)?;
        tx.execute(
            "UPDATE suggestion SET ops = ?2 WHERE number = ?1",
            rusqlite::params![number, text],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use pramen_core::{Actor, ActorKind, change, change::SuggestionState};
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
            if let Some(note) = body.get_mut("note") {
                *note = note.as_str().unwrap().to_uppercase().into();
            }
        })
    }

    fn failing(tx: &Transaction<'_>) -> Result<()> {
        louder(tx)?;
        Err(StoreError::NoChange(9))
    }

    /// The steps of a program that knows more than this one.
    fn and(step: Step) -> Vec<Step> {
        [STEPS, &[step]].concat()
    }

    #[test]
    fn an_upgrade_changes_state_history_and_suggestions_and_leaves_a_backup() {
        let dir = project();
        let ops = json!([{"op": "update", "id": "P1", "set": {"note": "three"}}]);
        let ops: Vec<Op> = serde_json::from_value(ops).unwrap();
        let actor = Actor {
            kind: ActorKind::Agent,
            name: "x".to_owned(),
        };
        let mut store = Store::open(dir.path()).unwrap();
        store.write(|w| w.suggest(&actor, "x", &ops)).unwrap();
        // The upgraded file is newer than this program knows, so it is only looked at with SQL.
        let store = Store::open_with(dir.path(), &and(louder)).unwrap();
        let all = "SELECT group_concat(x) FROM (SELECT body ->> 'note' x FROM entity
                   UNION ALL SELECT after ->> 'note' FROM change UNION ALL SELECT before ->> 'note' FROM change)";
        let notes: String = store.db.query_row(all, [], |r| r.get(0)).unwrap();
        assert_eq!(notes, "TWO,ONE,TWO,ONE");
        let waiting = store.suggestions(SuggestionState::Waiting).unwrap();
        assert!(matches!(&waiting[0].ops[0], Op::Update { set, .. } if set["note"] == "THREE"));
        assert_eq!(backup::copies(dir.path(), "format-").unwrap().len(), 1);
    }

    /// One file for each format that a release has written, see `docs/releasing.md`.
    #[test]
    fn released_formats_stay_readable() {
        let formats = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/formats");
        let files: Vec<_> = std::fs::read_dir(formats).unwrap().collect();
        assert!(!files.is_empty());
        for file in files {
            let dir = tempfile::tempdir().unwrap();
            std::fs::copy(file.unwrap().path(), dir.path().join(crate::FILE_NAME)).unwrap();
            let mut store = Store::open(dir.path()).unwrap();
            let people: Vec<String> = {
                let project = store.project().unwrap();
                project.persons().map(|(_, p)| p.name.clone()).collect()
            };
            assert!(people.iter().any(|name| name == "Jan Novák"));
            assert!(!store.history(None, None, 9).unwrap().is_empty());
        }
    }

    #[test]
    fn a_failed_upgrade_changes_nothing() {
        let dir = project();
        Store::open_with(dir.path(), &and(failing)).unwrap_err();
        let mut store = Store::open(dir.path()).unwrap();
        let project = store.project().unwrap();
        assert_eq!(project.persons().next().unwrap().1.note, "two");
    }

    #[test]
    fn a_running_program_stops_when_the_file_was_upgraded() {
        let dir = project();
        let mut running = Store::open(dir.path()).unwrap();
        running.project().unwrap();
        Store::open_with(dir.path(), &and(louder)).unwrap();
        let found = VERSION + 1;
        assert!(matches!(running.project(), Err(StoreError::TooNew { found: f }) if f == found));
        let write = running.write(|w| w.set_root(None));
        assert!(matches!(write, Err(StoreError::TooNew { .. })));
        // It may have been about to upgrade the file itself.
        run(&mut running.db, STEPS).unwrap();
        assert_eq!(user_version(&running.db).unwrap(), found);
    }

    #[test]
    fn a_copy_of_the_wrong_format_is_not_kept() {
        let dir = project();
        let late = Store::open(dir.path()).unwrap();
        backup::before_upgrade(&late.db, dir.path(), VERSION - 1).unwrap();
        assert!(backup::copies(dir.path(), "format-").unwrap().is_empty());
    }

    #[test]
    fn format_1_had_no_tokens_and_did_not_say_into_what_an_entity_was_merged() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::create(dir.path(), "Novák").unwrap();
        let actor = Actor {
            kind: ActorKind::Human,
            name: "x".to_owned(),
        };
        let person = |name| json!({"op": "create", "kind": "person", "data": {"name": name}});
        for ops in [
            json!([person("Jan"), person("Johann"), person("Eva")]),
            json!([{"op": "merge", "id": "P2", "into": "P1"}, {"op": "update", "id": "P3", "set": {"note": "x"}}]),
        ] {
            let ops: Vec<Op> = serde_json::from_value(ops).unwrap();
            let mut last = 0;
            let next = |_| {
                last += 1;
                last
            };
            store
                .write(|w| {
                    let applied = change::apply(w.project, &ops, next).unwrap();
                    w.record(&actor, "x", None, true, &applied, &BTreeMap::new())
                })
                .unwrap();
        }
        let merged = |store: &mut Store| store.write(|w| w.merged_into("P1".parse().unwrap()));
        let expected = merged(&mut store).unwrap();
        assert_eq!(expected.len(), 1);
        let back = "ALTER TABLE change DROP COLUMN merged_into; DROP TABLE token; DROP TABLE reservation; PRAGMA user_version = 1;";
        store.db.execute_batch(back).unwrap();
        drop(store);
        let mut store = Store::open(dir.path()).unwrap();
        assert_eq!(merged(&mut store).unwrap(), expected);
        store.add_token("x", "read", "hash", None).unwrap();
    }
}
