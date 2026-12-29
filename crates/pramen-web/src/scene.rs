//! What the map shows in a year, and where names find room. Pure: no DOM.

use std::collections::{BTreeMap, BTreeSet};

use pramen_core::{
    Id, Project,
    geo::{Landscape, kilometre, project as on_plane},
    journey::{Event, Journey, Move},
};

use crate::{
    canvas::View,
    chart::{Line, Lines, text_width},
};

/// Everybody whose way is known, on a plane whose origin is that of the land.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub journey: Journey,
    pub first: i32,
    pub last: i32,
    /// Year with the most people, to begin with.
    pub fullest: i32,
    pub places: BTreeMap<Id, Spot>,
    /// People with their names, ancestors first.
    pub people: Vec<Walker>,
    /// Units of the plane in a kilometre.
    pub km: f64,
    /// Places without a point.
    pub unplaced: Vec<(Id, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    pub name: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Walker {
    pub id: Id,
    pub name: String,
    pub line: Line,
    pub ancestor: bool,
}

/// Where a dot stands: the place and the shift from its middle, in pixels.
pub type Standing = (Id, f64, f64);

/// The people of a year, and how far those in a place reach around it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Year {
    pub standing: BTreeMap<Id, Standing>,
    pub reach: BTreeMap<Id, f64>,
    /// Places where somebody lived before.
    pub past: BTreeSet<Id>,
}

impl Scene {
    pub fn new(project: &Project, lines: &Lines, land: Option<&Landscape>) -> Option<Self> {
        let journey = project.journey();
        let (first, last) = journey.years()?;
        let known: BTreeSet<Id> = journey
            .stays
            .iter()
            .map(|s| s.place)
            .chain(journey.events.iter().map(|e| e.place))
            .collect();
        let points: Vec<(Id, String, [f64; 2])> = known
            .iter()
            .filter_map(|id| {
                let place = project.place(*id)?;
                Some((*id, place.name.clone(), on_plane(place.at?)))
            })
            .collect();
        let corner = |axis: usize| {
            let of = points.iter().map(|(.., p)| p[axis]);
            of.fold(f64::INFINITY, f64::min)
        };
        let origin = land.map_or_else(|| [corner(0), corner(1)], |land| land.origin);
        let km = kilometre(points.first()?.2[1]);
        let places = points.into_iter().map(|(id, name, [x, y])| {
            let (x, y) = (x - origin[0], y - origin[1]);
            (id, Spot { name, x, y })
        });
        let walkers: BTreeSet<Id> = journey.stays.iter().map(|s| s.person).collect();
        let mut people: Vec<Walker> = walkers
            .into_iter()
            .filter_map(|id| {
                Some(Walker {
                    id,
                    name: project.person(id)?.name.clone(),
                    line: lines.of(project, id),
                    ancestor: lines.is_ancestor(id),
                })
            })
            .collect();
        people.sort_by_key(|w| !w.ancestor);
        let fullest = (first..=last).max_by_key(|year| {
            let there = |s: &&pramen_core::journey::Stay| s.from <= *year && *year <= s.to;
            journey.stays.iter().filter(there).count()
        });
        let unplaced = project
            .places()
            .filter(|(id, _)| project.on_map(*id).is_none())
            .map(|(id, place)| (id, place.name.clone()))
            .collect();
        Some(Self {
            first,
            last,
            fullest: fullest.unwrap_or(last),
            places: places.collect(),
            people,
            km,
            unplaced,
            journey,
        })
    }

    pub fn year(&self, year: i32) -> Year {
        let mut there: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
        for walker in &self.people {
            if let Some(place) = self.journey.place(walker.id, year) {
                there.entry(place).or_default().push(walker.id);
            }
        }
        let mut now = Year::default();
        for (place, people) in there {
            let alone = people.len() == 1;
            let mut reach: f64 = 0.0;
            for (n, person) in (0_u32..).zip(people) {
                // Like the seeds of a sunflower: always close together and nobody under another.
                let (away, angle) = if alone {
                    (0.0, 0.0)
                } else {
                    (9.5 * (f64::from(n) + 0.5).sqrt(), f64::from(n) * 2.39996)
                };
                reach = reach.max(away + 7.0);
                let shift = (away * angle.cos(), away * angle.sin());
                now.standing.insert(person, (place, shift.0, shift.1));
            }
            now.reach.insert(place, reach);
        }
        let stays = self.journey.stays.iter().filter(|s| s.from <= year);
        let events = self.journey.events.iter().filter(|e| e.year <= year);
        now.past.extend(stays.map(|s| s.place));
        now.past.extend(events.map(|e| e.place));
        now
    }

    /// What happened up to a year, the newest first.
    pub fn latest(&self, year: i32, count: usize) -> Vec<Event> {
        let past = self.journey.events.iter().filter(|e| e.year <= year);
        past.rev().take(count).cloned().collect()
    }

    /// The part of the map that matters around a year. It looks ahead, so that the view is there in time.
    pub fn around(&self, year: i32) -> Vec<(f64, f64)> {
        let mut places = BTreeSet::new();
        for year in [year - 4, year, year + 6] {
            let people = self.people.iter();
            places.extend(people.filter_map(|w| self.journey.place(w.id, year)));
        }
        for m in &self.journey.moves {
            if m.after <= year + 3 && m.by >= year - 8 {
                places.extend([m.from, m.to]);
            }
        }
        self.points(places.into_iter())
    }

    pub fn everywhere(&self) -> Vec<(f64, f64)> {
        self.points(self.places.keys().copied())
    }

    fn points(&self, places: impl Iterator<Item = Id>) -> Vec<(f64, f64)> {
        let spots = places.filter_map(|id| self.places.get(&id));
        spots.map(|s| (s.x, s.y)).collect()
    }

    /// The way of a move as far as it has got, as a path of SVG, and whether they have arrived.
    pub fn trail(&self, m: &Move, now: f64) -> Option<(String, bool)> {
        let (after, by) = (f64::from(m.after), f64::from(m.by));
        let part = if by > after {
            (now - after) / (by - after)
        } else if now >= by {
            1.0
        } else {
            0.0
        };
        if part <= 0.0 {
            return None;
        }
        let part = part.min(1.0);
        let (a, b) = (self.places.get(&m.from)?, self.places.get(&m.to)?);
        let (a, b) = ((a.x, a.y), (b.x, b.y));
        let bend = (
            f64::midpoint(a.0, b.0) + (b.1 - a.1) * 0.18,
            f64::midpoint(a.1, b.1) - (b.0 - a.0) * 0.18,
        );
        let mix =
            |p: (f64, f64), q: (f64, f64)| (p.0 + (q.0 - p.0) * part, p.1 + (q.1 - p.1) * part);
        // The first piece of a curve is a curve itself (de Casteljau).
        let first = mix(a, bend);
        let end = mix(first, mix(bend, b));
        let path = format!(
            "M{:.2} {:.2}Q{:.2} {:.2} {:.2} {:.2}",
            a.0, a.1, first.0, first.1, end.0, end.1
        );
        Some((path, part >= 1.0))
    }
}

/// The view in which `points` fill the free part of the frame, with at least `least` units across.
pub fn fit(
    points: &[(f64, f64)],
    least: f64,
    (width, height): (f64, f64),
    left: f64,
) -> Option<View> {
    const EDGE: f64 = 70.0;
    let bounds = |axis: fn(&(f64, f64)) -> f64| {
        let of = points.iter().map(axis);
        (
            of.clone().fold(f64::INFINITY, f64::min),
            of.fold(f64::NEG_INFINITY, f64::max),
        )
    };
    points.first()?;
    let ((x1, x2), (y1, y2)) = (bounds(|p| p.0), bounds(|p| p.1));
    let room = (
        (width - left - 2.0 * EDGE).max(100.0),
        (height - 2.0 * EDGE).max(100.0),
    );
    let scale = (room.0 / (x2 - x1).max(least)).min(room.1 / (y2 - y1).max(least * 0.7));
    Some(View {
        x: left + EDGE + room.0 / 2.0 - f64::midpoint(x1, x2) * scale,
        y: EDGE + room.1 / 2.0 - f64::midpoint(y1, y2) * scale,
        scale,
    })
}

/// Where a name stands beside its point, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Label {
    pub anchor: &'static str,
    pub dx: f64,
    pub dy: f64,
}

/// Names that find room at a scale: those of the family by id, then towns by their position in the list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Names {
    pub places: BTreeMap<Id, Label>,
    pub towns: BTreeSet<usize>,
    pub rivers: BTreeSet<usize>,
}

struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Area {
    fn meets(&self, other: &Self) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.y + other.height
            && other.y < self.y + self.height
    }
}

/// Each name takes the first free side of its point. What has no room is left out, those for orientation first.
pub fn names(scene: &Scene, land: Option<&Landscape>, year: &Year, scale: f64) -> Names {
    let mut taken: Vec<Area> = Vec::new();
    let mut names = Names::default();
    let free = |taken: &[Area], area: &Area| !taken.iter().any(|t| t.meets(area));
    let reach = |id: &Id| year.reach.get(id).copied().unwrap_or(5.0);
    for (id, spot) in &scene.places {
        let r = reach(id);
        taken.push(Area {
            x: spot.x * scale - r,
            y: spot.y * scale - r,
            width: 2.0 * r,
            height: 2.0 * r,
        });
    }
    // Where somebody lives now, then where somebody did.
    let mut order: Vec<(&Id, &Spot)> = scene.places.iter().collect();
    order.sort_by_key(|(id, _)| (!year.reach.contains_key(id), !year.past.contains(id)));
    for (id, spot) in order {
        let lived_in = year.reach.contains_key(id);
        let (size, height) = if lived_in { (17.0, 19.0) } else { (14.0, 15.0) };
        let width = text_width(&spot.name, size) + 4.0;
        let (x, y, r) = (spot.x * scale, spot.y * scale, reach(id));
        let beside = [
            ("middle", 0.0, r + height, x - width / 2.0, y + r + 3.0),
            (
                "middle",
                0.0,
                -r - 6.0,
                x - width / 2.0,
                y - r - height - 3.0,
            ),
            ("start", r + 6.0, 5.0, x + r + 5.0, y - height / 2.0),
            ("end", -r - 6.0, 5.0, x - r - 5.0 - width, y - height / 2.0),
        ];
        let beside = beside.map(|(anchor, dx, dy, x, y)| {
            let area = Area {
                x,
                y,
                width,
                height,
            };
            (Label { anchor, dx, dy }, area)
        });
        let [first, others @ ..] = beside;
        let found = if free(&taken, &first.1) {
            Some(first)
        } else {
            let other = others.into_iter().find(|(_, area)| free(&taken, area));
            other.or(lived_in.then_some(first))
        };
        if let Some((label, area)) = found {
            taken.push(area);
            names.places.insert(*id, label);
        }
    }
    let Some(land) = land else { return names };
    let mut shown = |set: &mut BTreeSet<usize>, n: usize, area: Area| {
        if free(&taken, &area) {
            taken.push(area);
            set.insert(n);
        }
    };
    // The family's own places are on the map already.
    let own: BTreeSet<&str> = scene.places.values().map(|s| s.name.as_str()).collect();
    // From far above only cities.
    let small = scale * scene.km > 1.6;
    for (n, town) in land.towns.iter().enumerate() {
        if own.contains(town.name.as_str()) || town.rank > 0 && !small {
            continue;
        }
        let area = Area {
            x: town.x * scale - 4.0,
            y: town.y * scale - 9.0,
            width: text_width(&town.name, 13.0) + 18.0,
            height: 18.0,
        };
        shown(&mut names.towns, n, area);
    }
    for (n, river) in land.rivers.iter().enumerate().filter(|_| small) {
        let Some([x, y, _]) = river.label else {
            continue;
        };
        let width = text_width(&river.name, 13.0);
        let area = Area {
            x: x * scale - width / 2.0,
            y: y * scale - width / 3.0,
            width,
            height: width / 1.5,
        };
        shown(&mut names.rivers, n, area);
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{chart::chart, fixture};
    use pramen_core::{Op, change::apply};
    use serde_json::json;

    fn scene() -> Scene {
        let mut project = fixture::project();
        let ops: Vec<Op> = serde_json::from_value(json!([
            {"op": "update", "id": "G1", "set": {"at": [50.1, 15.9]}},
            {"op": "create", "kind": "place", "ref": "$k", "data": {"name": "Kunov", "at": [50.3, 16.1]}},
            {"op": "create", "kind": "claim", "data": {"person": "P1", "kind": "residence", "date": "1831", "place": "$k", "certainty": "certain", "records": ["R1"]}}
        ]))
        .unwrap();
        let mut last = 100;
        apply(&mut project, &ops, |_| {
            last += 1;
            last
        })
        .unwrap();
        let chart = chart(
            &project,
            fixture::id("P1"),
            &BTreeSet::new(),
            crate::chart::Detail::default(),
        );
        Scene::new(&project, &Lines::new(chart.as_ref()), None).unwrap()
    }

    #[test]
    fn people_stand_in_their_places_and_every_name_has_room() {
        let scene = scene();
        assert_eq!((scene.first, scene.last), (1801, 1831));
        // Jan and the parents he was born to.
        let year = scene.year(1801);
        assert_eq!(year.standing.len(), 3);
        assert_eq!(year.past.len(), 1);
        let names = names(&scene, None, &year, 1.0);
        assert_eq!(names.places.len(), 2);
        // Far away both names are in the same spot, and the one with people keeps it.
        let far = super::names(&scene, None, &year, 0.001);
        assert_eq!(far.places.keys().collect::<Vec<_>>(), [&fixture::id("G1")]);
    }

    #[test]
    fn a_trail_grows_until_they_arrive() {
        let scene = scene();
        let [m] = &scene.journey.moves[..] else {
            panic!()
        };
        assert_eq!(scene.trail(m, 1801.0), None);
        let (_, there) = scene.trail(m, 1810.0).unwrap();
        let (path, arrived) = scene.trail(m, 1840.0).unwrap();
        let to = &scene.places[&m.to];
        assert!(!there && arrived && path.ends_with(&format!("{:.2} {:.2}", to.x, to.y)));
    }

    #[test]
    fn the_view_shows_all_points_beside_the_text() {
        let view = fit(&[(0.0, 0.0), (400.0, 100.0)], 50.0, (1400.0, 800.0), 400.0).unwrap();
        assert!(view.x >= 400.0 && 400.0 * view.scale + view.x <= 1400.0);
        assert_eq!(fit(&[], 50.0, (1400.0, 800.0), 400.0), None);
    }
}
