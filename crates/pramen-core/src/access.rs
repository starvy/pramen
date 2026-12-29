//! Who may see what.
//!
//! There is one door: an interface asks the engine for the project *as seen by* a [`Viewer`] and gets a
//! project in which the rest does not exist. Search, checks, stories and exports work on that project, so
//! none of them can forget to ask. Free text is the limit: the full name of a hidden person is noticed
//! there, but not "the miller's youngest", so notes about hidden people belong to those people.

use std::collections::BTreeSet;

use crate::{Id, Kind, Project, name::fold};

/// On whose behalf something is read. An agent has the rights of the person it works for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Viewer {
    /// Sees everything and is the only one who can write.
    #[default]
    Owner,
    /// Sees what is not limited, and what is limited to one of their groups.
    Member { groups: BTreeSet<String> },
}

impl Viewer {
    /// `audience` is the `visible_to` of an entity.
    fn sees(&self, audience: Option<&[String]>) -> bool {
        match (self, audience) {
            (Self::Owner, _) | (_, None) => true,
            (Self::Member { groups }, Some(allowed)) => allowed.iter().any(|g| groups.contains(g)),
        }
    }
}

impl Project {
    /// The part of the project a viewer may know about.
    ///
    /// What depends on something hidden is hidden too: a birth of a hidden person, a photo they are on, a
    /// story that cites them. Only supporting evidence is dropped quietly, because the claim still stands.
    #[must_use]
    pub fn seen_by(&self, viewer: &Viewer) -> Self {
        if *viewer == Viewer::Owner {
            return self.clone();
        }
        let mut open: Vec<Id> = self
            .iter()
            .filter(|(_, e)| !viewer.sees(e.visible_to()))
            .map(|(id, _)| id)
            .collect();
        open.extend(self.naming(&open));
        let mut hidden: BTreeSet<Id> = open.iter().copied().collect();
        while let Some(id) = open.pop() {
            for from in self.referrers(id) {
                let depends = self
                    .get(from)
                    .is_some_and(|e| e.references().iter().any(|r| r.id == id && !r.evidence));
                if depends && hidden.insert(from) {
                    open.push(from);
                }
            }
        }
        let mut seen = self.clone();
        for id in &hidden {
            seen.remove(*id);
        }
        for id in &hidden {
            for from in self.referrers(*id) {
                if let Some(entity) = seen.entity_mut(from) {
                    entity.forget(&hidden);
                }
            }
        }
        seen.root = self.root.filter(|root| !hidden.contains(root));
        seen.reindex();
        seen
    }

    /// Entities whose text contains the full name of one of `people`, unless somebody else has it too.
    fn naming(&self, people: &[Id]) -> Vec<Id> {
        let name = |id: Id| self.person(id).map(|p| fold(&p.name));
        let mut names: BTreeSet<String> = people.iter().filter_map(|id| name(*id)).collect();
        names.retain(|name| name.contains(' '));
        for (id, person) in self.persons() {
            if names.is_empty() {
                return Vec::new();
            }
            if !people.contains(&id) {
                names.remove(&fold(&person.name));
            }
        }
        self.iter()
            .filter(|(id, _)| id.kind != Kind::Person)
            .filter(|(_, entity)| {
                let text = fold(&entity.to_json().to_string());
                names.iter().any(|name| text.contains(name))
            })
            .map(|(id, _)| id)
            .collect()
    }
}
