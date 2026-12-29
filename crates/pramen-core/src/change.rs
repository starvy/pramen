//! Changes as data: how agents and people edit a project, and what its history consists of.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{Entity, Id, Kind, PUBLIC, Project, cite, model::ClaimKind, project::Stored};

/// Who made a change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Actor {
    pub kind: ActorKind,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    Human,
    Agent,
    /// A program that copied data from elsewhere. A person started it, but did not judge what it brought.
    Import,
}

impl ActorKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Agent => "agent",
            Self::Import => "import",
        }
    }
}

/// One edit, as submitted. A batch of them succeeds or fails as a whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Op {
    Create {
        kind: Kind,
        /// Name such as `$jan` by which the rest of the batch can refer to the new entity.
        #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
        handle: Option<String>,
        data: Map<String, Value>,
    },
    Update {
        id: String,
        /// Fields to replace; `null` clears one.
        #[serde(default, skip_serializing_if = "Map::is_empty")]
        set: Map<String, Value>,
        /// Items to append to list fields.
        #[serde(default, skip_serializing_if = "Map::is_empty")]
        add: Map<String, Value>,
        /// Fail if the entity is no longer at this revision.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rev: Option<u32>,
    },
    Delete {
        id: String,
        /// Fail if the entity is no longer at this revision.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rev: Option<u32>,
    },
    /// Two entries turned out to be one person or place: everything about `id` moves to `into`.
    Merge {
        id: String,
        into: String,
        /// Fail if the entity is no longer at this revision.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rev: Option<u32>,
    },
}

/// One entity before and after. `None` means it did not exist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Value>,
    /// The entity this one was merged into. Also kept when that is undone or done again, so that whoever
    /// forgets the one finds the other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_into: Option<Id>,
}

/// A batch that was applied: the unit of history and undo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangeSet {
    pub number: u32,
    /// RFC 3339, UTC.
    pub at: String,
    pub actor: Actor,
    pub reason: String,
    /// The change set this one reverts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undoes: Option<u32>,
    /// Whether a person did it or agreed to it, so that an agent must not take it back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub approved: bool,
    pub changes: Vec<Change>,
}

/// A batch that waits for a person, because it would change what a person wrote.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    pub number: u32,
    /// RFC 3339, UTC.
    pub at: String,
    pub actor: Actor,
    pub reason: String,
    pub ops: Vec<Op>,
    pub state: SuggestionState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionState {
    Waiting,
    Accepted,
    Declined,
}

impl SuggestionState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Accepted => "accepted",
            Self::Declined => "declined",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChangeError {
    #[error("operation {index}: {message}")]
    Op { index: usize, message: String },
    #[error("{id}: {message}")]
    Entity { id: Id, message: String },
}

impl ChangeError {
    /// The error in terms of the whole batch, if it came from operations at these `positions` of it.
    #[must_use]
    pub fn in_batch(self, positions: &[usize]) -> Self {
        match self {
            Self::Op { index, message } => Self::Op {
                index: positions.get(index).copied().unwrap_or(index),
                message,
            },
            Self::Entity { .. } => self,
        }
    }
}

/// What a batch did to a project in memory.
#[derive(Debug)]
pub struct Applied {
    /// One entry per entity that is different now.
    pub changes: Vec<Change>,
    /// Ids given to the refs of the batch.
    pub handles: BTreeMap<String, Id>,
    before: Vec<(Id, Option<Stored>)>,
}

impl Applied {
    /// Takes everything back.
    pub fn revert(self, project: &mut Project) {
        restore(project, self.before);
    }

    /// Makes it part of the project's past as change set `number`. What a person did or approved is fixed.
    pub fn settle(&self, project: &mut Project, number: u32, by_person: bool) {
        let before: BTreeMap<Id, &Option<Stored>> =
            self.before.iter().map(|(id, s)| (*id, s)).collect();
        for change in &self.changes {
            let rev = before[&change.id].as_ref().map_or(0, |s| s.rev);
            let Some(stored) = project.stored_mut(change.id) else {
                continue;
            };
            stored.rev = rev + 1;
            stored.changed = number;
            if by_person {
                stored.fixed.extend(changed_fields(change));
            }
        }
    }
}

fn changed_fields(change: &Change) -> Vec<String> {
    let none = Map::new();
    let fields = |v: &Option<Value>| match v {
        Some(Value::Object(fields)) => fields.clone(),
        _ => none.clone(),
    };
    let (before, after) = (fields(&change.before), fields(&change.after));
    before
        .keys()
        .chain(after.keys())
        .filter(|k| before.get(*k) != after.get(*k))
        .cloned()
        .collect()
}

fn restore(project: &mut Project, before: Vec<(Id, Option<Stored>)>) {
    for (id, stored) in before {
        project.put(id, stored);
    }
}

/// Applies `ops` to `project` in memory. If this fails, the project is as it was.
///
/// `next_number` hands out ids and must never repeat one.
pub fn apply(
    project: &mut Project,
    ops: &[Op],
    next_number: impl FnMut(Kind) -> u32,
) -> Result<Applied, ChangeError> {
    let handles = assign_ids(ops, next_number)?;
    let mut batch = Batch {
        project,
        handles: handles.0,
        before: Vec::new(),
        touched: BTreeSet::new(),
        merged: BTreeMap::new(),
    };
    let result = ops
        .iter()
        .zip(handles.1)
        .enumerate()
        .try_for_each(|(index, (op, id))| {
            batch
                .run(op, id)
                .map_err(|message| ChangeError::Op { index, message })
        })
        .and_then(|()| batch.check());
    let Batch {
        project,
        handles,
        before,
        merged,
        ..
    } = batch;
    if let Err(error) = result {
        restore(project, before);
        return Err(error);
    }
    Ok(Applied {
        changes: changes(project, &before, &merged),
        handles,
        before,
    })
}

/// Puts entities back as they were before `changes`, which must be the last ones that touched them.
pub fn undo(project: &mut Project, undone: &[Change]) -> Result<Applied, ChangeError> {
    let mut batch = Batch {
        project,
        handles: BTreeMap::new(),
        before: Vec::new(),
        touched: BTreeSet::new(),
        merged: undone
            .iter()
            .filter_map(|c| Some((c.id, c.merged_into?)))
            .collect(),
    };
    let result = undone
        .iter()
        .rev()
        .try_for_each(|change| {
            let id = change.id;
            let entity = |message| ChangeError::Entity { id, message };
            if batch.project.get(id).map(Entity::to_json) != change.after {
                return Err(entity("was changed again since".to_owned()));
            }
            batch.put(id, change.before.clone()).map_err(entity)
        })
        .and_then(|()| batch.check());
    let Batch {
        project,
        before,
        merged,
        ..
    } = batch;
    if let Err(error) = result {
        restore(project, before);
        return Err(error);
    }
    Ok(Applied {
        changes: changes(project, &before, &merged),
        handles: BTreeMap::new(),
        before,
    })
}

fn changes(
    project: &Project,
    before: &[(Id, Option<Stored>)],
    merged: &BTreeMap<Id, Id>,
) -> Vec<Change> {
    before
        .iter()
        .map(|(id, before)| Change {
            id: *id,
            before: before.as_ref().map(|s| s.entity.to_json()),
            after: project.get(*id).map(Entity::to_json),
            merged_into: merged.get(id).copied(),
        })
        .filter(|c| c.before != c.after)
        .collect()
}

type Ids = (BTreeMap<String, Id>, Vec<Option<Id>>);

/// Ids first, so entities in one batch can refer to each other in any order.
fn assign_ids(ops: &[Op], mut next_number: impl FnMut(Kind) -> u32) -> Result<Ids, ChangeError> {
    let mut handles = BTreeMap::new();
    let mut created = Vec::with_capacity(ops.len());
    for (index, op) in ops.iter().enumerate() {
        let Op::Create { kind, handle, .. } = op else {
            created.push(None);
            continue;
        };
        let id = Id::new(*kind, next_number(*kind));
        created.push(Some(id));
        if let Some(handle) = handle {
            let error = |message| ChangeError::Op { index, message };
            if !is_handle(handle) {
                return Err(error(format!(
                    "`{handle}` is not a ref; use `$` followed by letters, digits, `-` or `_`"
                )));
            }
            if handles.insert(handle.clone(), id).is_some() {
                return Err(error(format!("ref `{handle}` is used twice")));
            }
        }
    }
    Ok((handles, created))
}

struct Batch<'a> {
    project: &'a mut Project,
    handles: BTreeMap<String, Id>,
    /// Every entity as it was before the batch first touched it, in that order.
    before: Vec<(Id, Option<Stored>)>,
    touched: BTreeSet<Id>,
    /// What was merged, and into what.
    merged: BTreeMap<Id, Id>,
}

impl Batch<'_> {
    fn run(&mut self, op: &Op, created: Option<Id>) -> Result<(), String> {
        match op {
            Op::Create { data, .. } => {
                let id = created.expect("every create has an id");
                let body = resolve(Value::Object(data.clone()), &self.handles)?;
                self.put(id, Some(body))
            }
            Op::Update { id, set, add, rev } => {
                let id = resolve_id(id, &self.handles)?;
                let mut body = current(self.project, id)?;
                self.at_revision(id, *rev)?;
                let set = resolve(Value::Object(set.clone()), &self.handles)?;
                let add = resolve(Value::Object(add.clone()), &self.handles)?;
                patch(&mut body, set, add)?;
                self.put(id, Some(body))
            }
            Op::Delete { id, rev } => {
                let id = resolve_id(id, &self.handles)?;
                current(self.project, id)?;
                self.at_revision(id, *rev)?;
                self.put(id, None)
            }
            Op::Merge { id, into, rev } => {
                let id = resolve_id(id, &self.handles)?;
                let into = resolve_id(into, &self.handles)?;
                self.at_revision(id, *rev)?;
                self.merge(id, into)
            }
        }
    }

    fn at_revision(&self, id: Id, expected: Option<u32>) -> Result<(), String> {
        let actual = self.project.revision(id);
        match expected.filter(|expected| *expected != actual) {
            Some(expected) => Err(format!(
                "{id} is at revision {actual}, not {expected}: somebody changed it. Read it again"
            )),
            None => Ok(()),
        }
    }

    fn put(&mut self, id: Id, body: Option<Value>) -> Result<(), String> {
        let entity = body
            .map(|body| {
                let entity =
                    Entity::from_json(id.kind, body).map_err(|e| format!("{}: {e}", id.kind))?;
                match entity.problem() {
                    Some(problem) => Err(format!("{}: {problem}", id.kind)),
                    None => Ok(entity),
                }
            })
            .transpose()?;
        if self.touched.insert(id) {
            self.before.push((id, self.project.stored(id).cloned()));
        }
        match entity {
            Some(entity) => self.project.set(id, entity),
            None => self.project.remove(id),
        }
        Ok(())
    }

    fn merge(&mut self, id: Id, into: Id) -> Result<(), String> {
        if id == into {
            return Err(format!("{id} cannot be merged into itself"));
        }
        let merged = match (
            self.project.get(id).cloned(),
            self.project.get(into).cloned(),
        ) {
            (None, _) => return Err(format!("{id} does not exist")),
            (_, None) => return Err(format!("{into} does not exist")),
            (Some(Entity::Person(from)), Some(Entity::Person(mut to))) => {
                if from.visible_to != to.visible_to {
                    return Err(format!(
                        "{id} and {into} are visible to different people; give both the same `visible_to` first"
                    ));
                }
                to.variants.extend([from.name]);
                to.variants.extend(from.variants);
                tidy(&mut to.variants, &to.name);
                if to.sex == crate::model::Sex::Unknown {
                    to.sex = from.sex;
                }
                to.living = to.living.or(from.living);
                append(&mut to.note, &from.note);
                Entity::Person(to)
            }
            (Some(Entity::Place(from)), Some(Entity::Place(mut to))) => {
                to.variants.extend([from.name]);
                to.variants.extend(from.variants);
                tidy(&mut to.variants, &to.name);
                to.at = to.at.or(from.at);
                to.within = to.within.or(from.within).filter(|within| *within != into);
                append(&mut to.note, &from.note);
                Entity::Place(to)
            }
            _ => return Err("only two people or two places can be merged".to_owned()),
        };
        self.put(into, Some(merged.to_json()))?;
        let referrers: Vec<Id> = self.project.referrers(id).collect();
        for from in referrers {
            if self.project.claim(from).is_some_and(|c| {
                c.kind != ClaimKind::Parent && c.other.is_some() && {
                    let ends = [Some(c.person), c.other];
                    ends.contains(&Some(id)) && ends.contains(&Some(into))
                }
            }) {
                return Err(format!(
                    "{from} says that {id} and {into} are two people; delete it in the same batch before the merge"
                ));
            }
            let mut body = current(self.project, from)?;
            for reference in self.references_to(from, id) {
                redirect(&mut body[reference], id, into);
            }
            self.put(from, Some(body))
                .map_err(|e| format!("{from} would no longer be valid: {e}"))?;
        }
        self.merged.insert(id, into);
        self.put(id, None)
    }

    fn references_to(&self, from: Id, id: Id) -> Vec<&'static str> {
        let references = self.project.get(from).map(Entity::references);
        let mut fields: Vec<_> = references
            .into_iter()
            .flatten()
            .filter(|r| r.id == id)
            .map(|r| r.field)
            .collect();
        fields.dedup();
        fields
    }

    /// Rules between entities. Only what the batch touched can have broken one.
    fn check(&self) -> Result<(), ChangeError> {
        let project = &*self.project;
        let own_ancestor = |id| {
            Err(ChangeError::Entity {
                id,
                message: "would be their own ancestor".to_owned(),
            })
        };
        let mut children = Vec::new();
        for (id, before) in &self.before {
            let id = *id;
            let error = |message| Err(ChangeError::Entity { id, message });
            let Some(entity) = project.get(id) else {
                if let Some(from) = project.referrers(id).next() {
                    let field = self.references_to(from, id).first().copied().unwrap_or("?");
                    return Err(ChangeError::Entity {
                        id: from,
                        message: format!(
                            "`{field}` refers to {id}, which would not exist any more"
                        ),
                    });
                }
                if before.is_some() && project.root == Some(id) {
                    return error(
                        "is the person the research starts from; choose another root first, or merge the other one into it"
                            .to_owned(),
                    );
                }
                continue;
            };
            for r in entity.references() {
                if r.id.kind != r.kind {
                    return error(format!(
                        "`{}` must be a {}, but {} is a {}",
                        r.field, r.kind, r.id, r.id.kind
                    ));
                }
                if project.get(r.id).is_none() {
                    return error(format!(
                        "`{}` refers to {}, which does not exist",
                        r.field, r.id
                    ));
                }
            }
            if let Entity::Claim(c) = entity {
                // A refuted link is worth keeping, even an impossible one.
                let believed =
                    c.kind == ClaimKind::Parent && c.certainty != crate::model::Certainty::Refuted;
                let parent = c.other.filter(|_| believed);
                if parent.is_some() && c.parentage.is_birth() {
                    children.push(c.person);
                } else if parent.is_some_and(|p| project.ancestors(p).contains_key(&c.person)) {
                    return own_ancestor(c.person);
                }
            }
            if id.kind == Kind::Place && project.place_contains_itself(id) {
                return error("would lie within itself".to_owned());
            }
        }
        project.own_ancestor(children).map_or(Ok(()), own_ancestor)
    }
}

fn tidy(variants: &mut Vec<String>, name: &str) {
    let mut seen = BTreeSet::from([name.to_owned()]);
    variants.retain(|v| seen.insert(v.clone()));
}

fn append(note: &mut String, more: &str) {
    if !note.is_empty() && !more.is_empty() {
        note.push('\n');
    }
    note.push_str(more);
}

/// Replaces an id in one field, wherever it stands in it, and drops repetitions in lists.
fn redirect(value: &mut Value, from: Id, into: Id) {
    match value {
        Value::String(s) if *s == from.to_string() => *s = into.to_string(),
        Value::String(s) => cite::replace(s, from, into),
        Value::Array(items) => {
            for item in items.iter_mut() {
                redirect(item, from, into);
            }
            let mut seen: Vec<Value> = Vec::new();
            items.retain(|item| {
                let new = !seen.contains(item);
                seen.push(item.clone());
                new
            });
        }
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|field| redirect(field, from, into)),
        _ => {}
    }
}

/// Whether an operation lets everybody see something.
pub fn publishes(op: &Op) -> bool {
    let public = |fields: &Map<String, Value>| {
        let groups = fields.get("visible_to").and_then(Value::as_array);
        groups.is_some_and(|groups| groups.iter().any(|group| group == PUBLIC))
    };
    match op {
        Op::Create { data, .. } => public(data),
        Op::Update { set, add, .. } => public(set) || public(add),
        Op::Delete { .. } | Op::Merge { .. } => false,
    }
}

/// Splits a batch by an agent into what it may do and what it can only suggest, because a person wrote or
/// corrected it or has to decide it. Adding to a list takes nothing away and is allowed, except to those
/// who may see it.
///
/// Each part comes with the positions its operations had in the batch, for [`ChangeError::in_batch`].
pub fn split(project: &Project, ops: Vec<Op>) -> [(Vec<usize>, Vec<Op>); 2] {
    let (direct, suggested) = ops.into_iter().enumerate().partition(|(_, op)| {
        let id = |text: &str| text.parse::<Id>().ok();
        let fixed = |id: Option<Id>| project.stored(id?).filter(|s| !s.fixed.is_empty());
        match op {
            Op::Create { .. } => true,
            Op::Update { .. } if publishes(op) => false,
            Op::Update {
                id: text, set, add, ..
            } => fixed(id(text)).is_none_or(|stored| {
                let body = stored.entity.to_json();
                let shows = add.contains_key("visible_to") && stored.fixed.contains("visible_to");
                !shows
                    && set.iter().all(|(k, v)| {
                        !stored.fixed.contains(k) || body.get(k).unwrap_or(&Value::Null) == v
                    })
            }),
            Op::Delete { id: text, .. } => fixed(id(text)).is_none(),
            // It changes both entities and everything that refers to the first.
            Op::Merge { id: text, into, .. } => {
                let from = id(text);
                let moved = from.into_iter().flat_map(|id| project.referrers(id));
                [from, id(into)]
                    .into_iter()
                    .chain(moved.map(Some))
                    .all(|id| fixed(id).is_none())
            }
        }
    });
    [direct, suggested].map(|part: Vec<(usize, Op)>| part.into_iter().unzip())
}

/// The same operations with real ids instead of refs, tied to the revisions they were made for.
pub fn pin(
    project: &Project,
    ops: &[Op],
    handles: &BTreeMap<String, Id>,
) -> Result<Vec<Op>, ChangeError> {
    let object = |fields: &Map<String, Value>| -> Result<Map<String, Value>, String> {
        match resolve(Value::Object(fields.clone()), handles)? {
            Value::Object(fields) => Ok(fields),
            _ => unreachable!("an object stays an object"),
        }
    };
    let entity = |id: &str| -> Result<(String, Option<u32>), String> {
        let id = resolve_id(id, handles)?;
        Ok((id.to_string(), Some(project.revision(id))))
    };
    let pinned = |op: &Op| -> Result<Op, String> {
        Ok(match op {
            Op::Create { .. } => op.clone(),
            Op::Update { id, set, add, .. } => {
                let (id, rev) = entity(id)?;
                let (set, add) = (object(set)?, object(add)?);
                Op::Update { id, set, add, rev }
            }
            Op::Delete { id, .. } => {
                let (id, rev) = entity(id)?;
                Op::Delete { id, rev }
            }
            Op::Merge { id, into, .. } => {
                let (id, rev) = entity(id)?;
                let (into, _) = entity(into)?;
                Op::Merge { id, into, rev }
            }
        })
    };
    ops.iter()
        .enumerate()
        .map(|(index, op)| pinned(op).map_err(|message| ChangeError::Op { index, message }))
        .collect()
}

fn current(project: &Project, id: Id) -> Result<Value, String> {
    project
        .get(id)
        .map(Entity::to_json)
        .ok_or_else(|| format!("{id} does not exist"))
}

fn is_handle(s: &str) -> bool {
    s.strip_prefix('$').is_some_and(|name| {
        !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

fn resolve_id(text: &str, handles: &BTreeMap<String, Id>) -> Result<Id, String> {
    if text.starts_with('$') {
        return handles
            .get(text)
            .copied()
            .ok_or_else(|| format!("unknown ref `{text}`"));
    }
    text.parse().map_err(|e: crate::id::IdError| e.to_string())
}

/// Replaces refs by the ids they stand for: strings that are exactly a ref, and citations in text.
fn resolve(value: Value, handles: &BTreeMap<String, Id>) -> Result<Value, String> {
    Ok(match value {
        Value::String(s) if is_handle(&s) => Value::String(resolve_id(&s, handles)?.to_string()),
        Value::String(s) if s.contains('$') => Value::String(resolve_citations(
            &resolve_citations(&s, '[', ']', handles),
            '(',
            ')',
            handles,
        )),
        Value::Array(items) => items
            .into_iter()
            .map(|v| resolve(v, handles))
            .collect::<Result<_, _>>()?,
        Value::Object(fields) => Value::Object(
            fields
                .into_iter()
                .map(|(k, v)| Ok((k, resolve(v, handles)?)))
                .collect::<Result<_, String>>()?,
        ),
        other => other,
    })
}

/// Replaces the refs between brackets that hold nothing but refs and ids, such as `[$entry, S3]`.
fn resolve_citations(
    text: &str,
    open: char,
    close: char,
    handles: &BTreeMap<String, Id>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(open) {
        out.push_str(before);
        out.push(open);
        rest = after;
        // Up to the next bracket only, or a text full of them would take quadratic time.
        let Some(end) = after.find([open, close]) else {
            break;
        };
        let (inside, tail) = after.split_at(end);
        let Some(tail) = tail.strip_prefix(close) else {
            continue;
        };
        let ids: Result<Vec<Id>, String> = inside
            .split(',')
            .map(|part| resolve_id(part.trim(), handles))
            .collect();
        if let Ok(ids) = ids {
            let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
            out.push_str(&ids.join(", "));
            out.push(close);
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

fn patch(body: &mut Value, set: Value, add: Value) -> Result<(), String> {
    let (Value::Object(body), Value::Object(set), Value::Object(add)) = (body, set, add) else {
        unreachable!("entities and patches are objects");
    };
    for (field, value) in set {
        if value.is_null() {
            body.remove(&field);
        } else {
            body.insert(field, value);
        }
    }
    for (field, value) in add {
        let Value::Array(items) = value else {
            return Err(format!("`add.{field}` must be a list of items to append"));
        };
        // An empty list is not stored, so the field may be missing.
        let list = body
            .entry(field.clone())
            .or_insert_with(|| Value::Array(Vec::new()));
        let Value::Array(list) = list else {
            return Err(format!("`{field}` is not a list; use `set`"));
        };
        for item in items {
            if !list.contains(&item) {
                list.push(item);
            }
        }
    }
    Ok(())
}
