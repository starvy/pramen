//! What the panels and pages show, computed from the project. Pure and comparable, so a view is redrawn
//! only when something it shows has changed.

use pramen_core::{
    Entity, HistoricalDate, Id, Kind, Project, Region,
    check::Finding,
    model::{
        Certainty, Claim, ClaimKind, Lookup, Outcome, Parentage, Part, Quality, Record, RecordKind,
        RequestStatus, Status,
    },
    name,
    reading::{Difference, compare},
};

use crate::{
    chart::{Line, Lines},
    text,
};

pub fn person_name(project: &Project, id: Id) -> String {
    project
        .person(id)
        .map_or_else(|| id.to_string(), |p| p.name.clone())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Relative {
    pub id: Id,
    pub name: String,
    pub dates: String,
    pub line: Line,
}

pub fn relative(project: &Project, lines: &Lines, id: Id) -> Relative {
    Relative {
        id,
        name: person_name(project, id),
        dates: text::lifespan(project.born(id), project.died(id)),
        line: lines.of(project, id),
    }
}

/// An entity as a link: where it leads and what it is called.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub to: Id,
    pub label: String,
}

/// How to call an entity, and the one whose page shows it. Claims and searches have none of their own.
pub fn mention(project: &Project, id: Id) -> Option<Link> {
    let (label, to) = match project.get(id)? {
        Entity::Person(p) => (p.name.clone(), id),
        Entity::Source(s) => (s.title.clone(), id),
        Entity::Record(r) => (r.title.clone(), id),
        Entity::Claim(c) => (
            text::claim_of(&person_name(project, c.person), c.kind),
            c.person,
        ),
        Entity::Lookup(l) => (
            text::searched_for(&l.sought),
            l.question.or(l.source).unwrap_or(id),
        ),
        Entity::Question(q) => (q.title.clone(), id),
        Entity::Place(p) => (p.name.clone(), id),
        Entity::File(f) => (f.title.clone(), id),
        Entity::Story(s) => (s.title.clone(), id),
        Entity::Request(r) => (r.title.clone(), id),
    };
    Some(Link { to, label })
}

/// Text in which the ids of entities became links to them, called by their names.
pub type Prose = Vec<Span>;

#[derive(Debug, Clone, PartialEq)]
pub enum Span {
    Text(String),
    Link(Link),
}

/// Notes name entities by their ids, because agents write them. Nobody else has to know what R16 is.
/// Whatever only looks like an id stays as it is.
pub fn prose(project: &Project, text: &str) -> Prose {
    let mut spans = Vec::new();
    let mut plain = String::new();
    for word in text.split_inclusive(|c: char| !c.is_alphanumeric()) {
        let id = word.trim_end_matches(|c: char| !c.is_alphanumeric());
        let link = id.parse().ok().and_then(|id| short(project, id));
        let Some(link) = link else {
            plain.push_str(word);
            continue;
        };
        if !plain.is_empty() {
            spans.push(Span::Text(std::mem::take(&mut plain)));
        }
        spans.push(Span::Link(link));
        plain.push_str(&word[id.len()..]);
    }
    if !plain.is_empty() {
        spans.push(Span::Text(plain));
    }
    spans
}

/// Like [`prose`] where nothing can be a link.
pub fn plain(project: &Project, text: &str) -> String {
    let words = prose(project, text).into_iter().map(|span| match span {
        Span::Text(text) => text,
        Span::Link(link) => format!("“{}”", link.label),
    });
    words.collect()
}

/// Like [`mention`], short enough for the middle of a sentence; a record with its year.
fn short(project: &Project, id: Id) -> Option<Link> {
    const LONGEST: usize = 48;
    let mut link = mention(project, id)?;
    if link.label.chars().count() > LONGEST {
        let cut: String = link.label.chars().take(LONGEST).collect();
        let cut = cut
            .rsplit_once(' ')
            .map_or(cut.as_str(), |(words, _)| words);
        link.label = format!("{}…", cut.trim_end_matches([',', '.', ':', ';']));
    }
    let year = project
        .record(id)
        .and_then(|r| r.date)
        .map(|d| d.year().to_string());
    if let Some(year) = year.filter(|year| !link.label.contains(year)) {
        link.label = format!("{}, {year}", link.label);
    }
    Some(link)
}

fn links(project: &Project, ids: impl IntoIterator<Item = Id>) -> Vec<Link> {
    ids.into_iter()
        .filter_map(|id| mention(project, id))
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaceLink {
    pub id: Id,
    pub name: String,
    /// With the places it lies in.
    pub path: String,
}

fn place_link(project: &Project, id: Id) -> Option<PlaceLink> {
    Some(PlaceLink {
        id,
        name: project.place(id)?.name.clone(),
        path: project.place_path(id),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecordView {
    pub id: Id,
    pub kind: RecordKind,
    pub title: String,
    pub date: Option<HistoricalDate>,
    pub date_text: String,
    pub page: String,
    pub parts: Vec<PartView>,
    pub url: String,
    pub language: String,
    pub transcription: String,
    pub unsettled: Vec<Unsettled>,
    /// Language and text.
    pub translations: Vec<(String, String)>,
    pub summary: Prose,
    pub doubts: Prose,
    pub people: Vec<Named>,
    pub audience: Option<String>,
    pub source: Option<SourceLine>,
}

/// A second reading that nobody has compared with the original yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Unsettled {
    /// Its number in the record.
    pub reading: usize,
    pub by: String,
    pub places: Vec<Difference>,
}

/// One image of a record.
#[derive(Debug, Clone, PartialEq)]
pub struct PartView {
    /// `scan 49`, or the title of a file.
    pub label: String,
    /// The entry alone; a size has to be added.
    pub image: String,
    /// The page it is on. Nothing for a document that a browser does not show.
    pub page: Option<Sight>,
}

/// A page or picture to be looked at closely.
#[derive(Debug, Clone, PartialEq)]
pub struct Sight {
    /// The record or file it belongs to.
    pub about: Id,
    pub title: String,
    pub label: String,
    /// Address of the entry alone and of the whole; a size has to be added.
    pub entry: String,
    pub page: String,
    /// Where on the page the entry stands.
    pub region: Option<Region>,
}

/// Somebody a record names.
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    pub name: String,
    pub role: String,
    pub detail: String,
    pub person: Option<Relative>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourceLine {
    pub id: Id,
    pub title: String,
    pub repository: String,
    pub call_number: String,
    pub url: String,
    pub quality: Quality,
}

fn source_line(project: &Project, id: Id) -> Option<SourceLine> {
    let s = project.source(id)?;
    Some(SourceLine {
        id,
        title: s.title.clone(),
        repository: s.repository.clone(),
        call_number: s.call_number.clone(),
        url: s.url.clone(),
        quality: s.quality,
    })
}

/// The unaltered file.
pub fn file_url(id: Id) -> String {
    format!("media/files/{id}")
}

/// A picture small enough for a column of text.
pub fn picture_url(id: Id) -> String {
    sized(&file_url(id), 1200)
}

/// The address of a picture whose longer side has this many pixels.
pub fn sized(url: &str, side: u32) -> String {
    let and = if url.contains('?') { '&' } else { '?' };
    format!("{url}{and}side={side}")
}

pub fn scan_url(source: Id, scan: u32) -> String {
    format!("media/scans/{source}/{scan}")
}

/// The page or picture an entry stands on, without its size. Nothing for a document.
pub fn page_url(project: &Project, source: Id, part: &Part) -> Option<String> {
    if let Some(scan) = part.scan {
        return Some(scan_url(source, scan));
    }
    let id = part.file?;
    file_card(project, id)?.is_picture.then(|| file_url(id))
}

/// One image of a record: the entry alone. The revision makes another address of it once it was cut anew,
/// because browsers keep pictures.
pub fn part_url(record: Id, n: usize, revision: u32) -> String {
    format!("media/records/{record}/{n}?rev={revision}")
}

/// The images of a record.
fn parts(project: &Project, id: Id) -> Vec<PartView> {
    let Some(r) = project.record(id) else {
        return Vec::new();
    };
    let part = |(n, part): (usize, &Part)| {
        let file = part.file.and_then(|id| project.file(id));
        let label = match (part.scan, file) {
            (Some(scan), _) => text::scans(&[[scan, scan]]),
            (None, Some(file)) => file.title.clone(),
            (None, None) => return None,
        };
        Some(PartView {
            image: part_url(id, n, project.revision(id)),
            page: page_url(project, r.source, part).map(|page| Sight {
                about: id,
                title: r.title.clone(),
                label: label.clone(),
                entry: part_url(id, n, project.revision(id)),
                page,
                region: part.region,
            }),
            label,
        })
    };
    r.parts.iter().enumerate().filter_map(part).collect()
}

/// Those of them that can be looked at closely.
pub fn sights(project: &Project, id: Id) -> Vec<Sight> {
    let parts = parts(project, id).into_iter();
    parts.filter_map(|p| p.page).collect()
}

pub fn record(project: &Project, lines: &Lines, id: Id) -> Option<RecordView> {
    let r = project.record(id)?;
    Some(RecordView {
        id,
        kind: r.kind,
        title: r.title.clone(),
        date: r.date,
        date_text: r.date_text.clone(),
        page: r.page.clone(),
        parts: parts(project, id),
        url: r.url.clone(),
        language: r.language.clone(),
        transcription: r.transcription.clone(),
        unsettled: r
            .readings
            .iter()
            .enumerate()
            .filter(|(_, reading)| !reading.settled)
            .map(|(n, reading)| Unsettled {
                reading: n,
                by: reading.by.clone(),
                places: compare(&r.transcription, &reading.text),
            })
            .filter(|u| !u.places.is_empty())
            .collect(),
        translations: r.translations.clone().into_iter().collect(),
        summary: prose(project, &r.summary),
        doubts: prose(project, &r.doubts),
        people: r
            .people
            .iter()
            .map(|m| Named {
                name: m.name.clone(),
                role: m.role.clone(),
                detail: m.detail.clone(),
                person: m.person.map(|id| relative(project, lines, id)),
            })
            .collect(),
        audience: text::audience(r.visible_to.as_deref().or_else(|| kept(project, r))),
        source: source_line(project, r.source),
    })
}

/// Who may see the document a record was read from, if it is kept from the public and the record with it.
fn kept<'a>(project: &'a Project, record: &Record) -> Option<&'a [String]> {
    let files = record.parts.iter().filter_map(|part| part.file);
    let mut files = files.filter_map(|id| project.get(id));
    files
        .find(|file| !file.is_published() && file.visible_to().is_some())?
        .visible_to()
}

fn records(project: &Project, lines: &Lines, ids: &[Id]) -> Vec<RecordView> {
    ids.iter()
        .filter_map(|id| record(project, lines, *id))
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClaimView {
    pub id: Id,
    pub kind: ClaimKind,
    /// What is claimed besides date and place, with the kind of a name.
    pub value: String,
    pub date: Option<HistoricalDate>,
    pub place: Option<PlaceLink>,
    pub house: String,
    pub other: Option<Relative>,
    pub parentage: Parentage,
    pub certainty: Certainty,
    pub note: Prose,
    pub audience: Option<String>,
    pub records: Vec<RecordView>,
}

fn claim(project: &Project, lines: &Lines, about: Id, id: Id, c: &Claim) -> ClaimView {
    let other = c
        .other
        .map(|other| if other == about { c.person } else { other });
    ClaimView {
        id,
        kind: c.kind,
        value: match c.name_type {
            Some(name_type) => text::named(&c.value, name_type),
            None => c.value.clone(),
        },
        date: c.date,
        place: c.place.and_then(|id| place_link(project, id)),
        house: text::house(&c.house),
        other: other.map(|id| relative(project, lines, id)),
        parentage: c.parentage,
        certainty: c.certainty,
        note: prose(project, &c.note),
        audience: text::audience(c.visible_to.as_deref()),
        records: records(project, lines, &c.records),
    }
}

/// A picture or document.
#[derive(Debug, Clone, PartialEq)]
pub struct FileCard {
    pub id: Id,
    pub title: String,
    pub date: Option<HistoricalDate>,
    /// Whether a browser can show it.
    pub is_picture: bool,
}

pub fn file_card(project: &Project, id: Id) -> Option<FileCard> {
    let f = project.file(id)?;
    Some(FileCard {
        id,
        title: f.title.clone(),
        date: f.date,
        // The formats the server hands out as pictures.
        is_picture: matches!(
            f.extension.as_str(),
            "jpg" | "jpeg" | "png" | "webp" | "gif"
        ),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct PersonView {
    pub person: Relative,
    pub relation: String,
    pub variants: Vec<String>,
    pub note: Prose,
    pub audience: Option<String>,
    pub photos: Vec<FileCard>,
    pub life: Vec<ClaimView>,
    pub work: Vec<ClaimView>,
    /// Parent claims, refuted ones included.
    pub parents: Vec<ClaimView>,
    /// With the claim that says nothing but that they were partners, if there is one.
    pub partners: Vec<(Relative, Option<Id>)>,
    pub children: Vec<ChildView>,
    pub findings: Vec<String>,
    pub stories: Vec<Link>,
    pub questions: Vec<(Id, String, Status)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChildView {
    pub person: Relative,
    /// The claim that they are a child of this person.
    pub link: Id,
    pub parentage: Parentage,
    pub certainty: Certainty,
}

pub fn person(
    project: &Project,
    lines: &Lines,
    findings: &[Finding],
    id: Id,
) -> Option<PersonView> {
    let p = project.person(id)?;
    let view = |(claim_id, c): (Id, &Claim)| claim(project, lines, id, claim_id, c);
    let all = project.claims_about(id);
    let (mut work, life): (Vec<_>, Vec<_>) = all
        .iter()
        .copied()
        .filter(|(_, c)| !matches!(c.kind, ClaimKind::Parent | ClaimKind::Partner))
        .partition(|(_, c)| c.kind > ClaimKind::Partner);
    work.sort_by_key(|(_, c)| c.date.map_or((i32::MAX, 0, 0), HistoricalDate::sort_key));

    let relation = project.root.and_then(|root| {
        let generation = *project.ancestors(root).get(&id)?;
        Some(text::relation(
            &text::ancestor(generation, p.sex),
            &person_name(project, root),
        ))
    });
    let of_kind = |kind: Kind| project.referrers(id).filter(move |from| from.kind == kind);
    Some(PersonView {
        person: relative(project, lines, id),
        relation: relation.unwrap_or_default(),
        variants: p.variants.clone(),
        note: prose(project, &p.note),
        audience: text::audience(p.visible_to.as_deref()),
        photos: of_kind(Kind::File)
            .filter_map(|id| file_card(project, id))
            .collect(),
        life: life.into_iter().map(view).collect(),
        work: work.into_iter().map(view).collect(),
        parents: all
            .iter()
            .copied()
            .filter(|(_, c)| c.kind == ClaimKind::Parent && c.person == id)
            .map(view)
            .collect(),
        partners: project
            .partners(id)
            .into_iter()
            .map(|partner| {
                let link = all.iter().find(|(_, c)| {
                    c.kind == ClaimKind::Partner
                        && (c.person == partner || c.other == Some(partner))
                });
                (relative(project, lines, partner), link.map(|(id, _)| *id))
            })
            .collect(),
        children: project
            .children(id)
            .into_iter()
            .map(|(child, claim, certainty)| {
                let parentage = project
                    .claim(claim)
                    .map_or(Parentage::Birth, |c| c.parentage);
                ChildView {
                    person: relative(project, lines, child),
                    link: claim,
                    parentage,
                    certainty,
                }
            })
            .collect(),
        findings: findings
            .iter()
            .filter(|f| f.about.contains(&id))
            .map(|f| f.message.replace('`', ""))
            .collect(),
        stories: links(project, of_kind(Kind::Story)),
        questions: of_kind(Kind::Question)
            .filter_map(|id| {
                let q = project.question(id)?;
                Some((id, q.title.clone(), q.status))
            })
            .collect(),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct LookupView {
    pub sought: Prose,
    pub outcome: Outcome,
    /// Where, as text: the source if it is known, and the scans read.
    pub place: String,
    pub note: Prose,
}

fn lookups(project: &Project, about: Id) -> Vec<LookupView> {
    let view = |l: &Lookup| {
        let source = l.source.and_then(|s| project.source(s));
        let source = source.map(|s| s.title.clone());
        let scans = (!l.scans.is_empty()).then(|| text::scans(&l.scans));
        LookupView {
            sought: prose(project, &l.sought),
            outcome: l.outcome,
            place: source
                .into_iter()
                .chain(scans)
                .collect::<Vec<_>>()
                .join(", "),
            note: prose(project, &l.note),
        }
    };
    project
        .referrers(about)
        .filter_map(|id| project.lookup(id))
        .map(view)
        .collect()
}

/// Everybody a claim about whom points to `id`: a record that is cited, or a place.
pub fn people_of(project: &Project, lines: &Lines, id: Id) -> Vec<Relative> {
    let mut people: Vec<Id> = project
        .referrers(id)
        .filter_map(|from| project.claim(from))
        .flat_map(|c| std::iter::once(c.person).chain(c.other))
        .collect();
    let born = |p: Id| project.born(p).map(HistoricalDate::sort_key);
    people.sort_by_key(|p| (born(*p).is_none(), born(*p), *p));
    people.dedup();
    people
        .into_iter()
        .map(|p| relative(project, lines, p))
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourceView {
    pub source: SourceLine,
    pub date: Option<HistoricalDate>,
    pub places: Vec<PlaceLink>,
    pub rights: String,
    pub note: Prose,
    pub records: Vec<RecordView>,
    pub lookups: Vec<LookupView>,
}

pub fn source(project: &Project, lines: &Lines, id: Id) -> Option<SourceView> {
    let s = project.source(id)?;
    let ids: Vec<Id> = project
        .referrers(id)
        .filter(|from| from.kind == Kind::Record)
        .collect();
    Some(SourceView {
        source: source_line(project, id)?,
        date: s.date,
        places: s
            .places
            .iter()
            .filter_map(|id| place_link(project, *id))
            .collect(),
        rights: s.rights.clone(),
        note: prose(project, &s.note),
        records: records(project, lines, &ids),
        lookups: lookups(project, id),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaceView {
    pub name: String,
    pub kind: String,
    /// The places around it, nearest first.
    pub around: Vec<PlaceLink>,
    pub inside: Vec<PlaceLink>,
    pub variants: Vec<String>,
    pub note: Prose,
    pub people: Vec<Relative>,
    pub sources: Vec<Link>,
    pub photos: Vec<FileCard>,
}

pub fn place(project: &Project, lines: &Lines, id: Id) -> Option<PlaceView> {
    let p = project.place(id)?;
    // The store refuses places that lie within themselves, so this ends.
    let around = std::iter::successors(p.within, |id| project.place(*id)?.within);
    let of_kind = |kind: Kind| project.referrers(id).filter(move |from| from.kind == kind);
    Some(PlaceView {
        name: p.name.clone(),
        kind: p.kind.clone(),
        around: around.filter_map(|id| place_link(project, id)).collect(),
        inside: of_kind(Kind::Place)
            .filter_map(|id| place_link(project, id))
            .collect(),
        variants: p.variants.clone(),
        note: prose(project, &p.note),
        people: people_of(project, lines, id),
        sources: links(project, of_kind(Kind::Source)),
        photos: of_kind(Kind::File)
            .filter_map(|id| file_card(project, id))
            .collect(),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileView {
    pub card: FileCard,
    pub place: Option<PlaceLink>,
    /// With where on the picture they are.
    pub people: Vec<(Relative, Option<Region>)>,
    pub source: Option<SourceLine>,
    pub rights: String,
    pub note: Prose,
    pub audience: Option<String>,
}

pub fn file(project: &Project, lines: &Lines, id: Id) -> Option<FileView> {
    let f = project.file(id)?;
    Some(FileView {
        card: file_card(project, id)?,
        place: f.place.and_then(|id| place_link(project, id)),
        people: f
            .people
            .iter()
            .map(|d| (relative(project, lines, d.person), d.region))
            .collect(),
        source: f.source.and_then(|id| source_line(project, id)),
        rights: f.rights.clone(),
        note: prose(project, &f.note),
        audience: text::audience(f.visible_to.as_deref()),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuestionView {
    pub id: Id,
    pub title: String,
    pub status: Status,
    pub text: Prose,
    pub persons: Vec<Relative>,
    pub supporting: Vec<RecordView>,
    pub opposing: Vec<RecordView>,
    pub next: Vec<Prose>,
    pub answer: Prose,
    pub lookups: Vec<LookupView>,
    pub letters: Vec<Link>,
}

pub fn questions(project: &Project, lines: &Lines) -> Vec<QuestionView> {
    project
        .questions()
        .map(|(id, q)| QuestionView {
            id,
            title: q.title.clone(),
            status: q.status,
            text: prose(project, &q.text),
            persons: q
                .persons
                .iter()
                .map(|p| relative(project, lines, *p))
                .collect(),
            supporting: records(project, lines, &q.supporting),
            opposing: records(project, lines, &q.opposing),
            next: q.next.iter().map(|n| prose(project, n)).collect(),
            answer: prose(project, &q.answer),
            lookups: lookups(project, id),
            letters: links(
                project,
                project
                    .referrers(id)
                    .filter(|from| from.kind == Kind::Request),
            ),
        })
        .collect()
}

/// A letter to an archive, office or relative.
#[derive(Debug, Clone, PartialEq)]
pub struct LetterView {
    pub id: Id,
    pub title: String,
    pub to: String,
    pub status: RequestStatus,
    pub sent: Option<HistoricalDate>,
    pub answered: Option<HistoricalDate>,
    pub text: String,
    pub answer: String,
    pub question: Option<Link>,
    pub records: Vec<RecordView>,
    pub files: Vec<FileCard>,
}

pub fn letters(project: &Project, lines: &Lines) -> Vec<LetterView> {
    let mut letters: Vec<LetterView> = project
        .requests()
        .map(|(id, r)| LetterView {
            id,
            title: r.title.clone(),
            to: r.to.clone(),
            status: r.status,
            sent: r.sent,
            answered: r.answered,
            text: r.text.clone(),
            answer: r.answer.clone(),
            question: r.question.and_then(|id| mention(project, id)),
            records: records(project, lines, &r.records),
            files: r
                .files
                .iter()
                .filter_map(|id| file_card(project, *id))
                .collect(),
        })
        .collect();
    // Whoever has waited longest comes first.
    letters.sort_by_key(|l| (l.sent.map(HistoricalDate::sort_key), l.id));
    letters
}

/// An entity to choose while its name is typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub id: Id,
    pub label: String,
    /// What tells it from others of the same name.
    pub detail: String,
}

/// Choices offered at once.
const OFFERED: usize = 8;

/// Whether every word of `query` is part of one of the names or another spelling of one of their words.
fn names_match<'a>(query: &str, names: impl IntoIterator<Item = &'a str>) -> bool {
    let words: Vec<(String, String)> = names
        .into_iter()
        .flat_map(str::split_whitespace)
        .map(|word| (name::fold(word), name::key(word)))
        .collect();
    query.split_whitespace().all(|wanted| {
        let (plain, key) = (name::fold(wanted), name::key(wanted));
        // Two letters are the key of half the village.
        let spelling = key.len() > 2;
        words
            .iter()
            .any(|(word, k)| word.contains(&plain) || (spelling && *k == key))
    })
}

pub fn find_people(project: &Project, query: &str) -> Vec<Choice> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    project
        .persons()
        .filter(|(_, p)| {
            let names = [&p.name].into_iter().chain(&p.variants);
            names_match(query, names.map(String::as_str))
        })
        .take(OFFERED)
        .map(|(id, p)| Choice {
            id,
            label: p.name.clone(),
            detail: text::lifespan(project.born(id), project.died(id)),
        })
        .collect()
}

pub fn find_places(project: &Project, query: &str) -> Vec<Choice> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    project
        .places()
        .filter(|(_, p)| {
            let names = [&p.name].into_iter().chain(&p.variants);
            names_match(query, names.map(String::as_str))
        })
        .take(OFFERED)
        .map(|(id, p)| Choice {
            id,
            label: p.name.clone(),
            detail: p
                .within
                .map(|id| project.place_path(id))
                .unwrap_or_default(),
        })
        .collect()
}

pub fn find_sources(project: &Project, query: &str) -> Vec<Choice> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    project
        .sources()
        .filter(|(_, s)| {
            names_match(
                query,
                [&s.title, &s.repository, &s.call_number].map(String::as_str),
            )
        })
        .take(OFFERED)
        .map(|(id, s)| Choice {
            id,
            label: s.title.clone(),
            detail: [&s.repository, &s.call_number]
                .into_iter()
                .filter(|part| !part.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
        })
        .collect()
}

/// What is said about somebody without a record, in a few words each.
pub fn unproven(project: &Project, person: Id) -> Vec<(Id, String)> {
    let told = |c: &Claim| {
        let other = c.other.map(|o| if o == person { c.person } else { o });
        let place = c.place.and_then(|id| project.place(id));
        let words = [
            text::claim(c.kind).to_owned(),
            other.map(|id| person_name(project, id)).unwrap_or_default(),
            c.value.clone(),
            c.date.map(text::date).unwrap_or_default(),
            place.map(|p| p.name.clone()).unwrap_or_default(),
        ];
        let words: Vec<String> = words.into_iter().filter(|w| !w.is_empty()).collect();
        words.join(" ")
    };
    let claims = project.claims_about(person).into_iter();
    claims
        .filter(|(_, c)| c.records.is_empty() && c.certainty != Certainty::Refuted)
        // Whose child somebody is belongs to the child.
        .filter(|(_, c)| c.kind != ClaimKind::Parent || c.person == person)
        .map(|(id, c)| (id, told(c)))
        .collect()
}

pub fn find_records(project: &Project, query: &str) -> Vec<Choice> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let source = |id| project.source(id).map_or("", |s| s.title.as_str());
    project
        .records()
        .filter(|(_, r)| {
            let people = r.people.iter().map(|m| m.name.as_str());
            names_match(query, people.chain([r.title.as_str(), source(r.source)]))
        })
        .take(OFFERED)
        .map(|(id, r)| {
            let date = r.date.map(text::date);
            Choice {
                id,
                label: r.title.clone(),
                detail: date
                    .into_iter()
                    .chain([source(r.source).to_owned()])
                    .collect::<Vec<_>>()
                    .join(", "),
            }
        })
        .collect()
}

/// Whose origin to ask for first: the nearest ancestor of `me` without parents who was born earliest.
pub fn first_question(project: &Project, me: Id) -> Option<Id> {
    let mut nearest = vec![me];
    // More generations than anybody knows by heart, and an end if somebody is their own ancestor.
    for _ in 0..8 {
        let ends = nearest.iter().copied();
        let ends = ends.filter(|id| project.birth_parents(*id).is_empty());
        let year = |id: &Id| project.born(*id).map_or(i32::MAX, |d| d.sort_key().0);
        if let Some(end) = ends.min_by_key(year) {
            return Some(end);
        }
        let parents = nearest.iter().flat_map(|id| project.birth_parents(*id));
        nearest = parents.map(|(id, _, _)| id).collect();
    }
    None
}

pub fn find_files(project: &Project, query: &str) -> Vec<Choice> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let cards = project.files().filter_map(|(id, _)| file_card(project, id));
    cards
        .filter(|f| f.is_picture && names_match(query, [f.title.as_str()]))
        .take(OFFERED)
        .map(|f| Choice {
            id: f.id,
            label: f.title,
            detail: f.date.map(text::date).unwrap_or_default(),
        })
        .collect()
}

/// Names and years of one person, prepared for searching.
#[derive(Debug, Clone, PartialEq)]
pub struct Findable {
    id: Id,
    /// Every word of every name, folded and as a key that ignores spelling.
    names: Vec<(String, String)>,
    years: Vec<i32>,
}

/// Everybody with all their names, ancestors on the chart first, then oldest first.
pub fn index(project: &Project, lines: &Lines) -> Vec<Findable> {
    let mut all: Vec<Findable> = project
        .persons()
        .map(|(id, p)| {
            let other_names = project.claims_about(id).into_iter().filter_map(|(_, c)| {
                (c.kind == ClaimKind::Name && c.certainty != Certainty::Refuted)
                    .then_some(c.value.as_str())
            });
            let names = [&p.name, &p.given, &p.surname]
                .into_iter()
                .chain(&p.variants)
                .map(String::as_str)
                .chain(other_names)
                .flat_map(str::split_whitespace)
                .map(|word| (name::fold(word), name::key(word)))
                .collect();
            let years = [project.born(id), project.died(id)];
            Findable {
                id,
                names,
                years: years
                    .into_iter()
                    .flatten()
                    .map(HistoricalDate::year)
                    .collect(),
            }
        })
        .collect();
    all.sort_by_key(|f| {
        (
            !lines.is_ancestor(f.id),
            project.born(f.id).map(HistoricalDate::sort_key),
        )
    });
    all
}

/// People matching every word of the query, by a part of a name, another spelling or a year: the first
/// `limit`, and how many there are. Those spelled like the query come first.
pub fn search(
    project: &Project,
    lines: &Lines,
    index: &[Findable],
    query: &str,
    limit: usize,
) -> (Vec<Relative>, usize) {
    let words: Vec<(String, String, Option<i32>)> = query
        .split_whitespace()
        .map(|word| (name::fold(word), name::key(word), word.parse().ok()))
        .collect();
    if words.is_empty() {
        return (Vec::new(), 0);
    }
    let matches = |f: &Findable, by_sound: bool| {
        words.iter().all(|(plain, key, year)| {
            year.is_some_and(|year| f.years.contains(&year))
                || f.names
                    .iter()
                    .any(|(n, k)| n.contains(plain) || (by_sound && !key.is_empty() && k == key))
        })
    };
    let (as_typed, by_sound): (Vec<_>, Vec<_>) = index
        .iter()
        .filter(|f| matches(f, true))
        .partition(|f| matches(f, false));
    let shown = as_typed
        .iter()
        .chain(&by_sound)
        .take(limit)
        .map(|f| relative(project, lines, f.id))
        .collect();
    (shown, as_typed.len() + by_sound.len())
}

/// Something other than a person that a search may find, with its text folded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    id: Id,
    title: String,
    text: String,
}

/// Whatever has a page of its own, except people; those that are read rather than looked up first.
pub fn entries(project: &Project) -> Vec<Entry> {
    let kinds = [
        Kind::Story,
        Kind::Place,
        Kind::Source,
        Kind::Record,
        Kind::Question,
        Kind::Request,
        Kind::File,
    ];
    let mut all: Vec<(usize, Entry)> = project
        .iter()
        .filter_map(|(id, entity)| {
            let place = kinds.iter().position(|k| *k == id.kind)?;
            let title = name::fold(&mention(project, id)?.label);
            let text = entity.searchable();
            Some((place, Entry { id, title, text }))
        })
        .collect();
    all.sort_by_key(|(place, entry)| (*place, entry.id));
    all.into_iter().map(|(_, entry)| entry).collect()
}

/// Entries with every word of the query in them, those with all of them in the title first: the first
/// `limit`, and how many there are. An id finds what it stands for.
pub fn search_entries(
    project: &Project,
    entries: &[Entry],
    query: &str,
    limit: usize,
) -> (Vec<Link>, usize) {
    let query = query.trim();
    if let Some(link) = query.parse().ok().and_then(|id| mention(project, id)) {
        return (vec![link], 1);
    }
    let words: Vec<String> = query.split_whitespace().map(name::fold).collect();
    // A single letter is in everything.
    if words.iter().all(|w| w.chars().count() < 2) {
        return (Vec::new(), 0);
    }
    let all_in = |text: &str| words.iter().all(|w| text.contains(w.as_str()));
    let (by_title, by_text): (Vec<_>, Vec<_>) = entries
        .iter()
        .filter(|e| all_in(&e.text))
        .partition(|e| all_in(&e.title));
    let shown = by_title
        .iter()
        .chain(&by_text)
        .take(limit)
        .filter_map(|e| mention(project, e.id))
        .collect();
    (shown, by_title.len() + by_text.len())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{
        chart::chart,
        fixture::{id, project},
    };

    fn lines(project: &Project) -> Lines {
        Lines::new(
            chart(
                project,
                id("P1"),
                &BTreeSet::new(),
                crate::chart::Detail::default(),
            )
            .as_ref(),
        )
    }

    #[test]
    fn a_person_keeps_refuted_claims_after_the_better_ones() {
        let project = project();
        let lines = lines(&project);
        let jan = person(&project, &lines, &[], id("P1")).unwrap();
        let births: Vec<Certainty> = jan
            .life
            .iter()
            .filter(|c| c.kind == ClaimKind::Birth)
            .map(|c| c.certainty)
            .collect();
        assert_eq!(births, [Certainty::Certain, Certainty::Refuted]);
        assert_eq!(jan.children[0].parentage, Parentage::Adoptive);
        let eva = person(&project, &lines, &[], id("P3")).unwrap();
        assert_eq!(eva.relation, "mother of Jan Novák");
        assert_eq!(eva.partners[0].0.name, "Petr Novák");
    }

    #[test]
    fn ids_in_prose_become_names() {
        let project = project();
        let shown = |text: &str| {
            let name = |span| match span {
                Span::Text(text) => text,
                Span::Link(link) => format!("<{} {}>", link.to, link.label),
            };
            prose(&project, text)
                .into_iter()
                .map(name)
                .collect::<String>()
        };
        assert_eq!(
            shown("Not P2 (R1), R99, XP1 or P1a; see C1."),
            "Not <P2 Petr Novák> (<R1 Baptism of Jan>), R99, XP1 or P1a; see <P1 Jan Novák: parent>."
        );
        assert_eq!(shown("Žádný, ani ř."), "Žádný, ani ř.");
    }

    #[test]
    fn search_ignores_spelling_and_knows_other_names_and_years() {
        let project = project();
        let lines = lines(&project);
        let index = index(&project, &lines);
        let find = |q: &str| {
            let (hits, all) = search(&project, &lines, &index, q, 10);
            assert_eq!(hits.len(), all);
            hits.into_iter().map(|h| h.id).collect::<Vec<_>>()
        };
        assert_eq!(find("dworzak").len(), 2);
        assert_eq!(find("vacl dvorak"), [id("P4")]);
        assert_eq!(find("Nowak 1801"), [id("P1")]);
        assert_eq!(find("Anna Malá"), [id("P5")]);
        assert!(find("Kowalski").is_empty() && find("  ").is_empty());

        let entries = entries(&project);
        let find = |q: &str| {
            let (hits, all) = search_entries(&project, &entries, q, 10);
            assert_eq!(hits.len(), all);
            hits.into_iter().map(|h| h.to).collect::<Vec<_>>()
        };
        let baptism = find("BAPTISM jan");
        assert!(baptism.contains(&id("R1")), "{baptism:?}");
        assert!(baptism.iter().all(|id| id.kind != Kind::Person));
        // Claims have no page, so their id leads to the person.
        assert_eq!((find("P2"), find("c1")), (vec![id("P2")], vec![id("P1")]));
        assert!(find("b").is_empty() && find("Kowalski").is_empty());
    }
}
