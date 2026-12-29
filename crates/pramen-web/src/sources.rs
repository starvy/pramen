//! What the tree rests on: every book, list and testimony, what was read from it and where one looked in vain.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use leptos::{either::Either, prelude::*, task::spawn_local};
use pramen_core::{
    HistoricalDate, Id, Kind, Project,
    model::{Outcome, Quality, RecordKind},
    name::fold,
};

use crate::{
    api,
    app::State,
    chart::Lines,
    editor::{EditButton, What},
    face::{Face, portrait},
    form::Options,
    icon::{Icon, icon},
    markdown::is_web,
    model::{self, FileCard, Relative, Sight, SourceView, part_url, scan_url, sized},
    record::{Files, Lookups, PersonLink, PlaceName, prose},
    route::{Page, href},
    text,
    viewer::Close,
    word,
};

/// Faces beside a source in the list, or names if nobody has a face.
const FACES: usize = 6;
const NAMES: usize = 2;
/// People named on its page.
const PEOPLE: usize = 12;
/// Scans shown before somebody asks for the rest.
const SCANS: usize = 12;

/// Which scans of each source are on this computer.
type Stored = BTreeMap<Id, Vec<u32>>;

/// A source as it stands on the shelf.
#[derive(Debug, Clone, PartialEq)]
struct Volume {
    id: Id,
    title: String,
    repository: String,
    call_number: String,
    date: Option<HistoricalDate>,
    quality: Quality,
    /// The first entry that has an image.
    image: Option<String>,
    records: usize,
    in_vain: usize,
    people: Vec<Relative>,
    has_faces: bool,
    more_people: usize,
}

/// The sources of one archive, or those that lie in none.
#[derive(Debug, Clone, PartialEq)]
struct Shelf {
    repository: String,
    volumes: Vec<Volume>,
}

/// Records of a source as one meets them when leafing through it.
fn in_order(project: &Project, source: Id) -> Vec<Id> {
    let records = project.referrers(source);
    let mut records: Vec<Id> = records.filter(|id| id.kind == Kind::Record).collect();
    records.sort_by_key(|id| {
        let record = project.record(*id);
        let scan = record.and_then(|r| r.parts.iter().find_map(|p| p.scan));
        let date = record.and_then(|r| r.date).map(HistoricalDate::sort_key);
        (scan.is_none(), scan, date.is_none(), date, *id)
    });
    records
}

/// Everybody whom the records name or prove something about, first those with the most records.
fn people(project: &Project, records: &[Id]) -> Vec<Id> {
    let mut times: HashMap<Id, usize> = HashMap::new();
    for record in records {
        let claims = project
            .referrers(*record)
            .filter_map(|id| project.claim(id));
        let mut here: Vec<Id> = claims
            .flat_map(|c| std::iter::once(c.person).chain(c.other))
            .collect();
        let named = project.record(*record).into_iter().flat_map(|r| &r.people);
        here.extend(named.filter_map(|m| m.person));
        here.sort_unstable();
        here.dedup();
        for person in here {
            *times.entry(person).or_default() += 1;
        }
    }
    let mut all: Vec<(Id, usize)> = times.into_iter().collect();
    all.sort_unstable_by_key(|(id, times)| (std::cmp::Reverse(*times), *id));
    all.into_iter().map(|(id, _)| id).collect()
}

fn volume(project: &Project, lines: &Lines, id: Id) -> Option<Volume> {
    let s = project.source(id)?;
    let records = in_order(project, id);
    let image = records.iter().find_map(|record| {
        let parts = &project.record(*record)?.parts;
        let n = parts
            .iter()
            .position(|p| model::page_url(project, id, p).is_some())?;
        Some(part_url(*record, n, project.revision(*record)))
    });
    let lookups = project.referrers(id).filter_map(|id| project.lookup(id));
    let all = people(project, &records);
    let faces = all.iter().filter(|p| portrait(project, **p).is_some());
    let faces: Vec<Id> = faces.copied().take(FACES).collect();
    let has_faces = !faces.is_empty();
    let people = if has_faces {
        faces
    } else {
        all.iter().copied().take(NAMES).collect()
    };
    Some(Volume {
        id,
        title: s.title.clone(),
        repository: s.repository.trim().to_owned(),
        call_number: s.call_number.clone(),
        date: s.date,
        quality: s.quality,
        image,
        records: records.len(),
        in_vain: lookups.filter(|l| l.outcome == Outcome::NotFound).count(),
        has_faces,
        more_people: all.len() - people.len(),
        people: people
            .into_iter()
            .map(|id| model::relative(project, lines, id))
            .collect(),
    })
}

/// By archive, then by title and years. Archives with one source follow those with more, side by side;
/// what lies in no archive, such as what the family tells, comes last.
fn shelves(mut volumes: Vec<Volume>) -> Vec<Shelf> {
    volumes.sort_by_cached_key(|v| {
        let start = v.date.map(HistoricalDate::sort_key);
        let place = (v.repository.is_empty(), fold(&v.repository));
        (place, fold(&v.title), start, v.id)
    });
    let mut shelves: Vec<Shelf> = Vec::new();
    for volume in volumes {
        match shelves.last_mut() {
            Some(shelf) if fold(&shelf.repository) == fold(&volume.repository) => {
                shelf.volumes.push(volume);
            }
            _ => shelves.push(Shelf {
                repository: volume.repository.clone(),
                volumes: vec![volume],
            }),
        }
    }
    // Keeps the order of the names otherwise.
    shelves.sort_by_key(|s| (s.repository.is_empty(), s.volumes.len() == 1));
    shelves
}

/// Every word stands somewhere in the title, the archive or the call number.
fn fits(volume: &Volume, words: &str) -> bool {
    let of = fold(&format!(
        "{} {} {}",
        volume.title, volume.repository, volume.call_number
    ));
    words.split_whitespace().all(|word| of.contains(word))
}

/// Asked anew when something changed, because scans arrive while agents work.
fn stored(state: State) -> RwSignal<Stored> {
    let stored = RwSignal::new(Stored::new());
    Effect::new(move |_| {
        state.project.track();
        spawn_local(async move {
            // Without an answer the page says nothing about scans.
            if let Ok(found) = api::scans().await {
                let _ = stored.try_set(found);
            }
        });
    });
    stored
}

#[component]
pub fn Sources() -> impl IntoView {
    let state = expect_context::<State>();
    let stored = stored(state);
    let all = Memo::new(move |_| {
        state.with(|p| {
            let volume = |lines: &Lines| {
                let ids = p.sources().map(|(id, _)| id);
                ids.filter_map(|id| volume(p, lines, id)).collect()
            };
            state.lines.with(volume)
        })
    });
    let only = RwSignal::new(None::<Quality>);
    let words = RwSignal::new(String::new());
    let options = move || {
        let there = |q: &Quality| all.with(|all: &Vec<Volume>| all.iter().any(|v| v.quality == *q));
        let kinds = [Quality::Original, Quality::Secondary, Quality::Oral];
        let kinds: Vec<_> = kinds.into_iter().filter(there).collect();
        // With one kind there is nothing to choose from.
        (kinds.len() > 1).then(|| {
            let kinds = kinds
                .into_iter()
                .map(|q| (Some(q), text::sources_that_are(q).to_owned()));
            std::iter::once((None, word::everything().to_owned()))
                .chain(kinds)
                .collect::<Vec<_>>()
        })
    };
    let shown = move || {
        let (only, words) = (only.get(), fold(&words.get()));
        let here = all.with(|all| {
            let here = all.iter().filter(|v| only.is_none_or(|q| q == v.quality));
            here.filter(|v| fits(v, &words)).cloned().collect()
        });
        let shelves = shelves(here);
        if shelves.is_empty() {
            return view! { <p class="lead">{word::no_match()}</p> }.into_any();
        }
        let named = shelves.len() > 1 || !shelves[0].repository.is_empty();
        let shelf = |shelf: Shelf| {
            let heading = if shelf.repository.is_empty() {
                word::no_archive().to_owned()
            } else {
                shelf.repository
            };
            let volumes = shelf.volumes.into_iter().map(|v| on_shelf(v, stored));
            view! {
                <section>
                    {named.then(|| view! { <h2>{heading}</h2> })}
                    <ul class="volumes">{volumes.collect_view()}</ul>
                </section>
            }
        };
        let shelves = shelves.into_iter().map(shelf).collect_view();
        view! { <div class="shelves">{shelves}</div> }.into_any()
    };
    view! {
        <div class="page sources">
            <h1>{word::sources()}</h1>
            <p class="lead">{word::sources_help()}</p>
            {move || if all.with(Vec::is_empty) {
                Either::Left(view! { <p class="lead">{word::no_sources()}</p> })
            } else {
                Either::Right(view! {
                    <div class="sieve">
                        {move || options().map(|options| view! { <Options legend=word::show() options value=only /> })}
                        <input type="search" placeholder=word::narrow() aria-label=word::narrow() bind:value=words />
                    </div>
                    {shown}
                })
            }}
        </div>
    }
}

/// The title is the only link to the source and covers the whole sheet; the faces lie above it.
fn on_shelf(v: Volume, stored: RwSignal<Stored>) -> impl IntoView {
    let id = v.id;
    let scans =
        Memo::new(move |_| stored.with(|s| s.get(&id).map_or((0, None), |scans| summary(scans))));
    let image = v.image;
    let front = move || {
        let first = scans.get().1.map(|scan| scan_url(id, scan));
        image.clone().or(first).map(|url| sized(&url, 700))
    };
    let original = v.quality == Quality::Original;
    let about = [
        Some(v.call_number).filter(|c| !c.is_empty()),
        v.date.map(text::covers),
        (!original).then(|| text::quality(v.quality).to_owned()),
    ];
    let about: Vec<String> = about.into_iter().flatten().collect();
    let (records, in_vain) = (v.records, v.in_vain);
    let counts = move || {
        let kept = scans.get().0;
        let counts = [
            (records > 0).then(|| text::records_read(records)),
            (kept > 0).then(|| text::scans_kept(kept)),
            (in_vain > 0).then(|| text::in_vain(in_vain)),
        ];
        let counts: Vec<String> = counts.into_iter().flatten().collect();
        if counts.is_empty() {
            word::nothing_read().to_owned()
        } else {
            counts.join(" · ")
        }
    };
    let people = v.people.into_iter().map(|person| {
        let Relative { id, name, line, .. } = person;
        if v.has_faces {
            view! { <li><a href=href(id) title=name.clone() aria-label=name><Face person=id line side=72 /></a></li> }.into_any()
        } else {
            view! { <li><a href=href(id)>{name}</a></li> }.into_any()
        }
    });
    view! {
        <li class="volume">
            {move || view! { <Front image=front() quality=v.quality /> }}
            <div>
                <h3><a href=Page::Source(id).href()>{v.title}</a></h3>
                <p class="soft">{about.join(" · ")}</p>
                <p class="counts">{counts}</p>
                <ul class=if v.has_faces { "faces" } else { "names" }>
                    {people.collect_view()}
                    {(v.more_people > 0).then(|| view! { <li class="soft">{format!("+{}", v.more_people)}</li> })}
                </ul>
            </div>
        </li>
    }
}

fn summary(scans: &[u32]) -> (usize, Option<u32>) {
    (scans.len(), scans.first().copied())
}

/// Decoration: a glimpse of the source, or a sign of what it is where there is no image on this computer.
#[component]
fn Front(image: Option<String>, quality: Quality) -> impl IntoView {
    let image = RwSignal::new(image);
    let sign = match quality {
        Quality::Oral => Icon::Person,
        Quality::Original | Quality::Secondary => Icon::Text,
    };
    view! {
        <div class="front" aria-hidden="true">
            {move || match image.get() {
                Some(src) => Either::Left(view! {
                    <img src=src alt="" loading="lazy" on:error=move |_| image.set(None) />
                }),
                None => Either::Right(icon(sign)),
            }}
        </div>
    }
}

/// An entry of a source, by its cut-out.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    id: Id,
    title: String,
    kind: RecordKind,
    date: Option<HistoricalDate>,
    sights: Vec<Sight>,
}

#[derive(Debug, Clone, PartialEq)]
struct Whole {
    source: SourceView,
    entries: Vec<Entry>,
    people: Vec<Relative>,
    more_people: usize,
    files: Vec<FileCard>,
}

fn whole(project: &Project, lines: &Lines, id: Id) -> Option<Whole> {
    let records = in_order(project, id);
    let people = people(project, &records);
    let entry = |id: &Id| {
        let r = project.record(*id)?;
        Some(Entry {
            id: *id,
            title: r.title.clone(),
            kind: r.kind,
            date: r.date,
            sights: model::sights(project, *id),
        })
    };
    // What a record shows is among the entries already.
    let shown = |file: &Id| {
        let records = records.iter().filter_map(|id| project.record(*id));
        records
            .flat_map(|r| &r.parts)
            .any(|p| p.file == Some(*file))
    };
    let files = project.referrers(id).filter(|id| id.kind == Kind::File);
    Some(Whole {
        source: model::source(project, lines, id)?,
        entries: records.iter().filter_map(entry).collect(),
        more_people: people.len().saturating_sub(PEOPLE),
        people: people
            .into_iter()
            .take(PEOPLE)
            .map(|id| model::relative(project, lines, id))
            .collect(),
        files: files
            .filter(|id| !shown(id))
            .filter_map(|id| model::file_card(project, id))
            .collect(),
    })
}

/// One source with everything that hangs on it.
#[component]
pub fn SourcePage(id: Id) -> impl IntoView {
    let state = expect_context::<State>();
    let stored = stored(state);
    let source = Memo::new(move |_| state.with(|p| state.lines.with(|lines| whole(p, lines, id))));
    let title = Memo::new(move |_| {
        state.with(|p| p.source(id).map(|s| s.title.clone()).unwrap_or_default())
    });
    let scans = Memo::new(move |_| stored.with(|s| s.get(&id).cloned().unwrap_or_default()));
    let leaves = move || {
        let scans = scans.get();
        (!scans.is_empty()).then(|| view! { <Leaves id title=title.get() scans /> })
    };
    view! {
        <div class="page source">
            <p class="back"><a href=Page::Sources.href()>{word::all_sources()}</a></p>
            {move || match source.get() {
                Some(whole) => Either::Left(view! {
                    {heading(whole.source.clone())}
                    {(whole.entries.is_empty()).then(|| view! { <p class="unread">{word::nothing_read()}</p> })}
                    {about(whole.people, whole.more_people)}
                    {entries(whole.entries)}
                    {(!whole.files.is_empty()).then(|| view! {
                        <section><h2>{text::gallery_part(crate::gallery::Part::Documents)}</h2><Files files=whole.files /></section>
                    })}
                    <Lookups lookups=whole.source.lookups />
                }),
                None => Either::Right(view! { <p class="lead">{word::gone()}</p> }),
            }}
            {leaves}
        </div>
    }
}

fn heading(s: SourceView) -> impl IntoView {
    let place = [s.source.repository, s.source.call_number];
    let place = place.into_iter().filter(|s| !s.is_empty());
    let original = s.source.quality == Quality::Original;
    let about: Vec<String> = place
        .chain(s.date.map(text::covers))
        .chain((!original).then(|| text::quality(s.source.quality).to_owned()))
        .collect();
    let places = s.places.into_iter().enumerate().map(|(n, place)| {
        view! { {(n > 0).then_some(", ")}<PlaceName place /> }
    });
    let places = places.collect_view();
    view! {
        <header>
            <h1>{s.source.title.clone()}</h1>
            <p class="lead">{about.join(" · ")}</p>
            {(!places.is_empty()).then(|| view! { <p class="where">{places}</p> })}
            {(!s.note.is_empty()).then(|| view! { <p class="note">{prose(s.note)}</p> })}
            {(!s.rights.is_empty()).then(|| view! { <p class="where">{word::rights()}": "{s.rights}</p> })}
            <div class="actions">
                {is_web(&s.source.url).then(|| view! {
                    <a class="plain-button" href=s.source.url target="_blank" rel="noreferrer noopener">{word::open_source()}</a>
                })}
                <EditButton on=s.source.id what=What::Entry label=text::edit(&s.source.title) worded=true />
            </div>
        </header>
    }
}

fn about(people: Vec<Relative>, more: usize) -> impl IntoView {
    (!people.is_empty()).then(|| {
        view! {
            <section>
                <h2>{word::concerns()}</h2>
                <ul class="about">
                    {people.into_iter().map(|person| view! { <li><PersonLink person /></li> }).collect_view()}
                    {(more > 0).then(|| view! { <li class="soft">{text::more(more)}</li> })}
                </ul>
            </section>
        }
    })
}

/// In the viewer one goes on from one entry to the next.
fn entries(entries: Vec<Entry>) -> impl IntoView {
    let all: Vec<Sight> = entries.iter().flat_map(|e| e.sights.clone()).collect();
    let all = Arc::new(all);
    let mut at = 0;
    let mut card = |entry: Entry| {
        let first = at;
        at += entry.sights.len();
        let label = entry.sights.first().map(|s| s.label.clone());
        let about = std::iter::once(text::record(entry.kind).to_owned())
            .chain(entry.date.map(text::date))
            .chain(label);
        let image = if entry.sights.is_empty() {
            Either::Left(view! { <span class="blank">{icon(Icon::Text)}</span> })
        } else {
            Either::Right(view! { <Close all=Arc::clone(&all) at=first side=1000 /> })
        };
        view! {
            <li>
                {image}
                <a class="title" href=href(entry.id)>{entry.title}</a>
                <span class="soft">{about.collect::<Vec<_>>().join(" · ")}</span>
            </li>
        }
    };
    (!entries.is_empty()).then(|| {
        view! {
            <section>
                <h2>{word::records()}</h2>
                <ul class="entries">{entries.into_iter().map(&mut card).collect_view()}</ul>
            </section>
        }
    })
}

/// The scans on this computer, to leaf through.
#[component]
fn Leaves(id: Id, title: String, scans: Vec<u32>) -> impl IntoView {
    let whole = RwSignal::new(scans.len() <= SCANS);
    let count = scans.len();
    let sight = |scan: &u32| Sight {
        about: id,
        title: title.clone(),
        label: text::scans(&[[*scan, *scan]]),
        entry: scan_url(id, *scan),
        page: scan_url(id, *scan),
        region: None,
    };
    let all: Arc<Vec<Sight>> = Arc::new(scans.iter().map(sight).collect());
    let shown = move || {
        let count = if whole.get() { count } else { SCANS };
        let leaf = |(at, scan): (usize, &u32)| {
            view! {
                <li>
                    <Close all=Arc::clone(&all) at side=320 />
                    <span class="soft">{*scan}</span>
                </li>
            }
        };
        let leaves = scans.iter().enumerate().take(count);
        leaves.map(leaf).collect_view()
    };
    view! {
        <section>
            <h2>{word::scans()}" "<small>{count}</small></h2>
            <ul class="leaves">{shown}</ul>
            <button class="plain-button" hidden=move || whole.get() on:click=move |_| whole.set(true)>
                {text::show_all(count)}
            </button>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{id, project};

    fn volume(n: u32, repository: &str, title: &str) -> Volume {
        let project = project();
        let mut volume = super::volume(&project, &Lines::default(), id("S1")).unwrap();
        volume.id.number = n;
        volume.repository = repository.to_owned();
        volume.title = title.to_owned();
        volume
    }

    #[test]
    fn a_source_knows_what_was_read_from_it_and_about_whom() {
        let volume = volume(1, "", "Births");
        assert_eq!((volume.records, volume.in_vain), (1, 0));
        assert_eq!(
            (volume.people.len(), volume.more_people),
            (NAMES, FACES + 4 - NAMES)
        );
    }

    #[test]
    fn sources_stand_by_archive_and_those_in_none_come_last() {
        let shelves = shelves(vec![
            volume(1, "", "What grandmother told"),
            volume(2, "Town archive", "Census"),
            volume(3, "Čáslav", "Births"),
            volume(4, "town archive", "Burials"),
            volume(5, "Dresden", "Lists"),
        ]);
        let order: Vec<(&str, Vec<u32>)> = shelves
            .iter()
            .map(|s| {
                let ids = s.volumes.iter().map(|v| v.id.number);
                (s.repository.as_str(), ids.collect())
            })
            .collect();
        assert_eq!(
            order,
            [
                ("town archive", vec![4, 2]),
                ("Čáslav", vec![3]),
                ("Dresden", vec![5]),
                ("", vec![1]),
            ]
        );
    }

    #[test]
    fn words_are_sought_in_title_archive_and_call_number() {
        let mut volume = volume(1, "Dresden", "Křty Lhota");
        volume.call_number = "12-7".to_owned();
        assert!(fits(&volume, "krty dresden"));
        assert!(fits(&volume, "12-7"));
        assert!(!fits(&volume, "krty vienna"));
    }
}
