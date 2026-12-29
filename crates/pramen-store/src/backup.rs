//! Copies of the project file, made without anybody asking.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use rusqlite::{Connection, OpenFlags};

use crate::{Result, StoreError, upgrade, user_version};

const DAY: Duration = Duration::from_hours(24);
const DAILY_KEPT: usize = 7;
const UPGRADES_KEPT: usize = 3;
/// Start of the name of an unfinished copy, which nobody looks for.
const PART: &str = ".part-";

pub fn folder(dir: &Path) -> PathBuf {
    dir.join("backups")
}

/// One copy per day of work, taken before the first change.
pub fn daily(db: &Connection, dir: &Path) -> Result<()> {
    if has_recent(dir)? {
        return Ok(());
    }
    let worth_it = db.query_row("SELECT EXISTS (SELECT 1 FROM change_set)", [], |r| r.get(0))?;
    if worth_it {
        let _lock = lock(dir)?;
        // Several programs may start the day at the same moment.
        if !has_recent(dir)? {
            copy(db, dir, "daily-", DAILY_KEPT, upgrade::VERSION)?;
        }
    }
    Ok(())
}

fn has_recent(dir: &Path) -> Result<bool> {
    let recent = |path: &PathBuf| {
        let age = fs::metadata(path)
            .and_then(|m| m.modified())
            .map(|at| SystemTime::now().duration_since(at).unwrap_or_default());
        age.is_ok_and(|age| age < DAY)
    };
    Ok(copies(dir, "daily-")?.iter().any(recent))
}

pub fn before_upgrade(db: &Connection, dir: &Path, format: i64) -> Result<()> {
    let _lock = lock(dir)?;
    copy(db, dir, &format!("format-{format}-"), UPGRADES_KEPT, format)
}

/// Replaces all copies by one of the project as it is now.
pub fn start_over(db: &Connection, dir: &Path) -> Result<()> {
    let _lock = lock(dir)?;
    list(dir, |name| is_part(name) || is_copy(name))?
        .iter()
        .try_for_each(|path| remove(path))?;
    copy(db, dir, "daily-", DAILY_KEPT, upgrade::VERSION)
}

/// Held while copies are made or removed, so that none appears behind the back of an erasure.
fn lock(dir: &Path) -> Result<File> {
    let folder = folder(dir);
    fs::create_dir_all(&folder).map_err(io(&folder))?;
    let path = folder.join(".lock");
    let file = File::create(&path).map_err(io(&path))?;
    file.lock().map_err(io(&path))?;
    Ok(file)
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> StoreError {
    let path = path.to_owned();
    move |source| StoreError::Io {
        path: path.clone(),
        source,
    }
}

/// Writes a complete, checked copy and drops the oldest ones with the same prefix. Needs the [`lock`].
fn copy(db: &Connection, dir: &Path, prefix: &str, keep: usize, format: i64) -> Result<()> {
    // With the lock in our hands, an unfinished copy is what an interrupted program left behind.
    for part in list(dir, is_part)? {
        remove(&part)?;
    }
    let folder = folder(dir);
    let name = jiff::Timestamp::now()
        .strftime("%Y-%m-%d-%H%M%S")
        .to_string();
    let part = folder.join(format!("{PART}{name}"));
    db.execute("VACUUM INTO ?1", [part.to_string_lossy()])?;
    let copy = Connection::open_with_flags(&part, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let check: String = copy.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if check != "ok" {
        return Err(StoreError::Corrupt("the project file".to_owned(), check));
    }
    if user_version(&copy)? != format {
        // Another program upgraded the file in the meantime and made the copy before that.
        return remove(&part);
    }
    drop(copy);
    let path = folder.join(format!("{prefix}{name}.db"));
    fs::rename(&part, &path).map_err(io(&path))?;
    let mut old = copies(dir, prefix)?;
    old.truncate(old.len().saturating_sub(keep));
    for path in old {
        remove(&path)?;
    }
    Ok(())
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

fn is_part(name: &str) -> bool {
    name.starts_with(PART)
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
