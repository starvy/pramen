//! Who is known to have lived where and when, worked out from the claims for the map in time.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::{
    HistoricalDate, Id, Project,
    model::{Certainty, Claim, ClaimKind},
};

/// Somebody in a place, from the first to the last year they are known there, or until they came to the next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stay {
    pub person: Id,
    pub place: Id,
    pub from: i32,
    pub to: i32,
}

/// People who went from one place to another, some time between two years.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Move {
    pub people: Vec<Id>,
    pub from: Id,
    pub to: Id,
    /// Last year they are known in the old place, and first one in the new.
    pub after: i32,
    pub by: i32,
}

/// A birth, marriage or death with an exact year and a place.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub kind: ClaimKind,
    pub year: i32,
    pub date: HistoricalDate,
    pub place: Id,
    pub people: Vec<Id>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Journey {
    pub stays: Vec<Stay>,
    pub moves: Vec<Move>,
    pub events: Vec<Event>,
}

impl Journey {
    /// First and last year in which anything is known.
    pub fn years(&self) -> Option<(i32, i32)> {
        let stays = self.stays.iter().flat_map(|s| [s.from, s.to]);
        let years = stays.chain(self.events.iter().map(|e| e.year));
        let years: Vec<i32> = years.collect();
        Some((*years.iter().min()?, *years.iter().max()?))
    }

    /// Where somebody is in a year. After their last trace they stay for a while, because one record is a
    /// moment and not a life.
    pub fn place(&self, person: Id, year: i32) -> Option<Id> {
        const LINGER: i32 = 5;
        let mut own = self.stays.iter().filter(|s| s.person == person).peekable();
        let first = own.peek()?.from;
        let own: Vec<&Stay> = own.collect();
        if year < first || year > own.last()?.to + LINGER {
            return None;
        }
        own.iter().rfind(|s| s.from <= year).map(|s| s.place)
    }
}

impl Project {
    /// The place itself, or the nearest one it lies in, that has a point on the map.
    pub fn on_map(&self, place: Id) -> Option<Id> {
        let mut at = Some(place);
        // Longer chains are circles.
        for _ in 0..20 {
            let id = at?;
            let place = self.place(id)?;
            if place.at.is_some() {
                return Some(id);
            }
            at = place.within;
        }
        None
    }

    /// The way of everybody through the places on the map.
    pub fn journey(&self) -> Journey {
        let mut journey = Journey::default();
        for (person, _) in self.persons() {
            let stays = self.stays(person);
            for pair in stays.windows(2) {
                journey.add_move(person, &pair[0], &pair[1]);
            }
            // Until they were in the next place, they are shown in the one before.
            let next: Vec<i32> = stays.iter().skip(1).map(|s| s.from).collect();
            let stays = stays.into_iter().enumerate();
            journey.stays.extend(stays.map(|(n, stay)| Stay {
                to: next.get(n).copied().unwrap_or(stay.to),
                ..stay
            }));
        }
        journey.moves.sort_by_key(|m| m.by);
        self.events(&mut journey.events);
        journey
    }

    fn stays(&self, person: Id) -> Vec<Stay> {
        let claims = self.claims_about(person);
        let claims: Vec<&Claim> = claims
            .into_iter()
            .map(|(_, c)| c)
            .filter(|c| c.certainty != Certainty::Refuted)
            .collect();
        let own = claims.iter().filter(|c| c.person == person);
        let own: Vec<&Claim> = own.copied().collect();
        let (born, died) = (self.born(person), self.died(person));
        let within = |year: i32| {
            let year = born.map_or(year, |b| year.max(b.year()));
            died.map_or(year, |d| year.min(d.year()))
        };
        // Records go on naming people after their death, so what has no date never reaches past the last
        // trace of a life.
        let children: Vec<(HistoricalDate, Option<Id>)> = self
            .children(person)
            .into_iter()
            .filter_map(|(child, ..)| {
                let (_, birth) = self
                    .best(child, ClaimKind::Birth)
                    .or_else(|| self.best(child, ClaimKind::Baptism))?;
                Some((birth.date?, birth.place))
            })
            .collect();
        let dated = claims
            .iter()
            .filter_map(|c| c.date)
            .map(HistoricalDate::year);
        let latest = dated.chain(children.iter().map(|(d, _)| d.year())).max();

        let mut seen: Vec<(i32, Id)> = Vec::new();
        for claim in &own {
            let lived = matches!(
                claim.kind,
                ClaimKind::Birth
                    | ClaimKind::Baptism
                    | ClaimKind::Residence
                    | ClaimKind::Occupation
                    | ClaimKind::Death
                    | ClaimKind::Burial
            );
            let Some(place) = claim.place.filter(|_| lived).and_then(|p| self.on_map(p)) else {
                continue;
            };
            let year = claim.date.map(HistoricalDate::year).or_else(|| {
                let year = self.first_told(claim)?;
                Some(latest.map_or(year, |latest| year.min(latest)))
            });
            seen.extend(year.map(|year| (within(year), place)));
        }
        for (date, place) in children {
            if let (HistoricalDate::On(day), Some(place)) = (date, place)
                && let Some(place) = self.on_map(place)
            {
                seen.push((within(day.year), place));
            }
        }
        seen.sort_unstable();
        // Many married in the village of the other one, so a wedding counts only where they lived anyway.
        for claim in claims.iter().filter(|c| c.kind == ClaimKind::Marriage) {
            if let (Some(date), Some(place)) =
                (claim.date, claim.place.and_then(|p| self.on_map(p)))
            {
                let before = seen.iter().rfind(|(year, _)| *year <= date.year());
                if seen.is_empty() || before.is_some_and(|(_, there)| *there == place) {
                    seen.push((within(date.year()), place));
                }
            }
        }
        seen.sort_unstable();
        let origin = own.iter().find(|c| c.kind == ClaimKind::Origin);
        let origin = origin.and_then(|c| self.on_map(c.place?));
        let birthplace = own
            .iter()
            .any(|c| matches!(c.kind, ClaimKind::Birth | ClaimKind::Baptism) && c.place.is_some());
        if let (Some(origin), false, Some((first, _))) = (origin, birthplace, seen.first()) {
            seen.insert(0, (*first, origin));
        }

        let mut stays: Vec<Stay> = Vec::new();
        for (year, place) in seen {
            match stays.last_mut() {
                Some(last) if last.place == place => last.to = year,
                _ => stays.push(Stay {
                    person,
                    place,
                    from: year,
                    to: year,
                }),
            }
        }
        stays
    }

    /// Year of the oldest record a claim rests on.
    fn first_told(&self, claim: &Claim) -> Option<i32> {
        let records = claim.records.iter().filter_map(|id| self.record(*id));
        records.filter_map(|r| Some(r.date?.year())).min()
    }

    fn events(&self, events: &mut Vec<Event>) {
        let mut found: BTreeMap<(ClaimKind, Vec<Id>), Event> = BTreeMap::new();
        for (_, claim) in self.claims() {
            let kind = match claim.kind {
                ClaimKind::Baptism => ClaimKind::Birth,
                ClaimKind::Burial => ClaimKind::Death,
                kind @ (ClaimKind::Birth | ClaimKind::Death | ClaimKind::Marriage) => kind,
                _ => continue,
            };
            let (Some(date @ HistoricalDate::On(day)), Some(place)) =
                (claim.date, claim.place.and_then(|p| self.on_map(p)))
            else {
                continue;
            };
            if claim.certainty == Certainty::Refuted {
                continue;
            }
            let mut people = vec![claim.person];
            people.extend(claim.other);
            let event = Event {
                kind,
                year: day.year,
                date,
                place,
                people: people.clone(),
            };
            people.sort_unstable();
            // A birth counts before a baptism, and a death before a burial.
            if claim.kind == kind {
                found.insert((kind, people), event);
            } else {
                found.entry((kind, people)).or_insert(event);
            }
        }
        events.extend(found.into_values());
        events.sort_by_key(|e| e.date.sort_key());
    }
}

impl Journey {
    /// Relatives who went the same way in the same years went together.
    fn add_move(&mut self, person: Id, old: &Stay, new: &Stay) {
        let together = self.moves.iter_mut().find(|m| {
            m.from == old.place && m.to == new.place && m.after.max(old.to) <= m.by.min(new.from)
        });
        if let Some(m) = together {
            m.people.push(person);
            m.after = m.after.max(old.to);
            m.by = m.by.min(new.from);
        } else {
            self.moves.push(Move {
                people: vec![person],
                from: old.place,
                to: new.place,
                after: old.to,
                by: new.from,
            });
        }
    }
}
