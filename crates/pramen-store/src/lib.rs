//! `SQLite` storage: one file per project, every change kept.
//!
//! This is the only crate that knows SQL. Reading gives a [`Project`]; writing goes through
//! [`Store::write`], which holds the write lock from reading the project to committing the change, so
//! several agents and the web UI can work on one project at the same time. The project stays in memory
//! between calls and is only read again after somebody else changed the file.

mod backup;
mod erase;
mod reservation;
mod restore;
mod token;
mod upgrade;

pub use erase::Cut;
pub use reservation::Reservation;
pub use restore::{Copy, Restored};
pub use token::Token;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::Duration,
};

use jiff::Timestamp;
use pramen_core::{
    Actor, ActorKind, Change, ChangeSet, Entity, Id, Kind, Op, Project,
    change::{Applied, Suggestion, SuggestionState},
    project::Stored,
};
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Row, Transaction, TransactionBehavior, params,
};

const FILE_NAME: &str = "pramen.db";
/// "pram" in ASCII; tells our files from other `SQLite` databases.
const APPLICATION_ID: i64 = 0x7072_616d;
/// How long to wait for others. Several agents on a slow disk may keep each other waiting for a while, and
/// waiting is better than failing.
const PATIENCE: Duration = Duration::from_mins(1);

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("no project in {}; create one with `pramen init`", .0.display())]
    NoProject(PathBuf),
    #[error("{} already has a project", .0.display())]
    Exists(PathBuf),
    #[error("{} is not a pramen project", .0.display())]
    NotPramen(PathBuf),
    #[error(
        "the project was written by a newer pramen (format {found}, this one knows {}); update pramen, and restart it if it is running",
        upgrade::VERSION
    )]
    TooNew { found: i64 },
    #[error("{0} is stored in a form this version cannot read: {1}")]
    Corrupt(String, String),
    #[error("change #{0} does not exist")]
    NoChange(u32),
    #[error("part of change #{0} was erased for good, so it cannot be undone")]
    Erased(u32),
    #[error("there is no suggestion {0} waiting")]
    NoSuggestion(u32),
    #[error("there is no copy `{0}`; `pramen restore` lists them")]
    NoCopy(String),
    #[error("another program is reading the project")]
    StillRead,
    #[error("there is no token {0}")]
    NoToken(u32),
    #[error("database: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

type Result<T, E = StoreError> = std::result::Result<T, E>;

#[derive(Debug)]
pub struct Store {
    db: Connection,
    dir: PathBuf,
    /// The project and the `data_version` it was read at.
    loaded: Option<(i64, Project)>,
}

impl Store {
    /// Creates a project in `dir`, which may exist but must not contain one yet.
    pub fn create(dir: &Path, title: &str) -> Result<Self> {
        private_folder(dir)?;
        let path = dir.join(FILE_NAME);
        #[cfg(unix)]
        let is_new = !path.exists();
        let mut db = connect(&path, true)?;
        // The folder may have been there and be open to others. SQLite gives its other files the same rights.
        #[cfg(unix)]
        if is_new {
            let ours = std::os::unix::fs::PermissionsExt::from_mode(0o600);
            std::fs::set_permissions(&path, ours).map_err(backup::io(&path))?;
        }
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if user_version(&tx)? != 0 {
            return Err(StoreError::Exists(dir.to_owned()));
        }
        tx.execute_batch(include_str!("schema.sql"))?;
        tx.pragma_update(None, "application_id", APPLICATION_ID)?;
        tx.pragma_update(None, "user_version", upgrade::VERSION)?;
        tx.execute("INSERT INTO meta VALUES ('title', ?1)", [title])?;
        tx.commit()?;
        Ok(Self {
            db,
            dir: dir.to_owned(),
            loaded: None,
        })
    }

    /// Opens a project and brings an older one to the present format, after a backup.
    pub fn open(dir: &Path) -> Result<Self> {
        Self::open_with(dir, upgrade::STEPS)
    }

    fn open_with(dir: &Path, steps: &[upgrade::Step]) -> Result<Self> {
        let path = dir.join(FILE_NAME);
        if !path.is_file() {
            return Err(StoreError::NoProject(dir.to_owned()));
        }
        let mut db = connect(&path, false)?;
        let application: i64 = db.pragma_query_value(None, "application_id", |r| r.get(0))?;
        if application != APPLICATION_ID {
            return Err(StoreError::NotPramen(dir.to_owned()));
        }
        let found = user_version(&db)?;
        if usize::try_from(found).is_ok_and(|found| found <= steps.len()) {
            backup::before_upgrade(&db, dir, found)?;
            upgrade::run(&mut db, steps)?;
        }
        let store = Self {
            db,
            dir: dir.to_owned(),
            loaded: None,
        };
        // If this fails again, the project can still be used and the next one to open it tries again.
        let _ = store.finish_erasing();
        Ok(store)
    }

    /// Folder of the project.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn project(&mut self) -> Result<&Project> {
        let tx = self.db.transaction()?;
        Ok(refresh(&tx, &mut self.loaded)?)
    }

    /// Runs `edit` with the project locked for writing. Nothing is stored unless it returns `Ok` and
    /// called [`Writer::record`]; it must leave [`Writer::project`] as it is in the file.
    pub fn write<T, E: From<StoreError>>(
        &mut self,
        edit: impl FnOnce(&mut Writer<'_>) -> Result<T, E>,
    ) -> Result<T, E> {
        backup::daily(&self.db, &self.dir)?;
        let result = write_locked(&mut self.db, &mut self.loaded, edit);
        if result.is_err() {
            self.loaded = None;
        }
        result
    }

    /// Suggestions in one state, the oldest first.
    pub fn suggestions(&self, state: SuggestionState) -> Result<Vec<Suggestion>> {
        self.db
            .prepare_cached("SELECT number, at, actor_kind, actor_name, reason, ops, state FROM suggestion WHERE state = ?1 ORDER BY number")?
            .query_map([state.as_str()], suggestion)?
            .map(|row| row?)
            .collect()
    }

    /// The newest change sets first; `about` limits them to those touching one entity, `before` to those
    /// with a lower number.
    pub fn history(
        &self,
        about: Option<Id>,
        before: Option<u32>,
        limit: u32,
    ) -> Result<Vec<ChangeSet>> {
        let mut statement = self.db.prepare_cached(
            "SELECT number, at, actor_kind, actor_name, reason, undoes, reviewed_at FROM change_set
             WHERE (?1 IS NULL OR number IN (SELECT set_number FROM change WHERE entity = ?1))
               AND (?3 IS NULL OR number < ?3)
             ORDER BY number DESC LIMIT ?2",
        )?;
        let mut sets = statement
            .query_map(
                params![about.map(|id| id.to_string()), limit, before],
                change_set,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for set in &mut sets {
            set.changes = changes(&self.db, set.number)?;
        }
        Ok(sets)
    }

    pub fn change_set(&self, number: u32) -> Result<ChangeSet> {
        one_set(&self.db, number)
    }

    /// How many change sets by agents and imports nobody has reviewed yet.
    pub fn unreviewed(&self) -> Result<u32> {
        Ok(self.db.query_row(
            "SELECT count(*) FROM change_set WHERE reviewed_at IS NULL",
            [],
            |r| r.get(0),
        )?)
    }

    /// Changes whenever another connection or process commits to the file. Cheap enough to poll.
    pub fn data_version(&self) -> Result<i64> {
        Ok(self
            .db
            .pragma_query_value(None, "data_version", |r| r.get(0))?)
    }

    /// Number of the newest change set, 0 if there is none.
    pub fn last_change(&self) -> Result<u32> {
        Ok(self
            .db
            .query_row("SELECT coalesce(max(number), 0) FROM change_set", [], |r| {
                r.get(0)
            })?)
    }
}

/// An open write transaction.
#[derive(Debug)]
pub struct Writer<'a> {
    tx: Transaction<'a>,
    pub project: &'a mut Project,
}

impl Writer<'_> {
    /// Keeps a batch for a person to decide about.
    pub fn suggest(&mut self, actor: &Actor, reason: &str, ops: &[Op]) -> Result<u32> {
        let ops = serde_json::to_string(ops).expect("operations are plain data");
        Ok(self.tx.query_row(
            "INSERT INTO suggestion (at, actor_kind, actor_name, reason, ops, state)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) RETURNING number",
            params![
                now(),
                actor.kind.as_str(),
                actor.name,
                reason,
                ops,
                SuggestionState::Waiting.as_str()
            ],
            |r| r.get(0),
        )?)
    }

    /// Marks a waiting suggestion as accepted or declined and returns it.
    pub fn decide(&mut self, number: u32, state: SuggestionState) -> Result<Suggestion> {
        self.tx
            .query_row(
                "UPDATE suggestion SET state = ?2 WHERE number = ?1 AND state = 'waiting'
                 RETURNING number, at, actor_kind, actor_name, reason, ops, state",
                params![number, state.as_str()],
                suggestion,
            )
            .optional()?
            .ok_or(StoreError::NoSuggestion(number))?
    }

    /// Last number handed out per kind.
    pub fn counters(&self) -> Result<BTreeMap<Kind, u32>> {
        let mut counters = BTreeMap::new();
        for kind in Kind::ALL {
            let last = self
                .tx
                .query_row(
                    "SELECT last FROM counter WHERE kind = ?1",
                    [kind.as_str()],
                    |r| r.get(0),
                )
                .optional()?;
            counters.insert(kind, last.unwrap_or(0));
        }
        Ok(counters)
    }

    /// A change set with all it changed, for undoing it.
    pub fn change_set(&self, number: u32) -> Result<ChangeSet> {
        let erased = "SELECT count(*) FROM change_set WHERE number = ?1 AND erased";
        if self.tx.query_row(erased, [number], |r| r.get(0))? {
            return Err(StoreError::Erased(number));
        }
        one_set(&self.tx, number)
    }

    pub fn mark_reviewed(&mut self, number: u32) -> Result<()> {
        let updated = self.tx.execute(
            "UPDATE change_set SET reviewed_at = coalesce(reviewed_at, ?2) WHERE number = ?1",
            params![number, now()],
        )?;
        if updated == 0 {
            return Err(StoreError::NoChange(number));
        }
        Ok(())
    }

    /// The newest change set that touched an entity, 0 if there is none.
    pub fn last_change_of(&self, id: Id) -> Result<u32> {
        Ok(self.tx.query_row(
            "SELECT coalesce(max(set_number), 0) FROM change WHERE entity = ?1",
            [id.to_string()],
            |r| r.get(0),
        )?)
    }

    pub fn set_title(&mut self, title: &str, by: ActorKind) -> Result<()> {
        let set = "INSERT INTO meta VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value";
        self.tx.execute(set, ["title", title])?;
        self.tx.execute(set, ["title_by", by.as_str()])?;
        title.clone_into(&mut self.project.title);
        Ok(())
    }

    /// Whether an agent chose the title.
    pub fn title_is_by_agent(&self) -> Result<bool> {
        let by = "SELECT count(*) FROM meta WHERE key = 'title_by' AND value = ?1";
        let agent = [ActorKind::Agent.as_str()];
        Ok(self.tx.query_row(by, agent, |r| r.get(0))?)
    }

    /// Sets the person the research starts from.
    pub fn set_root(&mut self, root: Option<Id>) -> Result<()> {
        match root {
            Some(root) => self.tx.execute(
                "INSERT INTO meta VALUES ('root', ?1) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                [root.to_string()],
            )?,
            None => self.tx.execute("DELETE FROM meta WHERE key = 'root'", [])?,
        };
        self.project.root = root;
        Ok(())
    }

    /// Stores what was applied to [`Self::project`] as one change set and returns its number.
    /// `by_person` protects the changed fields from agents.
    pub fn record(
        &mut self,
        actor: &Actor,
        reason: &str,
        undoes: Option<u32>,
        by_person: bool,
        applied: &Applied,
        counters: &BTreeMap<Kind, u32>,
    ) -> Result<u32> {
        let at = now();
        let reviewed = (by_person || actor.kind == ActorKind::Human).then_some(&at);
        let number: u32 = self.tx.query_row(
            "INSERT INTO change_set (at, actor_kind, actor_name, reason, undoes, reviewed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) RETURNING number",
            params![
                at,
                actor.kind.as_str(),
                actor.name,
                reason,
                undoes,
                reviewed
            ],
            |r| r.get(0),
        )?;
        if let (Some(undone), Some(at)) = (undoes, reviewed) {
            // Whoever took it back has looked at it.
            self.tx.execute(
                "UPDATE change_set SET reviewed_at = coalesce(reviewed_at, ?2) WHERE number = ?1",
                params![undone, at],
            )?;
        }
        applied.settle(self.project, number, by_person);
        for (position, change) in (0_u32..).zip(&applied.changes) {
            let text = |v: &Option<serde_json::Value>| v.as_ref().map(ToString::to_string);
            let after = text(&change.after);
            self.tx
                .prepare_cached("INSERT INTO change VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?
                .execute(params![
                    number,
                    position,
                    change.id.to_string(),
                    text(&change.before),
                    after,
                    change.merged_into.map(|id| id.to_string())
                ])?;
            let kind = change.id.kind.as_str();
            match self.project.stored(change.id) {
                Some(stored) => {
                    let fixed = serde_json::to_string(&stored.fixed).expect("a list of names");
                    self.tx
                        .prepare_cached("INSERT OR REPLACE INTO entity (kind, number, rev, changed, fixed, body) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?
                        .execute(params![kind, change.id.number, stored.rev, number, fixed, after])?;
                }
                None => {
                    self.tx.execute(
                        "DELETE FROM entity WHERE kind = ?1 AND number = ?2",
                        params![kind, change.id.number],
                    )?;
                }
            }
        }
        for (kind, last) in counters {
            self.tx.execute(
                "INSERT INTO counter VALUES (?1, ?2)
                 ON CONFLICT DO UPDATE SET last = max(last, excluded.last)",
                params![kind.as_str(), last],
            )?;
        }
        Ok(number)
    }
}

/// What a family knows about its living members is not for other users of the computer.
fn private_folder(dir: &Path) -> Result<()> {
    let mut folder = std::fs::DirBuilder::new();
    folder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    folder.create(dir).map_err(backup::io(dir))
}

fn connect(path: &Path, create: bool) -> Result<Connection> {
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let db = Connection::open_with_flags(path, flags)?;
    db.busy_timeout(PATIENCE)?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    // A change that was reported as stored must survive a power cut, or its ids would be given out again.
    db.pragma_update(None, "synchronous", "FULL")?;
    db.pragma_update(None, "foreign_keys", true)?;
    Ok(db)
}

fn user_version(db: &Connection) -> Result<i64> {
    Ok(db.pragma_query_value(None, "user_version", |r| r.get(0))?)
}

fn now() -> String {
    Timestamp::now()
        .round(jiff::Unit::Second)
        .unwrap_or_else(|_| Timestamp::now())
        .to_string()
}

fn write_locked<T, E: From<StoreError>>(
    db: &mut Connection,
    loaded: &mut Option<(i64, Project)>,
    edit: impl FnOnce(&mut Writer<'_>) -> Result<T, E>,
) -> Result<T, E> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(StoreError::from)?;
    let project = refresh(&tx, loaded)?;
    let mut writer = Writer { tx, project };
    let value = edit(&mut writer)?;
    writer.tx.commit().map_err(StoreError::from)?;
    Ok(value)
}

/// The project as the transaction sees it, read again only if another connection changed the file.
fn refresh<'a>(
    tx: &Transaction<'_>,
    loaded: &'a mut Option<(i64, Project)>,
) -> Result<&'a mut Project> {
    // Read first: this starts the snapshot. It also stops a program that kept running while another one
    // upgraded the file.
    let found = user_version(tx)?;
    if found > upgrade::VERSION {
        return Err(StoreError::TooNew { found });
    }
    let version: i64 = tx.pragma_query_value(None, "data_version", |r| r.get(0))?;
    if loaded.as_ref().is_none_or(|(seen, _)| *seen != version) {
        *loaded = Some((version, load(tx)?));
    }
    Ok(&mut loaded.as_mut().expect("just loaded").1)
}

fn load(db: &Connection) -> Result<Project> {
    let meta = |key: &str| -> Result<Option<String>> {
        Ok(db
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    };
    let mut project = Project::new(
        meta("title")?.unwrap_or_default(),
        meta("root")?.and_then(|id| id.parse().ok()),
    );
    let mut statement =
        db.prepare_cached("SELECT kind, number, rev, changed, fixed, body FROM entity")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let (name, number): (String, u32) = (row.get(0)?, row.get(1)?);
        let corrupt = |why: String| StoreError::Corrupt(format!("{name} {number}"), why);
        let kind = Kind::ALL
            .into_iter()
            .find(|k| k.as_str() == name)
            .ok_or_else(|| corrupt("unknown kind".to_owned()))?;
        let body = row
            .get_ref(5)?
            .as_str()
            .map_err(|e| corrupt(e.to_string()))?;
        let entity = Entity::parse(kind, body).map_err(|e| corrupt(e.to_string()))?;
        let fixed = row
            .get_ref(4)?
            .as_str()
            .map_err(|e| corrupt(e.to_string()))?;
        let fixed: BTreeSet<String> =
            serde_json::from_str(fixed).map_err(|e| corrupt(e.to_string()))?;
        let stored = Stored {
            entity,
            rev: row.get(2)?,
            changed: row.get(3)?,
            fixed,
        };
        project.put(Id::new(kind, number), Some(stored));
    }
    Ok(project)
}

/// From the columns `actor_kind` and `actor_name`, the third and fourth.
fn actor(row: &Row<'_>) -> rusqlite::Result<Actor> {
    let kind: String = row.get(2)?;
    let kind = [ActorKind::Human, ActorKind::Import]
        .into_iter()
        .find(|k| k.as_str() == kind);
    Ok(Actor {
        kind: kind.unwrap_or(ActorKind::Agent),
        name: row.get(3)?,
    })
}

fn suggestion(row: &Row<'_>) -> rusqlite::Result<Result<Suggestion>> {
    let number: u32 = row.get(0)?;
    let (ops, state): (String, String) = (row.get(5)?, row.get(6)?);
    let (at, actor, reason) = (row.get(1)?, actor(row)?, row.get(4)?);
    let state = [SuggestionState::Accepted, SuggestionState::Declined]
        .into_iter()
        .find(|s| s.as_str() == state)
        .unwrap_or(SuggestionState::Waiting);
    Ok(serde_json::from_str(&ops)
        .map(|ops| Suggestion {
            number,
            at,
            actor,
            reason,
            ops,
            state,
        })
        .map_err(|e| StoreError::Corrupt(format!("suggestion {number}"), e.to_string())))
}

fn change_set(row: &Row<'_>) -> rusqlite::Result<ChangeSet> {
    Ok(ChangeSet {
        number: row.get(0)?,
        at: row.get(1)?,
        actor: actor(row)?,
        reason: row.get(4)?,
        undoes: row.get(5)?,
        reviewed_at: row.get(6)?,
        changes: Vec::new(),
    })
}

fn one_set(db: &Connection, number: u32) -> Result<ChangeSet> {
    let mut set = db
        .query_row(
            "SELECT number, at, actor_kind, actor_name, reason, undoes, reviewed_at
             FROM change_set WHERE number = ?1",
            [number],
            change_set,
        )
        .optional()?
        .ok_or(StoreError::NoChange(number))?;
    set.changes = changes(db, number)?;
    Ok(set)
}

fn changes(db: &Connection, number: u32) -> Result<Vec<Change>> {
    let mut statement = db.prepare_cached(
        "SELECT entity, before, after, merged_into FROM change WHERE set_number = ?1 ORDER BY position",
    )?;
    let mut rows = statement.query([number])?;
    let mut changes = Vec::new();
    while let Some(row) = rows.next()? {
        let corrupt = |why: String| StoreError::Corrupt(format!("change #{number}"), why);
        let id = |text: String| {
            text.parse()
                .map_err(|e: pramen_core::id::IdError| corrupt(e.to_string()))
        };
        let json = |column: usize| -> Result<Option<serde_json::Value>> {
            row.get::<_, Option<String>>(column)?
                .map(|text| serde_json::from_str(&text).map_err(|e| corrupt(e.to_string())))
                .transpose()
        };
        changes.push(Change {
            id: id(row.get(0)?)?,
            before: json(1)?,
            after: json(2)?,
            merged_into: row.get::<_, Option<String>>(3)?.map(id).transpose()?,
        });
    }
    Ok(changes)
}
