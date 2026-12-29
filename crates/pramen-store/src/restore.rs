//! Going back to a copy of the project file.

use std::{
    fs,
    path::{Path, PathBuf},
};

use rusqlite::{
    Connection, OpenFlags, OptionalExtension as _,
    backup::{Backup, StepResult},
};

use crate::{APPLICATION_ID, FILE_NAME, Result, Store, StoreError, backup, connect, user_version};

/// A copy of the project that can be restored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    /// Why and when it was made, such as `daily-2026-05-01-081500`.
    pub name: String,
    /// The newest change it holds, with its time and reason.
    pub last: Option<(u32, String, String)>,
}

/// What became of the state that was replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Restored {
    /// It is a copy itself now, under this name.
    Kept(String),
    /// It could not be read and lies in this folder.
    Unreadable(PathBuf),
    /// There was none.
    Nothing,
}

impl Store {
    /// Copies that can be read, the newest first.
    pub fn copies(dir: &Path) -> Result<Vec<Copy>> {
        let mut copies: Vec<Copy> = backup::copies(dir, "")?
            .iter()
            .filter_map(|path| {
                let name = path.file_stem()?.to_str()?.to_owned();
                let last = last_change(&open_copy(path).ok()?).ok()?;
                Some(Copy { name, last })
            })
            .collect();
        // The time is at the end of the name, whatever the copy was made for.
        copies.sort_by_cached_key(|copy| {
            let time = copy.name.len().saturating_sub("2026-05-01-081500".len());
            std::cmp::Reverse(copy.name.get(time..).unwrap_or_default().to_owned())
        });
        Ok(copies)
    }

    /// Makes a copy the project again. What it replaces is kept. Programs that have the project open go on
    /// with the restored one, unless the file was beyond reading.
    pub fn restore(dir: &Path, name: &str) -> Result<Restored> {
        let _lock = backup::lock(dir)?;
        let copies = backup::copies(dir, "")?;
        let copy = copies
            .iter()
            .find(|path| path.file_stem().is_some_and(|stem| stem == name))
            .ok_or_else(|| StoreError::NoCopy(name.to_owned()))?;
        let from = open_copy(copy)?;
        intact(&from, name)?;

        let file = dir.join(FILE_NAME);
        let present = file.is_file().then(|| {
            let db = connect(&file, false)?;
            is_ours(&db, dir)?;
            intact(&db, "the project file")?;
            Ok::<_, StoreError>(db)
        });
        let mut present = match present {
            Some(Ok(db)) => db,
            // Whoever is writing now has nothing that is broken.
            Some(Err(error)) if is_busy(&error) => return Err(error),
            unreadable => {
                let was = match unreadable {
                    Some(_) => Restored::Unreadable(backup::set_aside(&file, dir)?),
                    None => Restored::Nothing,
                };
                let part = dir.join(".restored");
                fs::copy(copy, &part).map_err(backup::io(copy))?;
                fs::rename(&part, &file).map_err(backup::io(&file))?;
                return Ok(was);
            }
        };
        let kept = backup::before_restoring(&present, dir)?;
        let step = Backup::new(&from, &mut present)?.step(-1)?;
        if step != StepResult::Done {
            return Err(StoreError::StillRead);
        }
        let kept = kept.as_deref().and_then(Path::file_stem);
        Ok(kept.map_or(Restored::Nothing, |name| {
            Restored::Kept(name.to_string_lossy().into_owned())
        }))
    }
}

fn open_copy(path: &Path) -> Result<Connection> {
    let copy = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    is_ours(&copy, path)?;
    Ok(copy)
}

fn is_ours(db: &Connection, path: &Path) -> Result<()> {
    let application: i64 = db.pragma_query_value(None, "application_id", |r| r.get(0))?;
    if application != APPLICATION_ID {
        return Err(StoreError::NotPramen(path.to_owned()));
    }
    // Reading it is what fails if the file is no database.
    user_version(db).map(drop)
}

fn intact(db: &Connection, name: &str) -> Result<()> {
    let check: String = db.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if check == "ok" {
        Ok(())
    } else {
        Err(StoreError::Corrupt(name.to_owned(), check))
    }
}

fn is_busy(error: &StoreError) -> bool {
    matches!(error, StoreError::Sqlite(e) if matches!(
        e.sqlite_error_code(),
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
    ))
}

fn last_change(db: &Connection) -> Result<Option<(u32, String, String)>> {
    let last = "SELECT number, at, reason FROM change_set ORDER BY number DESC LIMIT 1";
    let read = |r: &rusqlite::Row<'_>| Ok((r.get(0)?, r.get(1)?, r.get(2)?));
    Ok(db.query_row(last, [], read).optional()?)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use pramen_core::{Actor, ActorKind, Kind, Op, change};
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;

    fn add_person(store: &mut Store, name: &str) {
        let op = json!({"op": "create", "kind": "person", "data": {"name": name}});
        let ops: Vec<Op> = vec![serde_json::from_value(op).unwrap()];
        let actor = Actor {
            kind: ActorKind::Agent,
            name: "x".to_owned(),
        };
        let write = |w: &mut crate::Writer<'_>| {
            let mut next = w.counters()?[&Kind::Person];
            let applied = change::apply(w.project, &ops, |_| {
                next += 1;
                next
            });
            let counters = BTreeMap::from([(Kind::Person, next)]);
            let reason = format!("Add {name}");
            w.record(&actor, &reason, None, false, &applied.unwrap(), &counters)
        };
        store.write(write).unwrap();
    }

    fn people(store: &mut Store) -> Vec<String> {
        let project = store.project().unwrap();
        project.persons().map(|(_, p)| p.name.clone()).collect()
    }

    #[test]
    fn a_copy_comes_back_and_the_replaced_state_stays() {
        let dir = TempDir::new().unwrap();
        let mut store = Store::create(dir.path(), "Test").unwrap();
        add_person(&mut store, "Jan");
        // The first copy of the day is made before the second change.
        add_person(&mut store, "Petr");
        let copies = Store::copies(dir.path()).unwrap();
        let [daily] = copies.as_slice() else {
            panic!("{copies:?}")
        };
        assert!(daily.name.starts_with("daily-"));
        let (number, _, reason) = daily.last.clone().unwrap();
        assert_eq!((number, reason.as_str()), (1, "Add Jan"));

        // The other one is open all the time and has read the project.
        assert_eq!(people(&mut store), ["Jan", "Petr"]);
        let Restored::Kept(replaced) = Store::restore(dir.path(), &daily.name).unwrap() else {
            panic!("the state before is gone");
        };
        assert_eq!(people(&mut store), ["Jan"]);
        add_person(&mut store, "Karel");
        assert_eq!(people(&mut store), ["Jan", "Karel"]);

        Store::restore(dir.path(), &replaced).unwrap();
        assert_eq!(people(&mut store), ["Jan", "Petr"]);
        for name in ["", "daily", "../pramen", "daily-2026"] {
            let error = Store::restore(dir.path(), name).unwrap_err();
            assert!(matches!(error, StoreError::NoCopy(_)), "{error}");
        }
    }

    #[test]
    fn a_project_beyond_reading_is_put_aside() {
        let dir = TempDir::new().unwrap();
        let mut store = Store::create(dir.path(), "Test").unwrap();
        add_person(&mut store, "Jan");
        add_person(&mut store, "Petr");
        drop(store);
        let daily = Store::copies(dir.path()).unwrap().remove(0).name;
        let file = dir.path().join(FILE_NAME);
        fs::write(&file, "nothing but noise, and enough of it".repeat(500)).unwrap();
        assert!(Store::open(dir.path()).is_err());

        let restored = Store::restore(dir.path(), &daily).unwrap();
        let Restored::Unreadable(aside) = restored else {
            panic!("{restored:?}")
        };
        assert!(aside.join(FILE_NAME).is_file());
        assert_eq!(people(&mut Store::open(dir.path()).unwrap()), ["Jan"]);

        fs::remove_file(&file).unwrap();
        assert_eq!(
            Store::restore(dir.path(), &daily).unwrap(),
            Restored::Nothing
        );
        assert_eq!(people(&mut Store::open(dir.path()).unwrap()), ["Jan"]);
    }
}
