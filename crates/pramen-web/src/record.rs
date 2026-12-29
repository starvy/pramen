//! Parts that several views share: links to people, certainty, and a record with its images.

use std::sync::Arc;

use leptos::prelude::*;
use pramen_core::{
    Id,
    model::{Certainty, Quality},
};

use crate::{
    app::State,
    editor::{What, or_form},
    face::Face,
    icon::{Icon, icon},
    markdown::is_web,
    model::{
        FileCard, Link, LookupView, Named, PartView, PlaceLink, Prose, RecordView, Relative, Sight,
        SourceLine, Span, Unsettled, picture_url, sized,
    },
    research::SettleForm,
    route::href,
    text,
    viewer::Close,
    word,
};

/// Small mark that says how sure a claim is: filled, half, empty or crossed.
#[component]
pub fn Mark(certainty: Certainty) -> impl IntoView {
    let shape = match certainty {
        Certainty::Certain => {
            view! { <circle cx="8" cy="8" r="6" fill="currentColor" /> }.into_any()
        }
        Certainty::Probable => {
            view! { <path d="M8 2a6 6 0 0 1 0 12z" fill="currentColor" /> }.into_any()
        }
        Certainty::Possible => ().into_any(),
        Certainty::Refuted => view! { <path d="M5 5l6 6M11 5l-6 6" /> }.into_any(),
    };
    view! {
        <svg viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="8" cy="8" r="6" />
            {shape}
        </svg>
    }
}

/// The mark with its word.
#[component]
pub fn Badge(certainty: Certainty) -> impl IntoView {
    view! {
        <span class=format!("badge is-{}", certainty.as_str()) title=text::certainty_help(certainty)>
            <Mark certainty />
            {text::certainty(certainty)}
        </span>
    }
}

/// A person's name in the ink of their line, leading to them.
#[component]
pub fn PersonLink(person: Relative) -> impl IntoView {
    view! {
        <a class=format!("person {}", person.line.class()) href=href(person.id)>
            <Face person=person.id line=person.line side=72 />
            <span class="name">{person.name}</span>
            {(!person.dates.is_empty()).then(|| view! { <span class="dates">{person.dates}</span> })}
        </a>
    }
}

/// A place by its own name; the places around it are in the tooltip and on its page.
#[component]
pub fn PlaceName(place: PlaceLink) -> impl IntoView {
    view! { <a href=href(place.id) title=place.path>{place.name}</a> }
}

/// Shown where something is not for everybody.
#[component]
pub fn Audience(of: Option<String>) -> impl IntoView {
    of.map(|who| view! { <span class="audience">{who}</span> })
}

/// Entities by name, one per line.
#[component]
pub fn Links(links: Vec<Link>) -> impl IntoView {
    view! {
        <ul class="links">
            {links.into_iter().map(|l| view! { <li><a href=href(l.to)>{l.label}</a></li> }).collect_view()}
        </ul>
    }
}

/// Pictures uncropped, each at its own proportions; documents as links.
#[component]
pub fn Files(files: Vec<FileCard>) -> impl IntoView {
    view! {
        <ul class="files">
            {files.into_iter().map(|f| {
                let FileCard { id, title, date, is_picture } = f;
                view! {
                    <li class:document=!is_picture>
                        <a href=href(id)>
                            {is_picture.then(|| view! { <Picture src=picture_url(id) alt=title.clone() /> })}
                            <span class="caption">{title}{date.map(|d| format!(", {}", text::date(d)))}</span>
                        </a>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

/// An image, or a word that it is missing: scans of an archive are not always kept on this computer.
#[component]
pub fn Picture(src: String, alt: String) -> impl IntoView {
    let missing = RwSignal::new(false);
    view! {
        <Show
            when=move || !missing.get()
            fallback=|| view! { <span class="missing">{word::no_image()}</span> }
        >
            <img src=src.clone() alt=alt.clone() loading="lazy" on:error=move |_| missing.set(true) />
        </Show>
    }
}

/// A glimpse of the page beside the title of a record, or a sheet of paper if there is no image.
#[component]
fn Thumb(of: Option<String>) -> impl IntoView {
    let missing = RwSignal::new(of.is_none());
    view! {
        <span class="thumb" aria-hidden="true">
            {move || if missing.get() {
                icon(Icon::Text).into_any()
            } else {
                view! { <img src=of.clone() alt="" loading="lazy" on:error=move |_| missing.set(true) /> }.into_any()
            }}
        </span>
    }
}

/// Text with links to what it mentions.
pub fn prose(text: Prose) -> impl IntoView {
    text.into_iter()
        .map(|span| match span {
            Span::Text(text) => text.into_any(),
            Span::Link(link) => view! { <a href=href(link.to)>{link.label}</a> }.into_any(),
        })
        .collect_view()
}

fn passage(
    heading: String,
    class: &'static str,
    language: String,
    body: Prose,
) -> Option<impl IntoView + use<>> {
    (!body.is_empty()).then(|| {
        view! {
            <div class=format!("passage {class}")>
                <h4>{heading}</h4>
                <p lang=(!language.is_empty()).then_some(language)>{prose(body)}</p>
            </div>
        }
    })
}

/// Words of a record, in which nothing is a link.
fn as_written(text: &str) -> Prose {
    let text = text.trim();
    (!text.is_empty())
        .then(|| Span::Text(text.to_owned()))
        .into_iter()
        .collect()
}

fn outside(url: String) -> Option<impl IntoView> {
    is_web(&url).then(|| {
        view! {
            <a class="outside" href=url target="_blank" rel="noreferrer noopener">{word::open_source()}</a>
        }
    })
}

/// Where a record or file comes from.
#[component]
pub fn Citation(
    source: SourceLine,
    /// Page and scans.
    #[prop(default = String::new())]
    at: String,
    /// Link to the very entry; that of the source is used if there is none.
    #[prop(default = String::new())]
    url: String,
) -> impl IntoView {
    let place = [source.repository, source.call_number, at]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    view! {
        <p class="citation">
            <a href=href(source.id)>{source.title}</a>
            {(!place.is_empty()).then(|| format!(". {place}"))}
            {(source.quality != Quality::Original)
                .then(|| view! { " " <em>{format!("({})", text::quality(source.quality))}</em> })}
            " "
            {outside(if url.is_empty() { source.url } else { url })}
        </p>
    }
}

/// The images of a record, each opening in the viewer.
fn parts(parts: Vec<PartView>, title: &str) -> impl IntoView + use<> {
    let sights = Arc::new(sights(&parts));
    let mut at = 0;
    let mut figure = |part: PartView| {
        let PartView { label, image, page } = part;
        let picture = if page.is_some() {
            at += 1;
            let all = Arc::clone(&sights);
            view! { <Close all at=at - 1 side=1600 /> }.into_any()
        } else {
            let alt = format!("{title}, {label}");
            view! { <Picture src=sized(&image, 1600) alt /> }.into_any()
        };
        view! { <figure class="scan">{picture}<figcaption>{label}</figcaption></figure> }
    };
    parts.into_iter().map(&mut figure).collect_view()
}

/// Those that can be looked at closely.
fn sights(parts: &[PartView]) -> Vec<Sight> {
    parts.iter().filter_map(|p| p.page.clone()).collect()
}

fn named(people: Vec<Named>) -> Option<impl IntoView> {
    (!people.is_empty()).then(|| {
        view! {
            <div class="passage">
                <h4>{word::named()}</h4>
                <ul class="named">
                    {people.into_iter().map(|p| view! {
                        <li>
                            {(!p.role.is_empty()).then(|| view! { <span class="role">{text::role_in_record(&p.role)}</span> })}
                            <div>
                                <span class="as-written">{p.name}</span>
                                {(!p.detail.is_empty()).then(|| view! { <span class="detail">{p.detail}</span> })}
                            </div>
                            {p.person.map(|person| view! { <PersonLink person /> })}
                        </li>
                    }).collect_view()}
                </ul>
            </div>
        }
    })
}

/// Where a second reader read something else, and the way to decide it. That stands on the page of the
/// record, next to its image.
fn differently(record: Id, unsettled: Unsettled, whole: bool) -> impl IntoView {
    let state = expect_context::<State>();
    let Unsettled {
        reading,
        by,
        places,
    } = unsettled;
    let what = What::Settle(reading);
    let shown = move || {
        view! {
            <div class="passage doubts">
                <h4>{text::read_differently(&by)}</h4>
                {places.iter().map(|place| view! { <p>{text::difference(place)}</p> }).collect_view()}
                <button
                    class="plain-button"
                    hidden=move || state.is_closed()
                    on:click=move |_| state.open_form(record, what)
                >
                    {word::decide()}
                </button>
            </div>
        }
        .into_any()
    };
    if whole {
        let form = move || view! { <SettleForm record reading /> }.into_any();
        or_form(state, record, what, shown, form).into_any()
    } else {
        shown()
    }
}

/// What a record says: word for word, in plain words, and translated.
pub fn words(r: &RecordView) -> impl IntoView + use<> {
    let translations = r.translations.iter().map(|(code, body)| {
        let heading = text::translation(code);
        passage(heading, "translated", code.clone(), as_written(body))
    });
    view! {
        {passage(
            text::in_language(word::transcription(), &r.language),
            "original",
            r.language.clone(),
            as_written(&r.transcription),
        )}
        {passage(word::summary().into(), "plain", String::new(), r.summary.clone())}
        {translations.collect_view()}
    }
}

/// Everything known about a record, without its title: the image first, then what it says.
#[component]
pub fn RecordBody(
    record: RecordView,
    /// Whether this is its own page and not a list.
    #[prop(optional)]
    whole: bool,
) -> impl IntoView {
    let r = record;
    let scans: Vec<String> = r.parts.iter().map(|p| p.label.clone()).collect();
    let at = std::iter::once(r.page.clone())
        .chain(scans)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    view! {
        <div class="record-body">
            {parts(r.parts.clone(), &r.title)}
            {words(&r)}
            {r.unsettled.into_iter().map(|u| differently(r.id, u, whole)).collect_view()}
            {passage(word::doubts().into(), "doubts", String::new(), r.doubts)}
            {named(r.people)}
            {r.source.map(|source| view! { <Citation source at url=r.url /> })}
        </div>
    }
}

/// Records as titles that open in place.
#[component]
pub fn RecordList(records: Vec<RecordView>) -> impl IntoView {
    (!records.is_empty()).then(|| {
        view! {
            <ul class="records">
                {records
                    .into_iter()
                    .map(|r| view! {
                        <li>
                            <details>
                                <summary>
                                    <Thumb of=r.parts.first().map(|p| sized(&p.image, 160)) />
                                    <span class="kind">{text::record(r.kind)}</span>
                                    <span class="title">{r.title.clone()}</span>
                                    <Audience of=r.audience.clone() />
                                </summary>
                                <RecordBody record=r />
                            </details>
                        </li>
                    })
                    .collect_view()}
            </ul>
        }
    })
}

/// Searches that were made, above all those that found nothing.
#[component]
pub fn Lookups(lookups: Vec<LookupView>) -> impl IntoView {
    (!lookups.is_empty()).then(|| {
        view! {
            <section class="lookups">
                <h3>{word::searched()}</h3>
                <ul>
                    {lookups
                        .into_iter()
                        .map(|l| view! {
                            <li>
                                <span class="outcome">{text::outcome(l.outcome)}</span>
                                <div>
                                    <p>{prose(l.sought)}</p>
                                    <p class="where">{l.place}</p>
                                    {(!l.note.is_empty()).then(|| view! { <p class="where">{prose(l.note)}</p> })}
                                </div>
                            </li>
                        })
                        .collect_view()}
                </ul>
            </section>
        }
    })
}
