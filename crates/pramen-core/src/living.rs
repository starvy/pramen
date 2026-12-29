//! Who may still be alive. Whatever is published treats these people as private.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{
    Id, Project,
    model::{Certainty, ClaimKind},
};

/// Nobody born longer ago than this is taken to be alive.
pub const LIFETIME: i32 = 110;

// Generous on purpose: a wrong guess here publishes somebody who is alive.
const YOUNGEST_PARENT: i32 = 12;
const OLDEST_PARENT: i32 = 90;
const GAP_IN_COUPLE: i32 = 60;
/// What a guess may be wrong by. Without guesses, ancestors who are only possible would count as living.
const DOUBT: i32 = 20;

const fn doubt(certainty: Certainty) -> i32 {
    match certainty {
        Certainty::Certain | Certainty::Probable => 0,
        Certainty::Possible | Certainty::Refuted => DOUBT,
    }
}

impl Project {
    /// People who may be alive in `year`: no death or burial is known and they are not clearly too old.
    /// `Person.living` decides where it is set.
    pub fn living(&self, year: i32) -> BTreeSet<Id> {
        let born_by = self.born_by();
        self.persons()
            .filter(|(id, person)| {
                person.living.unwrap_or_else(|| {
                    !self.is_dead(*id) && born_by.get(id).is_none_or(|y| y + LIFETIME > year)
                })
            })
            .map(|(id, _)| id)
            .collect()
    }

    /// A death that is only possible is not enough to give up somebody's privacy.
    fn is_dead(&self, person: Id) -> bool {
        self.claims_about(person).iter().any(|(_, c)| {
            matches!(c.kind, ClaimKind::Death | ClaimKind::Burial)
                && c.certainty >= Certainty::Probable
        })
    }

    /// The latest year in which somebody can have been born, from their own dates or those of their family.
    /// Without the family, every ancestor nobody has a date for would count as living.
    pub(crate) fn born_by(&self) -> BTreeMap<Id, i32> {
        let mut known = BTreeMap::new();
        let mut settled = BTreeSet::new();
        for (id, _) in self.persons() {
            let claims = self.claims_about(id);
            let births: Vec<_> = claims
                .iter()
                .filter(|(_, c)| matches!(c.kind, ClaimKind::Birth | ClaimKind::Baptism))
                .filter(|(_, c)| c.certainty != Certainty::Refuted)
                .filter_map(|(_, c)| Some((c.date?, doubt(c.certainty))))
                .map(|(date, doubt)| Some(date.latest()?.0 + doubt))
                .collect();
            // Of contradicting dates the latest counts.
            let born = births.iter().copied().collect::<Option<Vec<_>>>();
            if let Some(latest) = born.and_then(|dates| dates.into_iter().max()) {
                known.insert(id, latest);
                settled.insert(id);
                continue;
            }
            // Whoever did something was born before.
            let deeds = claims.iter().filter(|(_, c)| {
                let own = !matches!(
                    c.kind,
                    ClaimKind::Parent | ClaimKind::Name | ClaimKind::Origin
                );
                own && c.certainty >= Certainty::Probable
            });
            if let Some(first) = deeds.filter_map(|(_, c)| c.date?.latest()).min() {
                known.insert(id, first.0);
            }
        }

        let mut queue: VecDeque<Id> = known.keys().copied().collect();
        while let Some(id) = queue.pop_front() {
            let year = known[&id];
            let died = self.died(id).and_then(crate::HistoricalDate::latest);
            let child = died.map_or(i32::MAX, |d| d.0 + 1).min(year + OLDEST_PARENT);
            let parents = self.birth_parents(id).into_iter();
            let children = self
                .children(id)
                .into_iter()
                .filter(|(_, claim, _)| self.claim(*claim).is_some_and(|c| c.parentage.is_birth()));
            let family = parents
                .map(|(parent, _, sure)| (parent, year - YOUNGEST_PARENT + doubt(sure)))
                .chain(children.map(|(id, _, sure)| (id, child + doubt(sure))))
                .chain(
                    self.partners(id)
                        .into_iter()
                        .map(|partner| (partner, year + GAP_IN_COUPLE)),
                );
            for (relative, by) in family {
                let better = known.get(&relative).is_none_or(|y| by < *y);
                if better && !settled.contains(&relative) {
                    known.insert(relative, by);
                    queue.push_back(relative);
                }
            }
        }
        known
    }
}
