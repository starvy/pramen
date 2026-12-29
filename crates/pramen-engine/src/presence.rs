//! Which agents are at work and on what, for people who watch.
//!
//! Agents run in processes of their own, so each leaves a small file in the project folder that says what it
//! did last. It holds ids and nothing that was read or searched for, is no part of the history or of a
//! backup, and counts for as long as it is fresh.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use pramen_core::{Actor, ActorKind, Id, Region};
use serde::{Deserialize, Serialize};

/// Agents think between two calls, but one that said nothing for so long may as well be gone.
const FRESH: Duration = Duration::from_mins(2);
/// Enough to tell what the work is about.
const MOST_IDS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    Reading,
    Searching,
    /// Downloading scans.
    Fetching,
    Writing,
}

/// The last thing an agent did, a moment ago.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Presence {
    pub agent: String,
    pub act: Act,
    #[serde(default)]
    pub ids: Vec<Id>,
    /// Which scan of the source in `ids`.
    #[serde(default)]
    pub scan: Option<u32>,
    /// The last one, if it looks at several.
    #[serde(default)]
    pub last: Option<u32>,
    /// Which parts of the page, if not all of it.
    #[serde(default)]
    pub regions: Vec<Region>,
}

/// What of a source, record or file somebody looks at.
#[derive(Debug, Clone, Copy, Default)]
pub struct Look<'a> {
    /// The first and the last scan of a source.
    pub scans: Option<(u32, u32)>,
    pub regions: &'a [Region],
}

/// Leaves word of what `actor` does, if it is an agent. Failing to is no reason to stop its work.
pub(crate) fn note(project: &Path, actor: &Actor, act: Act, ids: &[Id], look: Look) {
    if actor.kind != ActorKind::Agent {
        return;
    }
    let presence = Presence {
        agent: actor.name.clone(),
        act,
        ids: ids.iter().copied().take(MOST_IDS).collect(),
        scan: look.scans.map(|(first, _)| first),
        last: look.scans.filter(|(a, b)| a != b).map(|(_, last)| last),
        regions: look.regions.iter().copied().take(MOST_IDS).collect(),
    };
    let _ = write(&folder(project), &presence);
}

fn folder(project: &Path) -> PathBuf {
    project.join("working")
}

fn write(folder: &Path, presence: &Presence) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    for (path, _) in files(folder).filter(|(_, age)| *age > FRESH) {
        let _ = fs::remove_file(path);
    }
    // The name comes from the agent, so nothing of it may act as a path.
    let name: String = presence
        .agent
        .chars()
        .take(60)
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    // Renamed into place, so that nobody reads half of it.
    let new = folder.join(format!("{name}.{}.new", std::process::id()));
    fs::write(&new, serde_json::to_vec(presence)?)?;
    fs::rename(new, folder.join(format!("{name}.json")))
}

fn files(folder: &Path) -> impl Iterator<Item = (PathBuf, Duration)> + use<> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.filter_map(|entry| {
        let changed = entry.metadata().ok()?.modified().ok()?;
        // A clock that was set back does not make a file old.
        let age = SystemTime::now().duration_since(changed);
        Some((entry.path(), age.unwrap_or_default()))
    })
}

/// Agents at work, by name.
pub(crate) fn working(project: &Path) -> Vec<Presence> {
    let mut all: Vec<Presence> = files(&folder(project))
        .filter(|(path, age)| *age <= FRESH && path.extension().is_some_and(|e| e == "json"))
        .filter_map(|(path, _)| serde_json::from_slice(&fs::read(path).ok()?).ok())
        .collect();
    all.sort_by(|a, b| a.agent.cmp(&b.agent));
    all
}
