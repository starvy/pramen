//! The data folder of a website: format 1.
//!
//! `templates/default/README.md` describes it for authors of templates. Adding a field keeps the format.
//! Removing one or changing its meaning needs a new number in [`FORMAT`], which the templates of existing
//! websites then have to learn.

use std::collections::{BTreeMap, BTreeSet};

use pramen_core::{
    HistoricalDate, Id, Kind, Project, Region,
    model::{
        self, Certainty, ClaimKind, NameType, Outcome, Parentage, Quality, RecordKind, Sex, Status,
    },
};
use serde::Serialize;

pub const FORMAT: u32 = 1;

#[derive(Debug, Clone)]
pub struct Data {
    pub site: Site,
    pub people: Vec<Person>,
    pub claims: Vec<Claim>,
    pub records: Vec<Record>,
    pub sources: Vec<Source>,
    pub places: Vec<Place>,
    pub photos: Vec<Photo>,
    pub stories: Vec<Story>,
    pub questions: Vec<Question>,
    pub journey: Journey,
}

/// Who lived where and when, as far as it is known, see [`pramen_core::journey`].
#[derive(Debug, Clone, Serialize)]
pub struct Journey {
    pub stays: Vec<Stay>,
    pub moves: Vec<Move>,
    pub events: Vec<Event>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Stay {
    pub person: String,
    pub place: String,
    pub from: i32,
    pub to: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Move {
    pub people: Vec<String>,
    pub from: String,
    pub to: String,
    /// The last year in the old place and the first in the new one.
    pub after: i32,
    pub by: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub kind: ClaimKind,
    pub year: i32,
    pub date: HistoricalDate,
    pub place: String,
    pub people: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Site {
    pub format: u32,
    /// Empty if the title of the project names somebody who is private.
    pub title: String,
    /// The language most of the texts are in; empty if nobody has said.
    pub language: String,
    /// Where the tree starts.
    pub root: String,
    pub updated: String,
}

/// A picture on disk, with a smaller version of itself unless it is small.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Image {
    /// Name in the folder for images.
    pub src: String,
    pub width: u32,
    pub height: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub small: Option<Box<Self>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Person {
    pub id: String,
    /// Missing for somebody who may be alive. Then there are only `id`, `living`, `parents` and `children`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// For sorting, where the project tells the parts of the name apart.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub surname: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub living: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sex: Option<Sex>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Birth, or else baptism.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub born: Option<HistoricalDate>,
    /// Death, or else burial.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub died: Option<HistoricalDate>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parents: Vec<Parent>,
    /// Oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub partners: Vec<String>,
    /// Everything said about them, also as the other person of a link.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub photos: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stories: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<String>,
}

/// Best supported first. Nothing but `person` is given if either of the two may be alive.
#[derive(Debug, Clone, Serialize)]
pub struct Parent {
    pub person: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub certainty: Option<Certainty>,
    #[serde(skip_serializing_if = "Parentage::is_birth")]
    pub parentage: Parentage,
}

#[derive(Debug, Clone, Serialize)]
pub struct Claim {
    pub id: String,
    pub person: String,
    pub kind: ClaimKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<HistoricalDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub house: String,
    #[serde(skip_serializing_if = "Parentage::is_birth")]
    pub parentage: Parentage,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_type: Option<NameType>,
    pub certainty: Certainty,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<String>,
    /// It rests on something the family keeps for itself, about which nothing more is said.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Record {
    pub id: String,
    pub source: String,
    pub kind: RecordKind,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<HistoricalDate>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub date_text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub page: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub language: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub transcription: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub translations: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub summary: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub doubts: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<Mention>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<Image>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stories: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Mention {
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Source {
    pub id: String,
    pub title: String,
    pub quality: Quality,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub repository: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub call_number: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rights: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<HistoricalDate>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// In order of time.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Place {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<String>,
    /// Latitude and longitude.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Photo {
    pub id: String,
    pub title: String,
    #[serde(flatten)]
    pub image: Image,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<HistoricalDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<Depicted>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rights: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Depicted {
    pub person: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<Region>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Story {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub language: String,
    /// Markdown with citations: `[R12]`, `[R12, S3]`, `[the miller](P4)`, `![at the mill](F3)`.
    pub text: String,
    /// Whom it is about or cites.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Question {
    pub id: String,
    pub title: String,
    pub status: Status,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<String>,
    /// Records that support the title.
    #[serde(rename = "for", skip_serializing_if = "Vec::is_empty")]
    pub supporting: Vec<String>,
    #[serde(rename = "against", skip_serializing_if = "Vec::is_empty")]
    pub opposing: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub answer: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lookups: Vec<Lookup>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Lookup {
    pub sought: String,
    pub outcome: Outcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// Pictures by the entity they belong to: one for a file, any number for a record.
pub type Images = BTreeMap<Id, Vec<Image>>;

/// Plain data from a project that contains nothing but what may be published.
///
/// `kept` are the claims whose proof the family keeps for itself.
pub fn data(
    project: &Project,
    root: Id,
    images: &Images,
    kept: &BTreeSet<Id>,
    updated: String,
) -> Data {
    let ids = Ids::new(project, root);
    let site = Site {
        format: FORMAT,
        title: project.title.clone(),
        language: language(project),
        root: ids.of(root),
        updated,
    };
    let e = Export {
        project,
        ids,
        images,
        kept,
    };
    Data {
        site,
        people: project.persons().map(|(id, p)| e.person(id, p)).collect(),
        claims: project
            .claims()
            .filter(|(_, c)| !touches_nameless(project, c))
            .map(|(id, c)| e.claim(id, c))
            .collect(),
        records: project.records().map(|(id, r)| e.record(id, r)).collect(),
        sources: project.sources().map(|(id, s)| e.source(id, s)).collect(),
        places: project.places().map(|(id, p)| e.place(id, p)).collect(),
        photos: project
            .files()
            .filter_map(|(id, f)| e.photo(id, f))
            .collect(),
        stories: project.stories().map(|(id, s)| e.story(id, s)).collect(),
        questions: project
            .questions()
            .map(|(id, q)| e.question(id, q))
            .collect(),
        journey: e.journey(),
    }
}

/// An address that may become a link. Agents and imported files write them too, and a browser would run
/// `javascript:…`.
fn web(url: &str) -> String {
    let start = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    let web = start.starts_with("https://") || start.starts_with("http://");
    if web { url.to_owned() } else { String::new() }
}

struct Export<'a> {
    project: &'a Project,
    ids: Ids,
    images: &'a Images,
    kept: &'a BTreeSet<Id>,
}

impl Export<'_> {
    fn of(&self, id: Id) -> String {
        self.ids.of(id)
    }

    fn all(&self, ids: impl IntoIterator<Item = Id>) -> Vec<String> {
        ids.into_iter().map(|id| self.of(id)).collect()
    }

    /// What of a kind points to `id`.
    fn from(&self, id: Id, kind: Kind) -> Vec<String> {
        self.all(self.project.referrers(id).filter(|r| r.kind == kind))
    }

    fn records_by_date(&self, id: Id) -> Vec<String> {
        let records = self.project.referrers(id);
        let mut records: Vec<Id> = records.filter(|r| r.kind == Kind::Record).collect();
        records.sort_by_key(|id| {
            let date = self.project.record(*id).and_then(|r| r.date);
            (date.is_none(), date.map(HistoricalDate::sort_key), *id)
        });
        self.all(records)
    }

    fn person(&self, id: Id, p: &model::Person) -> Person {
        let project = self.project;
        let family = Person {
            id: self.of(id),
            parents: self.parents(id),
            children: self.all(project.children(id).into_iter().map(|(c, _, _)| c)),
            ..Person::default()
        };
        if is_nameless(p) {
            return Person {
                living: true,
                ..family
            };
        }
        let named = |id: &Id| project.person(*id).is_some_and(|p| !is_nameless(p));
        let claims = project.claims_about(id).into_iter();
        let photos = project.referrers(id).filter(|id| id.kind == Kind::File);
        Person {
            name: p.name.clone(),
            surname: p.surname.clone(),
            sex: Some(p.sex).filter(|sex| *sex != Sex::Unknown),
            variants: p.variants.clone(),
            note: p.note.clone(),
            born: project.born(id),
            died: project.died(id),
            partners: self.all(project.partners(id).into_iter().filter(named)),
            claims: self.all(
                claims
                    .filter(|(_, c)| !touches_nameless(project, c))
                    .map(|(id, _)| id),
            ),
            records: self.records_by_date(id),
            photos: self.all(photos.filter(|id| self.images.contains_key(id))),
            stories: self.from(id, Kind::Story),
            questions: self.from(id, Kind::Question),
            ..family
        }
    }

    fn parents(&self, child: Id) -> Vec<Parent> {
        let mut parents = self.project.parents(child);
        parents.sort_by_key(|(id, _, certainty)| (std::cmp::Reverse(*certainty), *id));
        parents
            .into_iter()
            .filter_map(|(parent, id, certainty)| {
                let claim = self.project.claim(id)?;
                let bare = touches_nameless(self.project, claim);
                Some(Parent {
                    person: self.of(parent),
                    claim: (!bare).then(|| self.of(id)),
                    certainty: (!bare).then_some(certainty),
                    parentage: claim.parentage,
                })
            })
            .collect()
    }

    fn claim(&self, id: Id, c: &model::Claim) -> Claim {
        Claim {
            id: self.of(id),
            person: self.of(c.person),
            kind: c.kind,
            other: c.other.map(|other| self.of(other)),
            value: c.value.clone(),
            date: c.date,
            place: c.place.map(|place| self.of(place)),
            house: c.house.clone(),
            parentage: c.parentage,
            name_type: c.name_type,
            certainty: c.certainty,
            records: self.all(c.records.iter().copied()),
            kept: self.kept.contains(&id),
            note: c.note.clone(),
        }
    }

    fn record(&self, id: Id, r: &model::Record) -> Record {
        let people = r.people.iter().map(|m| Mention {
            name: m.name.clone(),
            role: m.role.clone(),
            person: m.person.map(|id| self.of(id)),
            detail: m.detail.clone(),
        });
        Record {
            id: self.of(id),
            source: self.of(r.source),
            kind: r.kind,
            title: r.title.clone(),
            date: r.date,
            date_text: r.date_text.clone(),
            page: r.page.clone(),
            url: web(&r.url),
            language: r.language.clone(),
            transcription: r.transcription.clone(),
            translations: r.translations.clone(),
            summary: r.summary.clone(),
            doubts: r.doubts.clone(),
            people: people.collect(),
            images: self.images.get(&id).cloned().unwrap_or_default(),
            claims: self.from(id, Kind::Claim),
            stories: self.from(id, Kind::Story),
        }
    }

    fn source(&self, id: Id, s: &model::Source) -> Source {
        Source {
            id: self.of(id),
            title: s.title.clone(),
            quality: s.quality,
            repository: s.repository.clone(),
            call_number: s.call_number.clone(),
            url: web(&s.url),
            rights: s.rights.clone(),
            date: s.date,
            places: self.all(s.places.iter().copied()),
            note: s.note.clone(),
            records: self.records_by_date(id),
        }
    }

    fn place(&self, id: Id, p: &model::Place) -> Place {
        Place {
            id: self.of(id),
            name: p.name.clone(),
            kind: p.kind.clone(),
            within: p.within.map(|id| self.of(id)),
            variants: p.variants.clone(),
            at: p.at,
            note: p.note.clone(),
            claims: self.from(id, Kind::Claim),
        }
    }

    /// Worked out without those who may be alive. Leaving them out of the result alone would not do, because
    /// where a child was born says where the parents lived.
    fn journey(&self) -> Journey {
        let mut known = self.project.clone();
        let claims = self.project.claims();
        for (id, _) in claims.filter(|(_, c)| touches_nameless(self.project, c)) {
            known.put(id, None);
        }
        let journey = known.journey();
        let named = |id: &Id| self.project.person(*id).is_some_and(|p| !is_nameless(p));
        let stays = journey.stays.iter().filter(|s| named(&s.person));
        let moves = journey.moves.iter().map(|m| Move {
            people: self.all(m.people.iter().copied().filter(named)),
            from: self.of(m.from),
            to: self.of(m.to),
            after: m.after,
            by: m.by,
        });
        let events = journey.events.iter().filter(|e| e.people.iter().all(named));
        Journey {
            stays: stays
                .map(|s| Stay {
                    person: self.of(s.person),
                    place: self.of(s.place),
                    from: s.from,
                    to: s.to,
                })
                .collect(),
            moves: moves.filter(|m| !m.people.is_empty()).collect(),
            events: events
                .map(|e| Event {
                    kind: e.kind,
                    year: e.year,
                    date: e.date,
                    place: self.of(e.place),
                    people: self.all(e.people.iter().copied()),
                })
                .collect(),
        }
    }

    fn photo(&self, id: Id, f: &model::File) -> Option<Photo> {
        let people = f.people.iter().map(|d| Depicted {
            person: self.of(d.person),
            region: d.region,
        });
        Some(Photo {
            id: self.of(id),
            title: f.title.clone(),
            image: self.images.get(&id)?.first()?.clone(),
            date: f.date,
            place: f.place.map(|id| self.of(id)),
            people: people.collect(),
            source: f.source.map(|id| self.of(id)),
            rights: f.rights.clone(),
            note: f.note.clone(),
        })
    }

    fn story(&self, id: Id, s: &model::Story) -> Story {
        let mut people: Vec<Id> = Vec::new();
        for reference in self.project.get(id).iter().flat_map(|e| e.references()) {
            if reference.id.kind == Kind::Person && !people.contains(&reference.id) {
                people.push(reference.id);
            }
        }
        Story {
            id: self.of(id),
            title: s.title.clone(),
            language: s.language.clone(),
            text: s.text.clone(),
            people: self.all(people),
        }
    }

    fn question(&self, id: Id, q: &model::Question) -> Question {
        let project = self.project;
        let lookups = project.referrers(id).filter_map(|id| project.lookup(id));
        Question {
            id: self.of(id),
            title: q.title.clone(),
            status: q.status,
            text: q.text.clone(),
            people: self.all(q.persons.iter().copied()),
            supporting: self.all(q.supporting.iter().copied()),
            opposing: self.all(q.opposing.iter().copied()),
            next: q.next.clone(),
            answer: q.answer.clone(),
            lookups: lookups
                .map(|l| Lookup {
                    sought: l.sought.clone(),
                    outcome: l.outcome,
                    source: l.source.map(|id| self.of(id)),
                    note: l.note.clone(),
                })
                .collect(),
        }
    }
}

/// Somebody the public may only know to exist, see `Viewer::Public`.
fn is_nameless(person: &model::Person) -> bool {
    person.name.is_empty()
}

fn touches_nameless(project: &Project, claim: &model::Claim) -> bool {
    std::iter::once(claim.person)
        .chain(claim.other)
        .any(|id| project.person(id).is_none_or(is_nameless))
}

fn language(project: &Project) -> String {
    let most = |languages: &mut dyn Iterator<Item = &str>| {
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for language in languages.filter(|l| !l.is_empty()) {
            *count.entry(language).or_default() += 1;
        }
        let most = count.into_iter().max_by_key(|(_, n)| *n);
        most.map(|(language, _)| language.to_owned())
    };
    most(&mut project.stories().map(|(_, s)| s.language.as_str()))
        .or_else(|| {
            let translations = project.records().flat_map(|(_, r)| r.translations.keys());
            most(&mut translations.map(String::as_str))
        })
        .unwrap_or_default()
}

/// Ids as they appear on the website. Those of nameless people are replaced, because a text that was
/// overlooked, or a later version of the website, could tell who is behind the number.
struct Ids(BTreeMap<Id, String>);

impl Ids {
    fn new(project: &Project, root: Id) -> Self {
        let mut nameless = Vec::new();
        let mut wave = vec![root];
        wave.extend(project.persons().map(|(id, _)| id));
        for id in wave {
            let hidden = project.person(id).is_some_and(is_nameless);
            if hidden && !nameless.contains(&id) {
                nameless.push(id);
            }
        }
        Self(
            (1..)
                .zip(nameless)
                .map(|(n, id): (u32, Id)| (id, format!("living-{n}")))
                .collect(),
        )
    }

    fn of(&self, id: Id) -> String {
        self.0.get(&id).cloned().unwrap_or_else(|| id.to_string())
    }
}
