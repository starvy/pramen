//! Use cases shared by every interface: apply, find, show, brief, check, undo, suggest, erase.
//!
//! The CLI, the MCP server and the web server only translate between their protocol and [`Engine`]. The
//! engine never calls a language model: agents call it.

mod find;
pub mod guide;
mod render;

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    path::Path,
};

use pramen_core::{
    Actor, ActorKind, ChangeError, ChangeSet, Finding, Id, Kind, Op, Project, Viewer,
    change::{self, Suggestion, SuggestionState},
    check,
    model::Source,
    name::fold,
    paging::Location,
};
use pramen_store::{Store, Writer};
use serde::Serialize;

pub use pramen_store::StoreError;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Store(#[from] StoreError),
    // Not a `#[from]`: the message holds the cause already, and a chain of causes would repeat it.
    #[error("nothing was changed: {0}")]
    Change(ChangeError),
    #[error("a change needs a reason, such as `Read the marriage register 1784-1812`")]
    NoReason,
    #[error("there are no operations to apply")]
    NoOps,
    #[error("{0} does not exist")]
    Missing(Id),
    #[error("{0} is not a source; `locate` needs one, such as S3")]
    NotSource(Id),
    #[error("{0} is not a person")]
    NotPerson(Id),
    #[error("only the owner of the project can change it")]
    ReadOnly,
    #[error("{0} has to be done by a person, not by an agent")]
    PersonOnly(&'static str),
    #[error(
        "{0} was written by a person, so an agent cannot undo it; suggest a change with `apply` instead"
    )]
    UndoPerson(u32),
    #[error("only people and files can be erased, not {0}")]
    NotErasable(Id),
    #[error("{story} cites {id}; edit the story first")]
    Cited { id: Id, story: Id },
    #[error(
        "cannot undo #{number}: {id} was changed again by #{later}. Undo that first, or correct {id} with `apply`"
    )]
    UndoConflict { number: u32, id: Id, later: u32 },
}

impl From<ChangeError> for EngineError {
    fn from(error: ChangeError) -> Self {
        Self::Change(error)
    }
}

type Result<T, E = EngineError> = std::result::Result<T, E>;

/// Outcome of a batch.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Applied {
    /// Number of the change set; `None` after a dry run or if nothing changed.
    pub number: Option<u32>,
    /// Operations that would change what a person wrote. They wait under this number, 0 in a dry run.
    pub suggested: Option<(u32, usize)>,
    /// New entities with the ref they had in the batch.
    pub created: Vec<(Option<String>, Id)>,
    pub updated: Vec<Id>,
    pub deleted: Vec<Id>,
    /// Problems that were not there before.
    pub new_findings: Vec<Finding>,
}

#[derive(Debug)]
pub struct Engine {
    store: Store,
    actor: Actor,
    viewer: Viewer,
}

/// What an erased person or file leaves behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erased {
    /// Everything that went with it, such as the claims about a person.
    pub ids: BTreeSet<Id>,
    /// `(hash, extension)` of files that are no longer part of the project.
    pub files: Vec<(String, String)>,
    /// Entities whose text still contains the name.
    pub mentioned_in: Vec<Id>,
}

impl Engine {
    pub fn create(dir: &Path, title: &str, actor: Actor) -> Result<Self> {
        Ok(Self {
            store: Store::create(dir, title)?,
            actor,
            viewer: Viewer::Owner,
        })
    }

    pub fn open(dir: &Path, actor: Actor) -> Result<Self> {
        Ok(Self {
            store: Store::open(dir)?,
            actor,
            viewer: Viewer::Owner,
        })
    }

    /// Changes are recorded under this name from now on.
    pub fn set_actor(&mut self, actor: Actor) {
        self.actor = actor;
    }

    /// From now on everything is read on behalf of `viewer`.
    pub fn set_viewer(&mut self, viewer: Viewer) {
        self.viewer = viewer;
    }

    pub fn dir(&self) -> &Path {
        self.store.dir()
    }

    /// The project as the viewer may see it. Every interface reads through this and nothing else.
    pub fn project(&mut self) -> Result<Cow<'_, Project>> {
        let project = self.store.project()?;
        Ok(match &self.viewer {
            Viewer::Owner => Cow::Borrowed(project),
            member @ Viewer::Member { .. } => Cow::Owned(project.seen_by(member)),
        })
    }

    fn owner(&self) -> Result<()> {
        match self.viewer {
            Viewer::Owner => Ok(()),
            Viewer::Member { .. } => Err(EngineError::ReadOnly),
        }
    }

    fn person(&self, what: &'static str) -> Result<()> {
        self.owner()?;
        match self.actor.kind {
            ActorKind::Human => Ok(()),
            ActorKind::Agent | ActorKind::Import => Err(EngineError::PersonOnly(what)),
        }
    }

    pub fn set_root(&mut self, root: Id) -> Result<()> {
        self.owner()?;
        if self.project()?.person(root).is_none() {
            return Err(EngineError::NotPerson(root));
        }
        Ok(self.store.set_root(root)?)
    }

    /// Applies all operations or none. A dry run checks and reports, but stores nothing.
    ///
    /// Operations of an agent that would replace what a person wrote are kept as a suggestion.
    pub fn apply(&mut self, ops: &[Op], reason: &str, dry_run: bool) -> Result<Applied> {
        self.owner()?;
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(EngineError::NoReason);
        }
        if ops.is_empty() {
            return Err(EngineError::NoOps);
        }
        let actor = self.actor.clone();
        self.store.write(|writer| {
            let (direct, suggested) = if actor.kind == ActorKind::Human {
                (ops.to_vec(), Vec::new())
            } else {
                change::split(writer.project, ops.to_vec())
            };
            let by_person = actor.kind == ActorKind::Human;
            let (mut applied, done, mut counters) =
                run(writer, &actor, reason, &direct, by_person, dry_run)?;
            if !suggested.is_empty() {
                let pinned = change::pin(writer.project, &suggested, &done.handles)
                    .map_err(|message| ChangeError::Op { index: 0, message })?;
                // Refused now rather than when the person has decided.
                change::apply(writer.project, &pinned, |kind| {
                    let last = counters.entry(kind).or_default();
                    *last += 1;
                    *last
                })?
                .revert(writer.project);
                let number = if dry_run {
                    0
                } else {
                    writer.suggest(&actor, reason, &pinned)?
                };
                applied.suggested = Some((number, pinned.len()));
            }
            if dry_run {
                done.revert(writer.project);
            }
            Ok(applied)
        })
    }

    /// Reverts one change set by a new one, unless something later built on it.
    pub fn undo(&mut self, number: u32) -> Result<u32> {
        self.owner()?;
        let actor = self.actor.clone();
        // Only needed to explain a conflict, so it may be read before the lock.
        let later = |store: &Store, id| {
            let newest = store.history(Some(id), 1).ok()?;
            newest.first().map(|set| set.number)
        };
        let result = self.store.write(|writer| {
            let undone = writer.change_set(number)?;
            let by_person = actor.kind == ActorKind::Human;
            if undone.actor.kind == ActorKind::Human && !by_person {
                return Err(EngineError::UndoPerson(number));
            }
            let conflict = undone
                .changes
                .iter()
                .find(|c| writer.project.get(c.id).map(pramen_core::Entity::to_json) != c.after);
            if let Some(change) = conflict {
                return Err(EngineError::UndoConflict {
                    number,
                    id: change.id,
                    later: 0,
                });
            }
            let done = change::undo(writer.project, &undone.changes)?;
            let counters = writer.counters()?;
            let reason = format!("Undo #{number}: {}", undone.reason);
            Ok(writer.record(&actor, &reason, Some(number), by_person, &done, &counters)?)
        });
        result.map_err(|error| match error {
            EngineError::UndoConflict { number, id, .. } => EngineError::UndoConflict {
                number,
                id,
                later: later(&self.store, id).unwrap_or_default(),
            },
            other => other,
        })
    }

    pub fn suggestions(&self) -> Result<Vec<Suggestion>> {
        self.owner()?;
        Ok(self.store.suggestions(SuggestionState::Waiting)?)
    }

    /// Carries out a suggestion. It stays the agent's change, but counts as approved by a person.
    pub fn accept(&mut self, number: u32) -> Result<Applied> {
        self.person("accepting a suggestion")?;
        self.store.write(|writer| {
            let suggestion = writer.decide(number, SuggestionState::Accepted)?;
            let reason = &suggestion.reason;
            let (applied, _, _) = run(
                writer,
                &suggestion.actor,
                reason,
                &suggestion.ops,
                true,
                false,
            )?;
            Ok(applied)
        })
    }

    pub fn decline(&mut self, number: u32) -> Result<()> {
        self.person("declining a suggestion")?;
        self.store.write(|writer| {
            writer.decide(number, SuggestionState::Declined)?;
            Ok(())
        })
    }

    /// Removes a person with everything said about them, or a file, from the project, its history and its
    /// backups. This cannot be undone.
    pub fn erase(&mut self, id: Id) -> Result<Erased> {
        self.person("erasing for good")?;
        if !matches!(id.kind, Kind::Person | Kind::File) {
            return Err(EngineError::NotErasable(id));
        }
        let project = self.store.project()?;
        if project.get(id).is_none() {
            return Err(EngineError::Missing(id));
        }
        let name = project.person(id).map(|p| fold(&p.name));
        let (ops, ids) = removal(project, id)?;
        let files = ids.iter().filter_map(|id| project.file(*id));
        let files = files
            .map(|f| (f.hash.clone(), f.extension.clone()))
            .collect();
        let actor = self.actor.clone();
        self.store.write(|writer| {
            run(writer, &actor, "Erase for good", &ops, true, false)?;
            Ok::<_, EngineError>(())
        })?;
        self.store.erase(&ids)?;
        let project = self.store.project()?;
        let mentioned_in = name.map_or_else(Vec::new, |name| {
            project
                .iter()
                .filter(|(_, e)| fold(&e.to_json().to_string()).contains(&name))
                .map(|(id, _)| id)
                .collect()
        });
        Ok(Erased {
            ids,
            files,
            mentioned_in,
        })
    }

    pub fn review(&mut self, number: u32) -> Result<()> {
        self.owner()?;
        Ok(self.store.mark_reviewed(number)?)
    }

    /// The newest change sets. Somebody who does not see everything learns which visible entities changed,
    /// but not how: old versions may name what is hidden from them now.
    pub fn history(&mut self, about: Option<Id>, limit: u32) -> Result<Vec<ChangeSet>> {
        let mut sets = self.store.history(about, limit)?;
        if self.viewer != Viewer::Owner {
            let project = self.project()?;
            for set in &mut sets {
                set.reason = String::new();
                set.changes.retain(|c| project.get(c.id).is_some());
                for change in &mut set.changes {
                    change.before = None;
                    change.after = None;
                }
            }
            sets.retain(|set| !set.changes.is_empty());
        }
        Ok(sets)
    }

    pub fn locate(&mut self, source: Id, section: &str, place: &str) -> Result<Option<Location>> {
        let project = self.project()?;
        let found = |s: &Source| s.locate(section, place);
        match project.source(source) {
            Some(s) => Ok(found(s)),
            None if source.kind == Kind::Source => Err(EngineError::Missing(source)),
            None => Err(EngineError::NotSource(source)),
        }
    }

    pub fn locate_text(&mut self, source: Id, section: &str, place: &str) -> Result<String> {
        if let Some(Location { scan, margin }) = self.locate(source, section, place)? {
            return Ok(if margin == 0 {
                format!("scan {scan} (seen)\n")
            } else {
                format!(
                    "scan {scan} ±{margin} (estimate; add an anchor to {source} once you have seen the page)\n"
                )
            });
        }
        let project = self.project()?;
        let known = project
            .source(source)
            .map(|s| render::known_places(s, place))
            .unwrap_or_default();
        let section = if section.is_empty() {
            String::new()
        } else {
            format!(" in section `{section}`")
        };
        Ok(if known.is_empty() {
            format!(
                "unknown: {source} has no anchors or marks yet; add one once you have seen a scan\n"
            )
        } else {
            format!("`{place}`{section} cannot be computed. Known scans of {source}: {known}\n")
        })
    }

    /// See [`Store::data_version`].
    pub fn data_version(&self) -> Result<i64> {
        Ok(self.store.data_version()?)
    }

    pub fn last_change(&self) -> Result<u32> {
        Ok(self.store.last_change()?)
    }

    // Text for agents and terminals. One line per thing, ids first, nothing repeated.

    /// The state of the research on one screen: enough to resume work without any other context.
    pub fn brief_text(&mut self) -> Result<String> {
        let recent = self.history(None, 8)?;
        let (unreviewed, waiting) = match self.viewer {
            Viewer::Owner => (self.store.unreviewed()?, self.suggestions()?.len()),
            Viewer::Member { .. } => (0, 0),
        };
        Ok(render::brief(
            &*self.project()?,
            &recent,
            unreviewed,
            waiting,
        ))
    }

    pub fn suggestions_text(&self) -> Result<String> {
        let waiting = self.suggestions()?;
        if waiting.is_empty() {
            return Ok("no suggestions waiting\n".to_owned());
        }
        Ok(waiting.iter().map(render::suggestion).collect())
    }

    /// Everything about the given entities, each once.
    pub fn show_text(&mut self, ids: &[Id]) -> Result<String> {
        let project = self.project()?;
        let mut seen = BTreeSet::new();
        let mut out = String::new();
        for id in ids.iter().filter(|id| seen.insert(**id)) {
            if project.get(*id).is_none() {
                return Err(EngineError::Missing(*id));
            }
            if !out.is_empty() {
                out.push('\n');
            }
            render::entity(&mut out, &project, *id);
        }
        Ok(out)
    }

    pub fn find_text(&mut self, query: &str, kind: Option<Kind>, limit: usize) -> Result<String> {
        let project = self.project()?;
        let hits = find::find(&project, query, kind);
        let mut out = String::new();
        for id in hits.iter().take(limit) {
            let _ = writeln!(out, "{}", render::line(&project, *id));
        }
        match hits.len() {
            0 => out.push_str("nothing found; spelling variants of names are already covered\n"),
            n if n > limit => {
                let _ = writeln!(
                    out,
                    "… {} more; narrow the query or raise the limit",
                    n - limit
                );
            }
            _ => {}
        }
        Ok(out)
    }

    pub fn check_text(&mut self) -> Result<String> {
        let project = self.project()?;
        let findings = check::check(&project);
        if findings.is_empty() {
            return Ok("no findings\n".to_owned());
        }
        Ok(render::findings(&project, &findings))
    }

    pub fn history_text(&mut self, about: Option<Id>, limit: u32) -> Result<String> {
        let sets = self.history(about, limit)?;
        if sets.is_empty() {
            return Ok("no changes yet\n".to_owned());
        }
        Ok(sets.iter().map(render::change_set).collect())
    }
}

type Counters = BTreeMap<Kind, u32>;

/// Applies a batch and, unless it is a dry run, records it. The caller takes a dry run back.
fn run(
    writer: &mut Writer<'_>,
    actor: &Actor,
    reason: &str,
    ops: &[Op],
    by_person: bool,
    dry_run: bool,
) -> Result<(Applied, change::Applied, Counters)> {
    let before = check::check(writer.project);
    let mut counters = writer.counters()?;
    let mut ids = Vec::new();
    let done = change::apply(writer.project, ops, |kind| {
        let last = counters.entry(kind).or_default();
        *last += 1;
        ids.push(Id::new(kind, *last));
        *last
    })?;
    let number = if dry_run || done.changes.is_empty() {
        None
    } else {
        Some(writer.record(actor, reason, None, by_person, &done, &counters)?)
    };
    let handles = ops.iter().filter_map(|op| match op {
        Op::Create { handle, .. } => Some(handle.clone()),
        _ => None,
    });
    let having = |after: bool| {
        done.changes
            .iter()
            .filter(move |c| c.before.is_some() && c.after.is_some() == after)
            .map(|c| c.id)
            .collect()
    };
    let known: BTreeSet<&Finding> = before.iter().collect();
    let applied = Applied {
        number,
        suggested: None,
        created: handles.zip(ids).collect(),
        updated: having(true),
        deleted: having(false),
        new_findings: check::check(writer.project)
            .into_iter()
            .filter(|finding| !known.contains(finding))
            .collect(),
    };
    Ok((applied, done, counters))
}

/// Operations that delete a person or file with everything that is only about it, and the ids that go.
fn removal(project: &Project, id: Id) -> Result<(Vec<Op>, BTreeSet<Id>)> {
    let delete = |id: Id| Op::Delete { id: id.to_string() };
    let mut ops = vec![delete(id)];
    let mut gone = BTreeSet::from([id]);
    for from in project.referrers(id) {
        let Some(entity) = project.get(from) else {
            continue;
        };
        if from.kind == Kind::Claim {
            ops.push(delete(from));
            gone.insert(from);
            continue;
        }
        if from.kind == Kind::Story {
            return Err(EngineError::Cited { id, story: from });
        }
        // Everywhere else it is an item of a list.
        let mut set = serde_json::Map::new();
        for (field, value) in entity.to_json().as_object().into_iter().flatten() {
            let serde_json::Value::Array(items) = value else {
                continue;
            };
            let wanted = id.to_string();
            let is = |v: &serde_json::Value| v.as_str() == Some(wanted.as_str());
            let mut left = items.clone();
            left.retain(|item| {
                !is(item)
                    && !["person", "file"]
                        .iter()
                        .any(|key| item.get(key).is_some_and(is))
            });
            if left.len() < items.len() {
                set.insert(field.clone(), left.into());
            }
        }
        ops.push(Op::Update {
            id: from.to_string(),
            set,
            add: serde_json::Map::new(),
            rev: None,
        });
    }
    Ok((ops, gone))
}

impl Applied {
    pub fn text(&self, dry_run: bool) -> String {
        let mut out = match self.number {
            None if self.suggested.is_some() && self.created.is_empty() => String::new(),
            Some(n) => format!("applied as #{n}\n"),
            None if dry_run => "dry run, nothing stored; ids are provisional\n".to_owned(),
            None => "no effect: everything already had these values\n".to_owned(),
        };
        let mut list = |label: &str, items: Vec<String>| {
            if !items.is_empty() {
                let _ = writeln!(out, "{label}: {}", items.join(" "));
            }
        };
        list(
            "created",
            self.created
                .iter()
                .map(|(handle, id)| {
                    handle
                        .as_ref()
                        .map_or_else(|| id.to_string(), |h| format!("{h}={id}"))
                })
                .collect(),
        );
        list(
            "updated",
            self.updated.iter().map(ToString::to_string).collect(),
        );
        list(
            "deleted",
            self.deleted.iter().map(ToString::to_string).collect(),
        );
        if let Some((number, count)) = self.suggested {
            let name = if number == 0 {
                String::new()
            } else {
                format!(" as suggestion {number}")
            };
            let _ = writeln!(
                out,
                "waiting for approval{name}, because it would change what a person wrote: {count} of the operations"
            );
        }
        if !self.new_findings.is_empty() {
            out.push_str("new findings, please look at them:\n");
            for finding in &self.new_findings {
                let _ = writeln!(out, "  {}", render::finding(finding));
            }
        }
        out
    }
}
