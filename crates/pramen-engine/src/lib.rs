//! Use cases shared by every interface: apply, find, show, brief, check, undo, suggest, erase.
//!
//! The CLI, the MCP server and the web server only translate between their protocol and [`Engine`]. The
//! engine never calls a language model: agents call it.

mod access;
mod entries;
mod find;
pub mod guide;
mod presence;
mod reading;
mod render;

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    path::Path,
};

use pramen_core::{
    Actor, ActorKind, ChangeError, ChangeSet, Entity, Finding, Id, Kind, Op, PUBLIC, Project,
    Viewer,
    change::{self, Suggestion, SuggestionState},
    check,
    mention::Names,
    model::{ClaimKind, Person, Question, Source, Status},
    name::{FullNames, fold, in_strings},
};
use pramen_store::{Store, Writer};
use serde::Serialize;
use serde_json::json;

pub use access::{Scope, Session, secret};
pub use entries::Entry;
pub use pramen_core::paging::Location;
pub use pramen_store::{Restored, StoreError, Token};
pub use presence::{Act, Look, Presence};
pub use reading::{Busy, Example, Hint, Reserved};

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Store(#[from] StoreError),
    // Not a `#[from]`: the message holds the cause already, and a chain of causes would repeat it.
    #[error("nothing was changed: {0}")]
    Change(ChangeError),
    #[error("a change needs a reason, such as `Read the marriage register 1784-1812`")]
    NoReason,
    #[error(
        "{0} has no transcription yet, so there is nothing to compare with; store yours as `transcription`"
    )]
    NothingToCompare(Id),
    #[error("a project needs a title")]
    NoTitle,
    #[error("there are no operations to apply")]
    NoOps,
    #[error("{0} does not exist")]
    Missing(Id),
    #[error("{0} is not a source; `locate` needs one, such as S3")]
    NotSource(Id),
    #[error("{0} is not a question")]
    NotQuestion(Id),
    #[error("{0} is no longer open")]
    NotOpen(Id),
    #[error("this access is limited to `{0}`")]
    Limited(&'static str),
    #[error("the token is unknown, expired or revoked")]
    UnknownToken,
    #[error("a program needs a name, which is shown in the history")]
    NoName,
    #[error("the system gives no random numbers: {0}")]
    NoRandomness(String),
    #[error("{0} is not a person")]
    NotPerson(Id),
    #[error("only the owner of the project can change it")]
    ReadOnly,
    #[error("{0} has to be done by a person, not by an agent")]
    PersonOnly(&'static str),
    #[error(
        "a person wrote, accepted or corrected what #{0} changed, so an agent cannot undo it; suggest a change with `apply` instead"
    )]
    UndoPerson(u32),
    #[error(
        "only a person can decide that everybody may see something; leave `{PUBLIC}` out of `visible_to` of the new {0}, then `update` it, which waits as a suggestion"
    )]
    Publishes(Kind),
    #[error("only people and files can be erased, not {0}")]
    NotErasable(Id),
    #[error("{story} cites {id}; edit the story first")]
    Cited { id: Id, story: Id },
    #[error(
        "nothing was erased: {id} is still named in the text of {}. Edit them first, or keep these mentions (`--keep-mentions`)",
        render::ids(.in_text)
    )]
    Mentioned { id: Id, in_text: Vec<Id> },
    #[error(
        "cannot undo #{number}: {id} was changed again by #{later}. Undo that first, or correct {id} with `apply`"
    )]
    UndoConflict { number: u32, id: Id, later: u32 },
    #[error("nothing was changed: {id} was changed by #{later} since you read it. Read it again")]
    Conflict { id: Id, later: u32 },
}

impl From<ChangeError> for EngineError {
    fn from(error: ChangeError) -> Self {
        Self::Change(error)
    }
}

type Result<T, E = EngineError> = std::result::Result<T, E>;

/// Revisions of entities as somebody saw them before editing.
pub type Seen = BTreeMap<Id, u32>;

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
    /// New entities and an older one that may be the same: a person with a name in common, the same open question, a
    /// source with the same title or call number. Agents that work side by side add things twice.
    pub alike: Vec<(Id, Id)>,
    /// Problems that were not there before.
    pub new_findings: Vec<Finding>,
}

#[derive(Debug)]
pub struct Engine {
    store: Store,
    session: Session,
}

/// What an erased person or file leaves behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erased {
    /// Everything that went with it, such as the claims about a person.
    pub ids: BTreeSet<Id>,
    /// `(hash, extension)` of files that are no longer part of the project.
    pub files: BTreeSet<(String, String)>,
    /// Entities whose text still contains the name, because the caller wanted to keep it there.
    pub mentioned_in: Vec<Id>,
    /// Change sets that cannot be undone any more or lost their reason.
    pub cut: BTreeSet<u32>,
    pub suggestions: usize,
    /// Why the old content is not out of the file and the backups yet.
    pub unfinished: Option<String>,
}

impl Engine {
    pub fn create(dir: &Path, title: &str, actor: Actor) -> Result<Self> {
        let mut store = Store::create(dir, title)?;
        store.write(|writer| writer.set_title(title, actor.kind))?;
        Ok(Self {
            store,
            session: Session::owner(actor),
        })
    }

    pub fn open(dir: &Path, actor: Actor) -> Result<Self> {
        Ok(Self {
            store: Store::open(dir)?,
            session: Session::owner(actor),
        })
    }

    /// Changes are recorded under this name from now on.
    pub fn set_actor(&mut self, actor: Actor) {
        self.session.actor = actor;
    }

    pub fn actor(&self) -> &Actor {
        &self.session.actor
    }

    /// From now on everything is read on behalf of `viewer`.
    pub fn set_viewer(&mut self, viewer: Viewer) {
        self.session.viewer = viewer;
    }

    pub fn dir(&self) -> &Path {
        self.store.dir()
    }

    /// The project as the viewer may see it. Every interface reads through this and nothing else.
    pub fn project(&mut self) -> Result<Cow<'_, Project>> {
        let project = self.store.project()?;
        Ok(match &self.session.viewer {
            Viewer::Owner => Cow::Borrowed(project),
            other => Cow::Owned(project.seen_by(other)),
        })
    }

    fn owner(&self) -> Result<()> {
        match self.session.viewer {
            Viewer::Owner => Ok(()),
            Viewer::Member { .. } | Viewer::Public { .. } => Err(EngineError::ReadOnly),
        }
    }

    /// Whether the session allows as much as `scope`.
    fn may(&self, scope: Scope) -> Result<()> {
        self.owner()?;
        if self.session.scope < scope {
            return Err(EngineError::Limited(self.session.scope.as_str()));
        }
        Ok(())
    }

    /// Goes back to a copy of the project, see [`Store::restore`]. It needs no open project, because this is
    /// also what helps when it does not open any more.
    pub fn restore(dir: &Path, copy: &str, actor: &Actor) -> Result<Restored> {
        if actor.kind != ActorKind::Human {
            return Err(EngineError::PersonOnly("going back to a copy"));
        }
        let restored = Store::restore(dir, copy)?;
        // It may be from an older version.
        Store::open(dir)?;
        Ok(restored)
    }

    /// The copies [`Self::restore`] knows, the newest first.
    pub fn copies_text(dir: &Path) -> Result<String> {
        let copies = Store::copies(dir)?;
        if copies.is_empty() {
            return Ok(
                "there are no copies yet; the first is made before the second change\n".into(),
            );
        }
        let mut out = String::new();
        for copy in copies {
            let _ = match copy.last {
                Some((number, at, reason)) => {
                    writeln!(out, "{} · up to #{number} {at}: {reason}", copy.name)
                }
                None => writeln!(out, "{} · without changes", copy.name),
            };
        }
        out.push_str("`pramen restore NAME` goes back to one; the state it replaces becomes a copy too. To take back single changes, use `undo`\n");
        Ok(out)
    }

    fn person(&self, what: &'static str) -> Result<()> {
        self.may(Scope::Write)?;
        match self.session.actor.kind {
            ActorKind::Human => Ok(()),
            ActorKind::Agent | ActorKind::Import => Err(EngineError::PersonOnly(what)),
        }
    }

    /// Gives the project another title. An agent can only replace one that an agent chose.
    pub fn set_title(&mut self, title: &str) -> Result<()> {
        self.may(Scope::Write)?;
        let title = title.trim();
        if title.is_empty() {
            return Err(EngineError::NoTitle);
        }
        let by_person = self.person("changing a title that a person chose");
        let by = self.session.actor.kind;
        self.store.write(|writer| {
            if !writer.title_is_by_agent()? {
                by_person?;
            }
            Ok(writer.set_title(title, by)?)
        })
    }

    /// Sets the person the research starts from. An agent can only do so while there is none.
    pub fn set_root(&mut self, root: Id) -> Result<()> {
        self.may(Scope::Write)?;
        let by_person = self.person("choosing another person to start from");
        self.store.write(|writer| {
            if writer.project.person(root).is_none() {
                return Err(EngineError::NotPerson(root));
            }
            if writer.project.root.is_some_and(|old| old != root) {
                by_person?;
            }
            Ok(writer.set_root(Some(root))?)
        })
    }

    /// Tells people who watch that the agent works on `ids`. What the engine is asked itself it notes on
    /// its own; this is for work it does not see, such as looking at the scans of a source.
    pub fn note(&self, act: Act, ids: &[Id], look: Look) {
        presence::note(self.dir(), &self.session.actor, act, ids, look);
    }

    /// Agents that did something in the last moments.
    pub fn working(&self) -> Vec<Presence> {
        match self.session.viewer {
            Viewer::Owner => presence::working(self.dir()),
            Viewer::Member { .. } | Viewer::Public { .. } => Vec::new(),
        }
    }

    /// Applies all operations or none. A dry run checks and reports, but stores nothing.
    ///
    /// Operations of an agent that would replace what a person wrote are kept as a suggestion.
    pub fn apply(&mut self, ops: &[Op], reason: &str, dry_run: bool) -> Result<Applied> {
        self.submit(ops, reason, dry_run, None)
    }

    /// [`Self::apply`] for somebody who worked on a copy of the project: with `seen` it is refused if anything
    /// the operations change is no longer as it was there, or is missing.
    pub fn submit(
        &mut self,
        ops: &[Op],
        reason: &str,
        dry_run: bool,
        seen: Option<&Seen>,
    ) -> Result<Applied> {
        self.may(Scope::Suggest)?;
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(EngineError::NoReason);
        }
        if ops.is_empty() {
            return Err(EngineError::NoOps);
        }
        let actor = self.session.actor.clone();
        let published = ops.iter().find_map(|op| match op {
            Op::Create { kind, .. } if change::publishes(op) => Some(*kind),
            _ => None,
        });
        if let Some(kind) = published.filter(|_| actor.kind != ActorKind::Human) {
            return Err(EngineError::Publishes(kind));
        }
        let suggest_only = self.session.scope == Scope::Suggest;
        let applied = self.store.write(|writer| {
            if let Some(seen) = seen {
                unchanged(writer.project, ops, seen)?;
            }
            let [(direct_at, direct), (suggested_at, suggested)] = if actor.kind == ActorKind::Human
            {
                [((0..ops.len()).collect(), ops.to_vec()), Default::default()]
            } else if suggest_only {
                [Default::default(), ((0..ops.len()).collect(), ops.to_vec())]
            } else {
                change::split(writer.project, ops.to_vec())
            };
            let by_person = actor.kind == ActorKind::Human;
            let (mut applied, done, mut counters) =
                run(writer, &actor, reason, &direct, by_person, dry_run).map_err(|error| {
                    match error {
                        EngineError::Change(e) => e.in_batch(&direct_at).into(),
                        other => other,
                    }
                })?;
            if !suggested.is_empty() {
                let in_batch = |e: ChangeError| e.in_batch(&suggested_at);
                let pinned =
                    change::pin(writer.project, &suggested, &done.handles).map_err(in_batch)?;
                // Refused now rather than when the person has decided.
                change::apply(writer.project, &pinned, |kind| {
                    let last = counters.entry(kind).or_default();
                    *last += 1;
                    *last
                })
                .map_err(in_batch)?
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
            } else {
                release_what_was_read(writer, &applied)?;
            }
            Ok::<_, EngineError>(applied)
        })?;
        let created = applied.created.iter().map(|(_, id)| *id);
        let ids: Vec<Id> = created.chain(applied.updated.iter().copied()).collect();
        self.note(Act::Writing, &ids, Look::default());
        Ok(applied)
    }

    /// Reverts one change set by a new one, unless something later built on it.
    pub fn undo(&mut self, number: u32) -> Result<u32> {
        self.may(Scope::Write)?;
        let actor = self.session.actor.clone();
        self.store.write(|writer| {
            let undone = writer.change_set(number)?;
            let by_person = actor.kind == ActorKind::Human;
            let fixed = |id| {
                let stored = writer.project.stored(id);
                stored.is_some_and(|stored| !stored.fixed.is_empty())
            };
            let theirs = undone.actor.kind == ActorKind::Human
                || undone.approved
                || undone.changes.iter().any(|c| fixed(c.id));
            if theirs && !by_person {
                return Err(EngineError::UndoPerson(number));
            }
            let conflict = undone
                .changes
                .iter()
                .find(|c| writer.project.get(c.id).map(Entity::to_json) != c.after);
            if let Some(change) = conflict {
                return Err(EngineError::UndoConflict {
                    number,
                    id: change.id,
                    later: writer.last_change_of(change.id)?,
                });
            }
            // Taking back the very first entry leaves nobody to start from.
            let created = |id| {
                undone
                    .changes
                    .iter()
                    .any(|c| c.id == id && c.before.is_none())
            };
            if by_person && writer.project.root.is_some_and(created) {
                writer.set_root(None)?;
            }
            let done = change::undo(writer.project, &undone.changes)?;
            let counters = writer.counters()?;
            let reason = format!("Undo #{number}: {}", undone.reason);
            Ok(writer.record(&actor, &reason, Some(number), by_person, &done, &counters)?)
        })
    }

    pub fn suggestions(&self) -> Result<Vec<Suggestion>> {
        self.owner()?;
        Ok(self.store.suggestions(SuggestionState::Waiting)?)
    }

    /// Carries out a suggestion. It stays the agent's change, but counts as approved by a person.
    ///
    /// It is refused if the entities were changed since it was made, unless `seen` proves that the person
    /// decided about them as they are now.
    pub fn accept(&mut self, number: u32, seen: Option<&Seen>) -> Result<Applied> {
        self.person("accepting a suggestion")?;
        self.store.write(|writer| {
            let mut suggestion = writer.decide(number, SuggestionState::Accepted)?;
            if let Some(seen) = seen {
                unchanged(writer.project, &suggestion.ops, seen)?;
                for op in &mut suggestion.ops {
                    if let Op::Update { rev, .. } | Op::Delete { rev, .. } | Op::Merge { rev, .. } =
                        op
                    {
                        *rev = None;
                    }
                }
            }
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

    /// Whether this session may change the project at all, for what has to be done before a change.
    pub fn can_write(&self) -> Result<()> {
        self.may(Scope::Write)
    }

    /// Makes a file that lies in the library part of the project, once, with `person` on it if given.
    /// A new one is limited to `visible_to`. Returns its id and the change set, if there was anything to change.
    pub fn add_file(
        &mut self,
        title: &str,
        hash: &str,
        extension: &str,
        person: Option<Id>,
        visible_to: Option<&str>,
    ) -> Result<(Id, Option<u32>)> {
        self.can_write()?;
        let there = self
            .project()?
            .files()
            .find(|(_, f)| f.hash == hash)
            .map(|(id, f)| (id, f.people.iter().any(|d| Some(d.person) == person)));
        let people: Vec<_> = person.iter().map(|id| json!({"person": id})).collect();
        let op = match there {
            Some((id, shown)) if shown || person.is_none() => return Ok((id, None)),
            Some((id, _)) => json!({"op": "update", "id": id, "add": {"people": people}}),
            None => json!({"op": "create", "kind": "file", "data": {
                "title": title, "hash": hash, "extension": extension, "people": people,
                "visible_to": visible_to.map(|group| [group]),
            }}),
        };
        let op = serde_json::from_value(op).expect("written above");
        let applied = self.apply(&[op], &format!("Add {title}"), false)?;
        let id = there
            .map(|(id, _)| id)
            .or_else(|| Some(applied.created.first()?.1));
        Ok((id.expect("found or created"), applied.number))
    }

    /// Removes a person with everything said about them, or a file, from the project, its history and its
    /// backups. This cannot be undone. Also for what was deleted already, and with what was merged into it.
    ///
    /// History, suggestions and reasons lose whatever has the full name in it. A declined name stays there,
    /// because it is as often that of a relative, and what is cut cannot be brought back. Refused while the
    /// text of something else in the project names the person in any form, unless `keep_mentions`.
    pub fn erase(&mut self, id: Id, keep_mentions: bool) -> Result<Erased> {
        self.person("erasing for good")?;
        if !matches!(id.kind, Kind::Person | Kind::File) {
            return Err(EngineError::NotErasable(id));
        }
        let actor = self.session.actor.clone();
        let (ids, mentioned_in, cut) = self.store.write(|writer| {
            let mut ids = BTreeSet::from([id]);
            if writer.project.get(id).is_some() {
                let (ops, gone) = removal(writer.project, id)?;
                run(writer, &actor, "Erase for good", &ops, true, false)?;
                ids = gone;
            } else if writer.versions(id)?.is_empty() {
                return Err(EngineError::Missing(id));
            }
            let mut open = vec![id];
            while let Some(into) = open.pop() {
                let merged = writer.merged_into(into)?;
                open.extend(merged.into_iter().filter(|id| ids.insert(*id)));
            }
            let (mut full, mut names) = (FullNames::default(), Names::default());
            for id in &ids {
                for version in writer.versions(*id)? {
                    match version {
                        Entity::Person(p) => {
                            full.insert(&p.name);
                            let main = [&p.name, &p.given, &p.surname].into_iter();
                            names.add(*id, main.chain(&p.variants).map(String::as_str));
                        }
                        Entity::Claim(c) if c.kind == ClaimKind::Name => {
                            names.add(c.person, [c.value.as_str()]);
                        }
                        _ => {}
                    }
                }
            }
            let in_text = mentions(writer.project, &names);
            if !in_text.is_empty() && !keep_mentions {
                return Err(EngineError::Mentioned { id, in_text });
            }
            let cut = writer.erase(&ids, &full)?;
            Ok((ids, in_text, cut))
        })?;
        let unfinished = self.store.finish_erasing().err().map(|e| e.to_string());
        let mut files = cut.files;
        for (_, file) in self.store.project()?.files() {
            files.remove(&(file.hash.clone(), file.extension.clone()));
        }
        Ok(Erased {
            ids,
            files,
            mentioned_in,
            cut: cut.sets,
            suggestions: cut.suggestions,
            unfinished,
        })
    }

    /// The newest change sets. Somebody who does not see everything learns which visible entities changed,
    /// but not how: old versions may name what is hidden from them now.
    pub fn history(
        &mut self,
        about: Option<Id>,
        before: Option<u32>,
        limit: u32,
    ) -> Result<Vec<ChangeSet>> {
        let mut sets = self.store.history(about, before, limit)?;
        if self.session.viewer != Viewer::Owner {
            let project = self.project()?;
            // What changed together with something hidden would say something about it.
            if about.is_some_and(|id| project.get(id).is_none()) {
                return Ok(Vec::new());
            }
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

    /// One change set with everything before and after.
    pub fn change_set(&self, number: u32) -> Result<ChangeSet> {
        self.owner()?;
        Ok(self.store.change_set(number)?)
    }

    pub fn locate(&mut self, source: Id, section: &str, place: &str) -> Result<Option<Location>> {
        let project = self.project()?;
        let found = |s: &Source| s.locate(section, place);
        let location = match project.source(source) {
            Some(s) => found(s),
            None if source.kind == Kind::Source => return Err(EngineError::Missing(source)),
            None => return Err(EngineError::NotSource(source)),
        };
        self.note(Act::Reading, &[source], Look::default());
        Ok(location)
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
        let recent = self.history(None, None, 8)?;
        let waiting = match self.session.viewer {
            Viewer::Owner => self.suggestions()?.len(),
            Viewer::Member { .. } | Viewer::Public { .. } => 0,
        };
        let reserved = self.store.reservations()?;
        Ok(render::brief(
            &*self.project()?,
            &recent,
            waiting,
            &reserved,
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
        self.note(Act::Reading, ids, Look::default());
        Ok(out)
    }

    pub fn find_text(&mut self, query: &str, kind: Option<Kind>, limit: usize) -> Result<String> {
        self.note(Act::Searching, &[], Look::default());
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
        let sets = self.history(about, None, limit)?;
        if sets.is_empty() {
            return Ok("no changes yet\n".to_owned());
        }
        Ok(sets.iter().map(render::change_set).collect())
    }
}

/// Scans that a new or extended lookup covers are free for others.
fn release_what_was_read(writer: &mut Writer<'_>, applied: &Applied) -> Result<()> {
    let created = applied.created.iter().map(|(_, id)| id);
    for id in created.chain(&applied.updated) {
        let closed = |q: &Question| q.status != Status::Open;
        if writer.project.question(*id).is_some_and(closed) {
            writer.release(*id, [0, 0])?;
        }
        let Some(lookup) = writer.project.lookup(*id) else {
            continue;
        };
        if let Some(source) = lookup.source {
            for scans in lookup.scans.clone() {
                writer.release(source, scans)?;
            }
        }
    }
    Ok(())
}

type Counters = BTreeMap<Kind, u32>;

/// New entities of one batch that are compared with what is there.
const MOST_COMPARED: usize = 100;

/// Fails if something that `ops` change is not at the revision in `seen`.
fn unchanged(project: &Project, ops: &[Op], seen: &Seen) -> Result<()> {
    let touched = ops.iter().flat_map(|op| match op {
        Op::Create { .. } => vec![],
        Op::Update { id, .. } | Op::Delete { id, .. } => vec![id],
        Op::Merge { id, into, .. } => vec![id, into],
    });
    // Refs of the batch are no ids, and whatever else is none is refused later.
    for id in touched.filter_map(|id| id.parse().ok()) {
        if seen.get(&id) != Some(&project.revision(id)) {
            let later = project.stored(id).map_or(0, |stored| stored.changed);
            return Err(EngineError::Conflict { id, later });
        }
    }
    Ok(())
}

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
        alike: alike(writer.project, &ids),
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

/// For each new entity the first older one that may be the same.
fn alike(project: &Project, new: &[Id]) -> Vec<(Id, Id)> {
    let same = |a: &str, b: &str| !a.trim().is_empty() && fold(a.trim()) == fold(b.trim());
    let is_like = |a: &Entity, b: &Entity| match (a, b) {
        (Entity::Person(a), Entity::Person(b)) => {
            let names = |p: &Person| {
                std::iter::once(&p.name)
                    .chain(&p.variants)
                    .cloned()
                    .collect()
            };
            let (a, b): (Vec<String>, Vec<String>) = (names(a), names(b));
            a.iter().any(|a| b.iter().any(|b| same(a, b)))
        }
        (Entity::Question(a), Entity::Question(b)) => {
            b.status == Status::Open && same(&a.title, &b.title)
        }
        (Entity::Source(a), Entity::Source(b)) => {
            fold(&a.repository) == fold(&b.repository) && same(&a.call_number, &b.call_number)
                || same(&a.title, &b.title)
        }
        _ => false,
    };
    // A large import is not the work of two agents, and comparing everything with everything takes long.
    if new.len() > MOST_COMPARED {
        return Vec::new();
    }
    new.iter()
        .filter_map(|id| {
            let entity = project.get(*id)?;
            let mut older = project.iter().filter(|(other, _)| !new.contains(other));
            let (other, _) = older.find(|(_, other)| is_like(entity, other))?;
            Some((*id, other))
        })
        .collect()
}

/// Entities that name one of the people in their text. Somebody else of that name is no mention.
fn mentions(project: &Project, names: &Names) -> Vec<Id> {
    let is_named = |entity: &Entity| {
        let mut entity = entity.clone();
        match &mut entity {
            Entity::Person(p) => {
                for name in [&mut p.name, &mut p.given, &mut p.surname] {
                    name.clear();
                }
                p.variants.clear();
            }
            Entity::Claim(c) if c.kind == ClaimKind::Name => c.value.clear(),
            Entity::Record(r) => {
                let known = r.people.iter_mut().filter(|m| m.person.is_some());
                known.for_each(|m| m.name.clear());
            }
            _ => {}
        }
        in_strings(&entity.to_json(), &|text| !names.found_in(text).is_empty())
    };
    let entities = project.iter().filter(|(_, entity)| is_named(entity));
    entities.map(|(id, _)| id).collect()
}

/// Operations that delete a person or file with everything that is only about it, and the ids that go.
fn removal(project: &Project, id: Id) -> Result<(Vec<Op>, BTreeSet<Id>)> {
    let delete = |id: Id| Op::Delete {
        id: id.to_string(),
        rev: None,
    };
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
            Some(n) => format!("applied as #{n}\n"),
            None if dry_run => "dry run, nothing stored; ids are provisional\n".to_owned(),
            None if self.suggested.is_some() => String::new(),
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
                "waiting for a person to approve{name}: {count} of the operations. Go on with other work"
            );
        }
        if !self.alike.is_empty() {
            let pairs: Vec<String> = self
                .alike
                .iter()
                .map(|(new, old)| format!("{new} like {old}"))
                .collect();
            let _ = writeln!(
                out,
                "the name of something older: {}. If it is the same, keep one: `merge` people, move what cites the new one and delete it otherwise",
                pairs.join(", ")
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
