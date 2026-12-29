//! Who may still be alive, and a project that does not tell about them.

use std::collections::{BTreeMap, BTreeSet};

use pramen_core::{
    Entity, Id, Kind, Project, Viewer,
    model::{Certainty, Claim, ClaimKind, Person},
    project::Stored,
};

const LONGEST_LIFE: i32 = 110;

/// The project as strangers may see it: whoever may be alive in `year` is only called "Living" and keeps
/// their place in the tree; what is limited to some readers is gone. Also says how many people that hides.
///
/// This is the only place that decides what an export for others contains.
pub fn without_living(project: &Project, year: i32) -> (Project, usize) {
    let living = living(project, year);
    let mut marked = project.clone();
    for (id, person) in project.persons().filter(|(id, _)| living.contains(id)) {
        let visible_to = Some(Vec::new());
        let person = Person {
            visible_to,
            ..person.clone()
        };
        marked.put(id, Some(stored(Entity::Person(person))));
    }
    let nobody = Viewer::Member {
        groups: BTreeSet::new(),
    };
    let mut shown = marked.seen_by(&nobody);
    for &id in &living {
        let person = Person {
            name: "Living".to_owned(),
            living: Some(true),
            ..Person::default()
        };
        shown.put(id, Some(stored(Entity::Person(person))));
    }
    for (id, claim) in project.claims() {
        let open = claim.visible_to.is_none() && claim.certainty != Certainty::Refuted;
        let Some(other) = claim.other.filter(|_| open && shown.get(id).is_none()) else {
            continue;
        };
        let ends = [claim.person, other];
        if ends.iter().any(|end| living.contains(end))
            && ends.iter().all(|end| shown.get(*end).is_some())
        {
            let bare = Claim {
                person: claim.person,
                kind: if claim.kind == ClaimKind::Parent {
                    claim.kind
                } else {
                    ClaimKind::Partner
                },
                other: Some(other),
                value: String::new(),
                date: None,
                place: None,
                house: String::new(),
                parentage: claim.parentage,
                name_type: None,
                certainty: claim.certainty,
                records: Vec::new(),
                note: String::new(),
                visible_to: None,
            };
            shown.put(id, Some(stored(Entity::Claim(bare))));
        }
    }
    (shown, living.len())
}

fn stored(entity: Entity) -> Stored {
    Stored {
        entity,
        rev: 1,
        changed: 0,
        fixed: BTreeSet::new(),
    }
}

/// Everybody without a sign of death who was not certainly born too long ago. In doubt somebody is alive.
fn living(project: &Project, year: i32) -> BTreeSet<Id> {
    let born = latest_births(project);
    let alive = |(id, person): &(Id, &Person)| {
        let dead = [ClaimKind::Death, ClaimKind::Burial];
        let dead = dead.iter().any(|kind| project.best(*id, *kind).is_some());
        let recent = born.get(id).is_none_or(|born| *born >= year - LONGEST_LIFE);
        person.living.unwrap_or(!dead && recent)
    };
    project.persons().filter(alive).map(|(id, _)| id).collect()
}

/// The latest year in which each person can have been born, concluded from their own dates and, with wide
/// margins, from those of parents, children and partners.
fn latest_births(project: &Project) -> BTreeMap<Id, i32> {
    let mut latest: BTreeMap<Id, i32> = BTreeMap::new();
    let mut open: BTreeSet<(i32, Id)> = BTreeSet::new();
    let mut links: BTreeMap<Id, Vec<(Id, i32)>> = BTreeMap::new();
    for (_, claim) in project
        .claims()
        .filter(|(_, c)| c.certainty != Certainty::Refuted)
    {
        let ends = [Some(claim.person), claim.other];
        if let Some((year, _, _)) = claim.date.and_then(pramen_core::HistoricalDate::latest) {
            open.extend(ends.iter().flatten().map(|id| (year, *id)));
        }
        if let Some(other) = claim.other {
            let (up, down) = if claim.kind != ClaimKind::Parent {
                (60, 60)
            } else if claim.parentage.is_birth() {
                (-12, 75)
            } else {
                (60, 100)
            };
            links.entry(claim.person).or_default().push((other, up));
            links.entry(other).or_default().push((claim.person, down));
        }
    }
    while let Some((year, id)) = open.pop_first() {
        if latest.get(&id).is_some_and(|known| *known <= year) {
            continue;
        }
        latest.insert(id, year);
        let next = links.get(&id).into_iter().flatten();
        open.extend(next.map(|(other, years)| (year + years, *other)));
    }
    debug_assert!(latest.keys().all(|id| id.kind == Kind::Person));
    latest
}
