//! Everything there is to look at: photographs, documents, and the entries of the records.

use std::sync::Arc;

use leptos::{either::Either, prelude::*};
use pramen_core::{HistoricalDate, Id, Project, model::RecordKind, name::fold};

use crate::{
    app::State,
    form::Options,
    model::{self, FileCard, Sight},
    record::Files,
    route::href,
    text,
    viewer::Close,
    word,
};

/// The kinds of things there are, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Photos,
    Births,
    Marriages,
    Deaths,
    OtherRecords,
    Documents,
}

impl Part {
    const ALL: [Self; 6] = [
        Self::Photos,
        Self::Births,
        Self::Marriages,
        Self::Deaths,
        Self::OtherRecords,
        Self::Documents,
    ];

    const fn of(kind: RecordKind) -> Self {
        match kind {
            RecordKind::Birth => Self::Births,
            RecordKind::Marriage => Self::Marriages,
            RecordKind::Death => Self::Deaths,
            RecordKind::Photo => Self::Photos,
            _ => Self::OtherRecords,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Item {
    part: Part,
    id: Id,
    title: String,
    date: Option<HistoricalDate>,
    sights: Vec<Sight>,
    file: Option<FileCard>,
}

fn items(project: &Project) -> Vec<Item> {
    let shown_by_records = |id: Id| {
        let mut records = project.records();
        records.any(|(_, r)| r.parts.iter().any(|p| p.file == Some(id)))
    };
    let files = project.files().filter(|(id, _)| !shown_by_records(*id));
    let files = files.filter_map(|(id, _)| {
        let file = model::file_card(project, id)?;
        Some(Item {
            part: if file.is_picture {
                Part::Photos
            } else {
                Part::Documents
            },
            id,
            title: file.title.clone(),
            date: file.date,
            sights: Vec::new(),
            file: Some(file),
        })
    });
    let records = project.records().map(|(id, r)| Item {
        part: Part::of(r.kind),
        id,
        title: r.title.clone(),
        date: r.date,
        sights: model::sights(project, id),
        file: None,
    });
    let mut items: Vec<Item> = files
        .chain(records.filter(|r| !r.sights.is_empty()))
        .collect();
    // What has no date comes last.
    items.sort_by_key(|i| (i.date.is_none(), i.date.map(HistoricalDate::sort_key), i.id));
    items
}

#[component]
pub fn Gallery() -> impl IntoView {
    let state = expect_context::<State>();
    let all = Memo::new(move |_| state.with(items));
    let only = RwSignal::new(None::<Part>);
    let words = RwSignal::new(String::new());
    let found = Memo::new(move |_| {
        let words = fold(&words.get());
        let words: Vec<&str> = words.split_whitespace().collect();
        all.with(|all| {
            let fits = |i: &&Item| {
                let title = fold(&i.title);
                words.iter().all(|w| title.contains(w))
            };
            all.iter().filter(fits).cloned().collect::<Vec<_>>()
        })
    });
    let options = move || {
        let there = |part: &Part| all.with(|all| all.iter().any(|i| i.part == *part));
        let parts = Part::ALL.into_iter().filter(there);
        let parts = parts.map(|part| (Some(part), text::gallery_part(part).to_owned()));
        std::iter::once((None, word::everything().to_owned()))
            .chain(parts)
            .collect::<Vec<_>>()
    };
    let section = move |part: Part| {
        let here = found.with(|f| {
            let here = f.iter().filter(|i| i.part == part);
            here.cloned().collect::<Vec<_>>()
        });
        let wanted = only.get().is_none_or(|only| only == part);
        (wanted && !here.is_empty()).then(|| {
            let (files, records): (Vec<_>, Vec<_>) =
                here.into_iter().partition(|i| i.file.is_some());
            let files: Vec<_> = files.into_iter().filter_map(|i| i.file).collect();
            view! {
                <section>
                    <h2>{text::gallery_part(part)}</h2>
                    {(!files.is_empty()).then(|| view! { <Files files /> })}
                    {(!records.is_empty()).then(|| entries(records))}
                </section>
            }
        })
    };
    view! {
        <div class="page gallery">
            <h1>{word::gallery()}</h1>
            {move || if all.with(Vec::is_empty) {
                Either::Left(view! { <p class="lead">{word::no_pictures()}</p> })
            } else {
                Either::Right(view! {
                    <div class="sieve">
                        <Options legend=word::show() options=options() value=only />
                        <input type="search" placeholder=word::narrow() aria-label=word::narrow() bind:value=words />
                    </div>
                    {move || found.with(Vec::is_empty).then(|| view! { <p class="lead">{word::no_match()}</p> })}
                    {move || Part::ALL.into_iter().map(section).collect_view()}
                })
            }}
        </div>
    }
}

/// The beginning of each entry. In the viewer one goes on from one to the next.
fn entries(items: Vec<Item>) -> impl IntoView {
    let all: Vec<Sight> = items.iter().flat_map(|i| i.sights.clone()).collect();
    let all = Arc::new(all);
    let mut at = 0;
    let mut card = |item: Item| {
        let first = at;
        at += item.sights.len();
        view! {
            <li>
                <Close all=Arc::clone(&all) at=first side=1000 />
                <a href=href(item.id)>{item.title}</a>
                {item.date.map(|d| view! { <span class="soft">{text::date(d)}</span> })}
            </li>
        }
    };
    view! { <ul class="entries">{items.into_iter().map(&mut card).collect_view()}</ul> }
}

#[cfg(test)]
mod tests {
    use pramen_core::Kind;

    use super::*;
    use crate::fixture::project;

    #[test]
    fn records_with_images_are_in_order_of_time() {
        let items = items(&project());
        assert!(
            items
                .iter()
                .all(|i| i.id.kind != Kind::Record || !i.sights.is_empty())
        );
        let dates: Vec<_> = items
            .iter()
            .filter_map(|i| i.date.map(HistoricalDate::sort_key))
            .collect();
        assert!(dates.is_sorted());
    }
}
