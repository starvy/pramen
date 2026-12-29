//! A whole project in memory, and the questions one asks about a family.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    Entity, Id, Kind,
    model::{
        Certainty, Claim, ClaimKind, File, Lookup, Person, Place, Question, Record, Request,
        Source, Story,
    },
};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Project {
    pub title: String,
    /// The person the research starts from.
    pub root: Option<Id>,
    entities: BTreeMap<Id, Stored>,
    /// Who points to an entity. Every question about a family goes through this, so it stays fast in
    /// large trees.
    referrers: BTreeMap<Id, BTreeSet<Id>>,
}

/// An entity with what the project knows about its past.
#[derive(Debug, Clone, PartialEq)]
pub struct Stored {
    pub entity: Entity,
    /// How often it was changed, starting with 1.
    pub rev: u32,
    /// The change set that last touched it.
    pub changed: u32,
    /// Fields a person wrote or corrected. Agents can only suggest to change them.
    pub fixed: BTreeSet<String>,
}

/// The project as plain data, for export and for the web UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Export {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<Id>,
    pub entities: BTreeMap<Id, serde_json::Value>,
    /// How often each entity was changed and which change set did it last, to tell what is out of date.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub revisions: BTreeMap<Id, [u32; 2]>,
}

macro_rules! typed {
    ($one:ident, $all:ident, $variant:ident) => {
        pub fn $one(&self, id: Id) -> Option<&$variant> {
            match self.get(id) {
                Some(Entity::$variant(e)) => Some(e),
                _ => None,
            }
        }

        pub fn $all(&self) -> impl Iterator<Item = (Id, &$variant)> {
            self.of_kind(Kind::$variant).filter_map(|(id, e)| match e {
                Entity::$variant(e) => Some((id, e)),
                _ => None,
            })
        }
    };
}

impl Project {
    typed!(person, persons, Person);
    typed!(source, sources, Source);
    typed!(record, records, Record);
    typed!(claim, claims, Claim);
    typed!(lookup, lookups, Lookup);
    typed!(question, questions, Question);
    typed!(place, places, Place);
    typed!(file, files, File);
    typed!(story, stories, Story);
    typed!(request, requests, Request);

    pub fn new(title: String, root: Option<Id>) -> Self {
        Self {
            title,
            root,
            entities: BTreeMap::new(),
            referrers: BTreeMap::new(),
        }
    }

    pub fn get(&self, id: Id) -> Option<&Entity> {
        self.entities.get(&id).map(|s| &s.entity)
    }

    pub fn stored(&self, id: Id) -> Option<&Stored> {
        self.entities.get(&id)
    }

    /// How often the entity was changed; 0 if it does not exist.
    pub fn revision(&self, id: Id) -> u32 {
        self.entities.get(&id).map_or(0, |s| s.rev)
    }

    pub fn iter(&self) -> impl Iterator<Item = (Id, &Entity)> {
        self.entities.iter().map(|(id, s)| (*id, &s.entity))
    }

    fn of_kind(&self, kind: Kind) -> impl Iterator<Item = (Id, &Entity)> {
        self.entities
            .range(Id::new(kind, 0)..=Id::new(kind, u32::MAX))
            .map(|(id, s)| (*id, &s.entity))
    }

    pub fn count(&self, kind: Kind) -> usize {
        self.of_kind(kind).count()
    }

    /// Puts an entity in place, or with `None` removes it.
    pub fn put(&mut self, id: Id, stored: Option<Stored>) {
        if let Some(old) = self.entities.remove(&id) {
            for reference in old.entity.references() {
                if let Some(from) = self.referrers.get_mut(&reference.id) {
                    from.remove(&id);
                    if from.is_empty() {
                        self.referrers.remove(&reference.id);
                    }
                }
            }
        }
        if let Some(new) = stored {
            debug_assert_eq!(id.kind, new.entity.kind());
            for reference in new.entity.references() {
                self.referrers.entry(reference.id).or_default().insert(id);
            }
            self.entities.insert(id, new);
        }
    }

    /// Replaces the content of an entity; its past is settled when the change is complete.
    pub(crate) fn set(&mut self, id: Id, entity: Entity) {
        let past = self.entities.get(&id).cloned();
        self.put(
            id,
            Some(match past {
                Some(past) => Stored { entity, ..past },
                None => Stored {
                    entity,
                    rev: 0,
                    changed: 0,
                    fixed: BTreeSet::new(),
                },
            }),
        );
    }

    pub(crate) fn remove(&mut self, id: Id) {
        self.put(id, None);
    }

    pub(crate) fn stored_mut(&mut self, id: Id) -> Option<&mut Stored> {
        self.entities.get_mut(&id)
    }

    /// For changes that leave the index wrong until [`Self::reindex`].
    pub(crate) fn entity_mut(&mut self, id: Id) -> Option<&mut Entity> {
        self.entities.get_mut(&id).map(|s| &mut s.entity)
    }

    pub(crate) fn reindex(&mut self) {
        self.referrers.clear();
        for (id, stored) in &self.entities {
            for reference in stored.entity.references() {
                self.referrers.entry(reference.id).or_default().insert(*id);
            }
        }
    }

    /// Everything that points to `id`.
    pub fn referrers(&self, id: Id) -> impl Iterator<Item = Id> {
        self.referrers.get(&id).into_iter().flatten().copied()
    }

    fn claims_pointing_to(&self, id: Id) -> impl Iterator<Item = (Id, &Claim)> {
        self.referrers(id)
            .filter_map(|from| Some((from, self.claim(from)?)))
    }

    /// Claims in which the person is on either side, in order of kind, then best first, then by date.
    pub fn claims_about(&self, person: Id) -> Vec<(Id, &Claim)> {
        let mut claims: Vec<_> = self.claims_pointing_to(person).collect();
        claims.sort_by_key(|(id, c)| {
            (
                c.kind,
                std::cmp::Reverse(c.certainty),
                c.date.map(crate::HistoricalDate::sort_key),
                *id,
            )
        });
        claims
    }

    /// What a story cites that is no longer as it was when the story was written or last checked: the
    /// entity itself was changed, or a claim resting on it was corrected.
    pub fn outdated(&self, story: Id) -> Vec<Id> {
        let (Some(stored), Some(body)) = (self.stored(story), self.story(story)) else {
            return Vec::new();
        };
        let seen = stored.changed.max(body.checked.unwrap_or(0));
        let later = |id: Id| self.stored(id).is_some_and(|s| s.changed > seen);
        let mut cited: Vec<Id> = stored.entity.references().iter().map(|r| r.id).collect();
        cited.sort_unstable();
        cited.dedup();
        cited.retain(|id| {
            later(*id)
                || self
                    .claims_pointing_to(*id)
                    .any(|(claim, _)| self.revision(claim) > 1 && later(claim))
        });
        cited
    }

    /// The best claim of a kind that is not refuted.
    pub fn best(&self, person: Id, kind: ClaimKind) -> Option<(Id, &Claim)> {
        self.claims_about(person)
            .into_iter()
            .filter(|(_, c)| c.kind == kind && c.person == person)
            .find(|(_, c)| c.certainty != Certainty::Refuted)
    }

    /// Believed links of a kind at `person`, as `(claim, person, other, claim body)`.
    fn links(&self, person: Id, kind: ClaimKind) -> impl Iterator<Item = (Id, Id, Id, &Claim)> {
        self.claims_pointing_to(person)
            .filter(move |(_, c)| c.kind == kind && c.certainty != Certainty::Refuted)
            .filter_map(|(id, c)| Some((id, c.person, c.other?, c)))
    }

    /// Parents as `(parent, claim, certainty)`, also adoptive, step and foster ones; refuted ones are left
    /// out.
    pub fn parents(&self, child: Id) -> Vec<(Id, Id, Certainty)> {
        self.links(child, ClaimKind::Parent)
            .filter(|(_, c, _, _)| *c == child)
            .map(|(claim, _, parent, c)| (parent, claim, c.certainty))
            .collect()
    }

    /// Parents by birth, like [`Self::parents`].
    pub fn birth_parents(&self, child: Id) -> Vec<(Id, Id, Certainty)> {
        let mut parents = self.parents(child);
        parents.retain(|(_, claim, _)| self.claim(*claim).is_some_and(|c| c.parentage.is_birth()));
        parents
    }

    /// Children as `(child, claim, certainty)`, oldest first.
    pub fn children(&self, parent: Id) -> Vec<(Id, Id, Certainty)> {
        let mut children: Vec<_> = self
            .links(parent, ClaimKind::Parent)
            .filter(|(_, _, p, _)| *p == parent)
            .map(|(claim, child, _, c)| (child, claim, c.certainty))
            .collect();
        children.sort_by_key(|(id, _, _)| self.born(*id).map(crate::HistoricalDate::sort_key));
        children
    }

    /// Spouses and the other parents by birth of the same children.
    pub fn partners(&self, person: Id) -> BTreeSet<Id> {
        let stated = [ClaimKind::Partner, ClaimKind::Marriage, ClaimKind::Divorce]
            .into_iter()
            .flat_map(|kind| self.links(person, kind))
            .map(|(_, a, b, _)| if a == person { b } else { a });
        let co_parents = self
            .children(person)
            .into_iter()
            .map(|(child, _, _)| self.birth_parents(child))
            .filter(|parents| parents.iter().any(|(p, _, _)| *p == person))
            .flatten()
            .map(|(parent, _, _)| parent)
            .filter(|parent| *parent != person);
        stated.chain(co_parents).collect()
    }

    /// Birth date, or baptism if the birth itself is not known.
    pub fn born(&self, person: Id) -> Option<crate::HistoricalDate> {
        self.vital(person, ClaimKind::Birth, ClaimKind::Baptism)
    }

    /// Date of death, or burial.
    pub fn died(&self, person: Id) -> Option<crate::HistoricalDate> {
        self.vital(person, ClaimKind::Death, ClaimKind::Burial)
    }

    fn vital(
        &self,
        person: Id,
        first: ClaimKind,
        second: ClaimKind,
    ) -> Option<crate::HistoricalDate> {
        [first, second]
            .into_iter()
            .find_map(|kind| self.date_of(person, kind))
    }

    /// The best date for a kind of event. A claim may know only the place, so this is not always the date
    /// of the best claim.
    pub(crate) fn date_of(&self, person: Id, kind: ClaimKind) -> Option<crate::HistoricalDate> {
        self.claims_about(person)
            .into_iter()
            .filter(|(_, c)| c.kind == kind && c.person == person)
            .filter(|(_, c)| c.certainty != Certainty::Refuted)
            .find_map(|(_, c)| c.date)
    }

    /// `1678–1749`, `~1644–?`; empty if neither year is known.
    pub fn lifespan(&self, person: Id) -> String {
        match (self.born(person), self.died(person)) {
            (None, None) => String::new(),
            (b, d) => {
                let show = |x: Option<crate::HistoricalDate>| {
                    x.map_or_else(|| "?".into(), crate::HistoricalDate::short)
                };
                format!("{}–{}", show(b), show(d))
            }
        }
    }

    /// Ancestors by birth with their generation, parents being 1. Somebody reached twice keeps the nearer
    /// one.
    pub fn ancestors(&self, person: Id) -> BTreeMap<Id, u32> {
        use std::collections::btree_map::Entry;
        let mut found = BTreeMap::new();
        let mut wave = vec![person];
        for generation in 1.. {
            let parents = wave.iter().flat_map(|id| self.birth_parents(*id));
            let mut next = Vec::new();
            for (parent, _, _) in parents {
                if let Entry::Vacant(slot) = found.entry(parent) {
                    slot.insert(generation);
                    next.push(parent);
                }
            }
            if next.is_empty() {
                break;
            }
            wave = next;
        }
        found
    }

    /// Somebody at or above one of `people` who is their own ancestor by birth. Looks at everybody once,
    /// however many descend from them.
    pub(crate) fn own_ancestor(&self, people: impl IntoIterator<Item = Id>) -> Option<Id> {
        let parents = |id| {
            self.birth_parents(id)
                .into_iter()
                .map(|(parent, _, _)| parent)
        };
        // Whether somebody is on the way from where the search started, or done with.
        let mut on_the_way: BTreeMap<Id, bool> = BTreeMap::new();
        for start in people {
            if on_the_way.contains_key(&start) {
                continue;
            }
            on_the_way.insert(start, true);
            let mut way = vec![(start, parents(start))];
            while let Some((id, above)) = way.last_mut() {
                let Some(parent) = above.next() else {
                    on_the_way.insert(*id, false);
                    way.pop();
                    continue;
                };
                match on_the_way.get(&parent) {
                    Some(true) => return Some(parent),
                    Some(false) => {}
                    None => {
                        on_the_way.insert(parent, true);
                        way.push((parent, parents(parent)));
                    }
                }
            }
        }
        None
    }

    /// Whether following `place` upwards leads back to it.
    pub(crate) fn place_contains_itself(&self, place: Id) -> bool {
        let mut seen = BTreeSet::new();
        let mut at = place;
        while let Some(within) = self.place(at).and_then(|p| p.within) {
            if within == place {
                return true;
            }
            if !seen.insert(within) {
                return false;
            }
            at = within;
        }
        false
    }

    /// The place with those it lies in: `Lhota, Kunov, Bohemia`.
    pub fn place_path(&self, place: Id) -> String {
        let mut names = Vec::new();
        let mut at = Some(place);
        while let Some(p) = at.and_then(|id| self.place(id)) {
            names.push(p.name.as_str());
            at = p.within;
        }
        names.join(", ")
    }

    pub fn export(&self) -> Export {
        Export {
            title: self.title.clone(),
            root: self.root,
            entities: self.iter().map(|(id, e)| (id, e.to_json())).collect(),
            revisions: self
                .entities
                .iter()
                .map(|(id, stored)| (*id, [stored.rev, stored.changed]))
                .collect(),
        }
    }
}

impl TryFrom<Export> for Project {
    type Error = serde_json::Error;

    fn try_from(export: Export) -> Result<Self, Self::Error> {
        let mut project = Self::new(export.title, export.root);
        for (id, body) in export.entities {
            let [rev, changed] = export.revisions.get(&id).copied().unwrap_or([1, 0]);
            project.put(
                id,
                Some(Stored {
                    entity: Entity::from_json(id.kind, body)?,
                    rev,
                    changed,
                    fixed: BTreeSet::new(),
                }),
            );
        }
        Ok(project)
    }
}
