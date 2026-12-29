//! Copies of the project file, made without anybody asking.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, SystemTime},
};

use rusqlite::Connection;

use crate::{Result, StoreError};

const DAY: Duration = Duration::from_hours(24);
const DAILY_KEPT: usize = 7;
const UPGRADES_KEPT: usize = 3;

pub fn folder(dir: &Path) -> PathBuf {
    dir.join("backups")
}

/// One copy per day of work, taken before the first change.
pub fn daily(db: &Connection, dir: &Path) -> Result<()> {
    let recent = |path: &PathBuf| {
        let age = fs::metadata(path)
            .and_then(|m| m.modified())
            .map(|at| SystemTime::now().duration_since(at).unwrap_or_default());
        age.is_ok_and(|age| age < DAY)
    };
    if copies(dir, "daily-")?.iter().any(recent) {
        return Ok(());
    }
    let worth_it = db.query_row("SELECT EXISTS (SELECT 1 FROM change_set)", [], |r| r.get(0))?;
    if worth_it {
        copy(db, dir, "daily-", DAILY_KEPT)?;
    }
    Ok(())
}

pub fn before_upgrade(db: &Connection, dir: &Path, format: i64) -> Result<()> {
    copy(db, dir, &format!("format-{format}-"), UPGRADES_KEPT)
}

/// Several programs and threads may start the day at the same moment.
static COPY: AtomicU32 = AtomicU32::new(0);

/// Writes a complete, checked copy and drops the oldest ones with the same prefix.
pub fn copy(db: &Connection, dir: &Path, prefix: &str, keep: usize) -> Result<()> {
    let folder = folder(dir);
    let io = |path: &Path| {
        let path = path.to_owned();
        move |source| StoreError::Io { path, source }
    };
    fs::create_dir_all(&folder).map_err(io(&folder))?;
    let name = jiff::Timestamp::now()
        .strftime("%Y-%m-%d-%H%M%S")
        .to_string();
    // Unfinished copies have a name nobody looks for, and one of their own.
    let part = folder.join(format!(
        ".part-{}-{}-{name}",
        std::process::id(),
        COPY.fetch_add(1, Ordering::Relaxed)
    ));
    db.execute("VACUUM INTO ?1", [part.to_string_lossy()])?;
    let check: String =
        Connection::open(&part)?.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if check != "ok" {
        return Err(StoreError::Corrupt("the project file".to_owned(), check));
    }
    let path = folder.join(format!("{prefix}{name}.db"));
    fs::rename(&part, &path).map_err(io(&path))?;
    let mut old = copies(dir, prefix)?;
    old.truncate(old.len().saturating_sub(keep));
    for path in old {
        remove(&path)?;
    }
    Ok(())
}

/// Removes every copy, also what an interrupted one left behind.
pub fn clear(dir: &Path) -> Result<()> {
    let ours = |name: &str| name.starts_with(".part-") || is_copy(name);
    list(dir, ours)?.iter().try_for_each(|path| remove(path))
}

/// Another program may have been faster.
fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(source) if source.kind() != std::io::ErrorKind::NotFound => Err(StoreError::Io {
            path: path.to_owned(),
            source,
        }),
        _ => Ok(()),
    }
}

/// Copies with this prefix, the oldest first.
pub fn copies(dir: &Path, prefix: &str) -> Result<Vec<PathBuf>> {
    list(dir, |name| name.starts_with(prefix) && is_copy(name))
}

fn is_copy(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|e| e == "db")
}

fn list(dir: &Path, ours: impl Fn(&str) -> bool) -> Result<Vec<PathBuf>> {
    let folder = folder(dir);
    let entries = match fs::read_dir(&folder) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries,
    };
    let error = |source| StoreError::Io {
        path: folder.clone(),
        source,
    };
    let mut found = Vec::new();
    for entry in entries.map_err(error)? {
        let entry = entry.map_err(error)?;
        if entry.file_name().to_str().is_some_and(&ours) {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}
