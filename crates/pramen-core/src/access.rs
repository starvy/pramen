//! Who may see what.
//!
//! There is one door: an interface asks the engine for the project *as seen by* a [`Viewer`] and gets a
//! project in which the rest does not exist. Search, checks, stories and exports work on that project, so
//! none of them can forget to ask. Free text is the limit: the names of a hidden person are noticed there,
//! but not "the miller's youngest", so notes about hidden people belong to those people.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::{
    Entity, Id, Kind, Project, cite,
    living::LIFETIME,
    mention::{Names, words},
    model::{Certainty, Claim, ClaimKind, Parentage, Person, Record},
};

/// The group everybody belongs to, also people who open a published website.
pub const PUBLIC: &str = "public";

/// The group of whoever belongs to the family. What is limited to it is not published, though a website may
/// say that the family has it.
pub const FAMILY: &str = "family";

/// On whose behalf something is read. An agent has the rights of the person it works for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Viewer {
    /// Sees everything and is the only one who can write.
    #[default]
    Owner,
    /// Sees what is not limited, and what is limited to one of their groups.
    Member { groups: BTreeSet<String> },
    /// Anybody at all, for whatever is published. Whoever may still be alive in `year`, the current one, is
    /// private, and so are files and letters, until [`PUBLIC`] is among those who may see them.
    Public { year: i32 },
}

impl Viewer {
    /// Whether an entity is meant for the viewer, going by itself alone.
    fn sees(&self, entity: &Entity) -> bool {
        let Some(audience) = entity.visible_to() else {
            return match (self, entity) {
                (Self::Public { .. }, Entity::File(_) | Entity::Request(_)) => false,
                // Shown with the question it belongs to.
                (Self::Public { .. }, Entity::Lookup(lookup)) => lookup.question.is_some(),
                _ => true,
            };
        };
        let member = |group: &String| match self {
            Self::Owner => true,
            Self::Member { groups } => groups.contains(group),
            Self::Public { .. } => false,
        };
        *self == Self::Owner || audience.iter().any(|g| g == PUBLIC || member(g))
    }
}

impl Entity {
    /// Whether it stays in the family.
    fn is_kept(&self) -> bool {
        self.visible_to()
            .is_some_and(|groups| groups.iter().any(|g| g == FAMILY))
            && !self.is_published()
    }

    /// Whether the owner decided that everybody may see it, rather than nobody having limited it.
    pub fn is_published(&self) -> bool {
        self.visible_to()
            .is_some_and(|groups| groups.iter().any(|g| g == PUBLIC))
    }
}

impl Project {
    /// The part of the project a viewer may know about.
    ///
    /// What depends on something hidden is hidden too: a birth of a hidden person, a photo they are on, a
    /// story that cites them, and what was read from a document that is limited to others. Only supporting
    /// evidence is dropped quietly, because the claim still stands.
    ///
    /// For the public, a person who may be alive stays as a [`Person`] without a name if the tree would fall
    /// apart without them, with nothing but bare links to parents.
    #[must_use]
    pub fn seen_by(&self, viewer: &Viewer) -> Self {
        if *viewer == Viewer::Owner {
            return self.clone();
        }
        let private = self.private(viewer);
        let secrets = Secrets::new(self, viewer);
        let hidden = self.hidden(viewer, &secrets);
        let mut seen = self.clone();
        for id in hidden.keys() {
            seen.remove(*id);
        }
        let left: Vec<Id> = seen.iter().map(|(id, _)| id).collect();
        for id in left {
            if let Some(entity) = seen.entity_mut(id) {
                entity.forget(&hidden);
                if entity
                    .note()
                    .is_some_and(|note| secrets.betrayed_by(id, entity, note).is_some())
                {
                    entity.clear_note();
                }
                let before = entity.to_json();
                let mut body = before.clone();
                redact(&mut body, &hidden);
                if body != before {
                    *entity = Entity::from_json(id.kind, body).expect("only words were taken out");
                }
            }
        }
        if !secrets.names.found_in(&self.title).is_empty() {
            seen.title.clear();
        }
        seen.reindex();
        self.connect(&mut seen, viewer, &private);
        seen.root = self.root.filter(|root| seen.person(*root).is_some());
        seen
    }

    /// Everything the viewer does not get to see, and what it is hidden for: itself, or something it
    /// depends on or names.
    pub fn hidden_from(&self, viewer: &Viewer) -> BTreeMap<Id, Id> {
        self.hidden(viewer, &Secrets::new(self, viewer))
    }

    /// Claims the viewer sees without any record, although the family has one that it keeps for itself.
    /// Nothing is said about the record, and nothing about what is limited to somebody else.
    pub fn kept_by_family(&self, viewer: &Viewer) -> BTreeSet<Id> {
        let hidden = self.hidden_from(viewer);
        let private = self.private(viewer);
        let kept = |id: &Id| {
            let (Some(entity), Some(record)) = (self.get(*id), self.record(*id)) else {
                return false;
            };
            // Its own limit comes before that of the document it was read from.
            if entity.visible_to().is_some() {
                return entity.is_kept();
            }
            let mut papers = self.limiting(record, viewer);
            papers.any(|file| self.get(file).is_some_and(Entity::is_kept))
        };
        self.claims()
            .filter(|(id, _)| !hidden.contains_key(id))
            .filter(|(_, c)| {
                let nameless = private.contains(&c.person)
                    || c.other.is_some_and(|other| private.contains(&other));
                !nameless
                    && c.records.iter().all(|id| hidden.contains_key(id))
                    && c.records.iter().any(kept)
            })
            .map(|(id, _)| id)
            .collect()
    }

    /// The documents a record was read from that are expressly limited to others than the viewer. One that
    /// nobody has decided about is not among them: its picture is left out, its words are not.
    fn limiting<'a>(
        &'a self,
        record: &'a Record,
        viewer: &'a Viewer,
    ) -> impl Iterator<Item = Id> + 'a {
        let files = record.parts.iter().filter_map(|part| part.file);
        files.filter(|id| {
            self.get(*id)
                .is_some_and(|file| file.visible_to().is_some() && !viewer.sees(file))
        })
    }

    /// People who are hidden only because they may be alive.
    pub fn private(&self, viewer: &Viewer) -> BTreeSet<Id> {
        let Viewer::Public { year } = viewer else {
            return BTreeSet::new();
        };
        let mut living = self.living(*year);
        living.retain(|id| self.person(*id).is_some_and(|p| p.visible_to.is_none()));
        living
    }

    /// Every name somebody is known under, also a married one.
    pub fn names_of(&self, id: Id) -> Vec<&str> {
        let mut names = Vec::new();
        if let Some(person) = self.person(id) {
            names.extend([&*person.name, &*person.given, &*person.surname]);
            names.extend(person.variants.iter().map(String::as_str));
        }
        let claims = self.claims_about(id).into_iter();
        names.extend(
            claims
                .filter(|(_, c)| c.kind == ClaimKind::Name && c.certainty != Certainty::Refuted)
                .map(|(_, c)| c.value.as_str()),
        );
        names
    }

    fn hidden(&self, viewer: &Viewer, secrets: &Secrets) -> BTreeMap<Id, Id> {
        let mut hidden: BTreeMap<Id, Id> = self
            .iter()
            .filter(|(id, entity)| secrets.people.contains(id) || !viewer.sees(entity))
            .map(|(id, _)| (id, id))
            .collect();
        for (id, record) in self.records() {
            if let Some(file) = self.limiting(record, viewer).next() {
                hidden.entry(id).or_insert(file);
            }
        }
        for (id, entity) in self.iter() {
            // A person is not hidden for being called like another, and a note can be left out.
            if id.kind == Kind::Person || hidden.contains_key(&id) {
                continue;
            }
            let mut body = entity.to_json();
            if let Value::Object(fields) = &mut body {
                fields.remove("note");
            }
            let mut text = String::new();
            collect(&body, &mut text);
            if let Some(person) = secrets.betrayed_by(id, entity, &text) {
                hidden.insert(id, person);
            }
        }
        let mut open: Vec<Id> = hidden.keys().copied().collect();
        while let Some(id) = open.pop() {
            for from in self.referrers(id) {
                let depends = self
                    .get(from)
                    .is_some_and(|e| e.references().iter().any(|r| r.id == id && !r.evidence));
                if depends && !hidden.contains_key(&from) {
                    hidden.insert(from, id);
                    open.push(from);
                }
            }
        }
        // A village or register that only serves what is hidden would give it away.
        loop {
            let idle: Vec<(Id, Id)> = self
                .iter()
                .filter(|(id, _)| matches!(id.kind, Kind::Place | Kind::Source))
                .filter(|(id, _)| !hidden.contains_key(id))
                .filter_map(|(id, _)| {
                    let first = self.referrers(id).next()?;
                    let idle = self.referrers(id).all(|from| hidden.contains_key(&from));
                    idle.then_some((id, first))
                })
                .collect();
            if idle.is_empty() {
                return hidden;
            }
            hidden.extend(idle);
        }
    }

    /// Puts nameless people in the place of the private ones that visible people descend from.
    fn connect(&self, seen: &mut Self, viewer: &Viewer, private: &BTreeSet<Id>) {
        let mut open: Vec<Id> = seen.persons().map(|(id, _)| id).collect();
        if let Some(root) = self.root.filter(|root| private.contains(root)) {
            open.push(root);
        }
        let mut done = BTreeSet::new();
        while let Some(child) = open.pop() {
            if !done.insert(child) {
                continue;
            }
            if private.contains(&child) {
                let nobody = Person {
                    living: Some(true),
                    ..Person::default()
                };
                seen.set(child, Entity::Person(nobody));
            }
            for (parent, claim) in self.likeliest_parents(child) {
                let blank = private.contains(&child) || private.contains(&parent);
                let shown = private.contains(&parent) || seen.person(parent).is_some();
                let allowed = self.get(claim).is_some_and(|c| viewer.sees(c));
                if !(blank && shown && allowed) {
                    continue;
                }
                let link = Claim {
                    person: child,
                    kind: ClaimKind::Parent,
                    other: Some(parent),
                    value: String::new(),
                    date: None,
                    place: None,
                    house: String::new(),
                    parentage: Parentage::Birth,
                    name_type: None,
                    // Says nothing: doubts about the parents of the living are nobody's business.
                    certainty: Certainty::Certain,
                    records: Vec::new(),
                    note: String::new(),
                    visible_to: None,
                };
                seen.set(claim, Entity::Claim(link));
                open.push(parent);
            }
        }
    }

    /// One parent by birth of each sex, the most certain, with the claim.
    fn likeliest_parents(&self, child: Id) -> Vec<(Id, Id)> {
        let mut parents = self.birth_parents(child);
        parents.sort_by_key(|(id, _, certainty)| (std::cmp::Reverse(*certainty), *id));
        let mut sexes = Vec::new();
        parents.retain(|(id, _, _)| {
            let sex = self.person(*id).map(|p| p.sex);
            let new = !sexes.contains(&sex);
            sexes.push(sex);
            new
        });
        parents
            .into_iter()
            .map(|(id, claim, _)| (id, claim))
            .take(2)
            .collect()
    }
}

/// The people who are hidden, and how to recognise them in a text.
struct Secrets {
    people: BTreeSet<Id>,
    names: Names,
    /// Visible people who share the name of a hidden one.
    namesakes: BTreeMap<Id, BTreeSet<Id>>,
    /// Whoever was born by then, and whatever is that old, has nothing to do with the living.
    long_ago: Option<(i32, BTreeMap<Id, i32>)>,
}

impl Secrets {
    fn new(project: &Project, viewer: &Viewer) -> Self {
        let mut people = project.private(viewer);
        let limited = project
            .persons()
            .filter(|(id, _)| project.get(*id).is_some_and(|entity| !viewer.sees(entity)));
        people.extend(limited.map(|(id, _)| id));
        let mut names = Names::default();
        for id in &people {
            names.add(*id, project.names_of(*id));
        }
        let mut namesakes: BTreeMap<Id, BTreeSet<Id>> = BTreeMap::new();
        if !people.is_empty() {
            for (id, _) in project.persons().filter(|(id, _)| !people.contains(id)) {
                for name in project.names_of(id) {
                    for hidden in names.found_in(name) {
                        namesakes.entry(hidden).or_default().insert(id);
                    }
                }
            }
        }
        let long_ago = match viewer {
            Viewer::Public { year } => Some((year - LIFETIME, project.born_by())),
            _ => None,
        };
        Self {
            people,
            names,
            namesakes,
            long_ago,
        }
    }

    /// A hidden person that `text`, a part of `entity`, names. If a visible person has the same name, they
    /// are meant where the entity is linked to them or is too old to concern the living.
    fn betrayed_by(&self, id: Id, entity: &Entity, text: &str) -> Option<Id> {
        let named = self.names.found_in(text);
        if named.is_empty() {
            return None;
        }
        let mut linked: Vec<Id> = entity.references().iter().map(|r| r.id).collect();
        linked.push(id);
        linked.retain(|id| id.kind == Kind::Person);
        let old = self.is_old(entity, &linked);
        named.into_iter().find(|hidden| {
            let Some(namesakes) = self.namesakes.get(hidden) else {
                return true;
            };
            let unidentified = matches!(entity, Entity::Record(r) if r.people.iter().any(|m|
                m.person.is_none() && self.names.found_in(&m.name).contains(hidden)));
            let other = linked.iter().any(|id| namesakes.contains(id)) && !unidentified;
            // Only the living are of our time; somebody else may be hidden for another reason.
            let recent = self.long_ago.as_ref().is_some_and(|(limit, born_by)| {
                born_by.get(hidden).is_none_or(|year| year > limit)
            });
            !(other || old && recent)
        })
    }

    fn is_old(&self, entity: &Entity, people: &[Id]) -> bool {
        let Some((limit, born_by)) = &self.long_ago else {
            return false;
        };
        let date = match entity {
            Entity::Record(r) => r.date,
            Entity::Source(s) => s.date,
            Entity::File(f) => f.date,
            _ => None,
        };
        match date {
            Some(date) => date.latest().is_some_and(|latest| latest.0 <= *limit),
            None => {
                !people.is_empty()
                    && people
                        .iter()
                        .all(|id| born_by.get(id).is_some_and(|year| year <= limit))
            }
        }
    }
}

/// All strings in `value`, one after the other.
pub fn collect(value: &Value, text: &mut String) {
    match value {
        Value::String(s) => {
            text.push_str(s);
            text.push('\n');
        }
        Value::Array(items) => items.iter().for_each(|item| collect(item, text)),
        Value::Object(fields) => fields.values().for_each(|field| collect(field, text)),
        _ => {}
    }
}

/// Takes the ids of hidden things out of running text.
fn redact(value: &mut Value, hidden: &BTreeMap<Id, Id>) {
    let is_hidden = |word: &str| word.parse().is_ok_and(|id: Id| hidden.contains_key(&id));
    match value {
        Value::String(s) if s.parse::<Id>().is_err() && words(s).any(is_hidden) => {
            cite::remove(s, |id| hidden.contains_key(&id));
            // Outside a citation the sentence needs something in its place.
            *s = s
                .split_inclusive(|c: char| !c.is_alphanumeric())
                .map(|piece| {
                    let word = piece.trim_end_matches(|c: char| !c.is_alphanumeric());
                    let shown = if is_hidden(word) { "…" } else { word };
                    [shown, &piece[word.len()..]].concat()
                })
                .collect();
        }
        Value::Array(items) => items.iter_mut().for_each(|item| redact(item, hidden)),
        Value::Object(fields) => fields.values_mut().for_each(|field| redact(field, hidden)),
        _ => {}
    }
}
