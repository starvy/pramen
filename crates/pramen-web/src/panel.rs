//! The panel over the page: a person, a record, a source, a place or a file.

use leptos::{html, prelude::*};
use pramen_core::{
    Id, Kind,
    model::{Certainty, Parentage},
};

use crate::{
    app::State,
    chart::Line,
    model::{self, ClaimView, FileView, PersonView, PlaceView, Prose, Relative, SourceView},
    record::{
        Audience, Badge, Citation, Files, Links, Lookups, PersonLink, Picture, PlaceName,
        RecordBody, RecordList, prose,
    },
    route::{Page, Route, href},
    text,
};

#[component]
pub fn Panel() -> impl IntoView {
    let state = expect_context::<State>();
    let shown = Memo::new(move |_| match state.route.get() {
        Route::Panel(id) if matches!(id.kind, Kind::Claim | Kind::Lookup) => {
            Some(state.with(|p| model::mention(p, id)).map_or(id, |l| l.to))
        }
        Route::Panel(id) => Some(id),
        _ => None,
    });
    let element = NodeRef::<html::Aside>::new();
    // A new entry starts at its top and takes the focus, so the keyboard continues inside it.
    Effect::new(move |_| {
        if shown.get().is_some()
            && let Some(el) = element.get()
        {
            el.set_scroll_top(0);
            let _ = el.focus();
        }
    });
    let open = Memo::new(move |_| shown.get().is_some());
    view! {
        <Show when=move || open.get()>
            <aside class="panel" node_ref=element tabindex="-1">
                <button class="close" title=text::CLOSE aria-label=text::CLOSE on:click=move |_| state.close_panel()>
                    <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4 4l12 12M16 4L4 16" /></svg>
                </button>
                {move || shown.get().map(|id| entry(state, id))}
            </aside>
        </Show>
    }
}

/// The view of one entity, redrawn only when something it shows changes.
fn entry(state: State, id: Id) -> AnyView {
    match id.kind {
        Kind::Record => follow(
            state,
            move |p, lines| {
                let users = model::people_of(p, lines, id);
                model::record(p, lines, id).map(|r| (r, users))
            },
            |(record, users)| record_view(record, users).into_any(),
        ),
        Kind::Source => follow(
            state,
            move |p, lines| model::source(p, lines, id),
            |s| source_view(s).into_any(),
        ),
        Kind::Place => {
            let at = move || state.with(|p| p.place(id).and_then(|p| p.at));
            follow(
                state,
                move |p, lines| model::place(p, lines, id),
                move |p| place_view(p, at()).into_any(),
            )
        }
        Kind::File => follow(
            state,
            move |p, lines| model::file(p, lines, id),
            |f| file_view(f).into_any(),
        ),
        _ => follow(
            state,
            move |p, lines| state.findings.with(|f| model::person(p, lines, f, id)),
            move |p| person_view(state, p).into_any(),
        ),
    }
}

fn follow<T: Clone + PartialEq + Send + Sync + 'static>(
    state: State,
    find: impl Fn(&pramen_core::Project, &crate::chart::Lines) -> Option<T> + Send + Sync + 'static,
    show: impl Fn(T) -> AnyView + Send + 'static,
) -> AnyView {
    let found = Memo::new(move |_| state.with(|p| state.lines.with(|lines| find(p, lines))));
    (move || match found.get() {
        Some(found) => show(found),
        None => view! { <p class="gone">{text::GONE}</p> }.into_any(),
    })
    .into_any()
}

/// Name, dates and what else belongs at the top.
fn heading(over: impl IntoView, title: String, under: impl IntoView) -> impl IntoView {
    view! {
        <header>
            {over}
            <h1>{title}</h1>
            {under}
        </header>
    }
}

fn line(class: &'static str, body: String) -> Option<impl IntoView> {
    (!body.is_empty()).then(|| view! { <p class=class>{body}</p> })
}

fn note(body: Prose) -> Option<impl IntoView> {
    (!body.is_empty()).then(|| view! { <p class="note">{prose(body)}</p> })
}

fn person_view(state: State, p: PersonView) -> impl IntoView {
    let nothing = p.life.is_empty() && p.work.is_empty();
    let family = !(p.parents.is_empty() && p.partners.is_empty() && p.children.is_empty());
    let id = p.person.id;
    let under = view! {
        {line("lifespan", p.person.dates)}
        {line("relation", p.relation)}
        <Audience of=p.audience />
        {(!p.variants.is_empty()).then(|| view! {
            <p class="variants">{text::ALSO_WRITTEN}" "<em>{p.variants.join(", ")}</em></p>
        })}
        {note(p.note)}
        {move || (state.chart.with(|c| c.as_ref().map(|c| c.centre)) != Some(id)).then(|| view! {
            <p class="act"><a href=Page::Tree(Some(id)).href()>{text::CENTRE}</a></p>
        })}
    };
    view! {
        <article class=format!("entry {}", p.person.line.class())>
            {heading((), p.person.name, under)}
            {(!p.findings.is_empty()).then(|| view! {
                <section class="to-check">
                    <h2>{text::TO_CHECK}</h2>
                    <ul>{p.findings.into_iter().map(|f| view! { <li>{f}</li> }).collect_view()}</ul>
                </section>
            })}
            {nothing.then(|| view! { <p class="gone">{text::NOTHING_KNOWN}</p> })}
            {claims(text::LIFE, p.life)}
            {claims(text::WORK_AND_PLACES, p.work)}
            {family.then(|| view! {
                <section>
                    <h2>{text::FAMILY}</h2>
                    {(!p.parents.is_empty()).then(|| view! {
                        <h3>{text::PARENTS}</h3>
                        <ul class="claims parents">{p.parents.into_iter().map(claim).collect_view()}</ul>
                    })}
                    {relatives(text::PARTNERS, p.partners)}
                    {children(p.children)}
                </section>
            })}
            {(!p.photos.is_empty()).then(|| view! {
                <section><h2>{text::PHOTOS}</h2><Files files=p.photos /></section>
            })}
            {(!p.stories.is_empty()).then(|| view! {
                <section><h2>{text::STORIES}</h2><Links links=p.stories /></section>
            })}
            {(!p.questions.is_empty()).then(|| view! {
                <section>
                    <h2>{text::QUESTIONS}</h2>
                    <ul class="links">
                        {p.questions.into_iter().map(|(id, title, status)| view! {
                            <li><a href=href(id)>{title}</a>" "<span class="status">{text::status(status)}</span></li>
                        }).collect_view()}
                    </ul>
                </section>
            })}
        </article>
    }
}

fn claims(heading: &'static str, list: Vec<ClaimView>) -> Option<impl IntoView> {
    (!list.is_empty()).then(|| {
        view! {
            <section>
                <h2>{heading}</h2>
                <ul class="claims">{list.into_iter().map(claim).collect_view()}</ul>
            </section>
        }
    })
}

/// Other person, value, date, place and house, as far as they are known, with commas between.
fn statement(c: &ClaimView) -> impl IntoView + use<> {
    let how = text::parentage(c.parentage);
    let mut parts: Vec<AnyView> = Vec::new();
    if let Some(person) = c.other.clone() {
        parts.push(view! { <PersonLink person /> }.into_any());
    }
    let place = c.place.clone().map(|place| view! { <PlaceName place /> });
    let house = c.house.clone();
    let words = [
        how.to_owned(),
        c.value.clone(),
        c.date.map(text::date).unwrap_or_default(),
    ];
    parts.extend(
        words
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(IntoAny::into_any),
    );
    if place.is_some() || !house.is_empty() {
        let gap = (place.is_some() && !house.is_empty()).then_some(" ");
        parts.push(view! { {place}{gap}{house} }.into_any());
    }
    parts
        .into_iter()
        .enumerate()
        .map(|(n, part)| view! { {(n > 0).then_some(", ")}{part} })
        .collect_view()
}

fn claim(c: ClaimView) -> impl IntoView {
    let refuted = c.certainty == Certainty::Refuted;
    let is_parent = c.kind == pramen_core::model::ClaimKind::Parent;
    let bare = c.records.is_empty();
    view! {
        <li class="claim" class:refuted=refuted>
            {(!is_parent).then(|| view! { <span class="what">{text::claim(c.kind)}</span> })}
            <div>
                <p class="statement">
                    <span class="said">{statement(&c)}</span>
                    " "
                    <Badge certainty=c.certainty />
                    " "
                    <Audience of=c.audience />
                </p>
                {(!c.note.is_empty()).then(|| view! { <p class="reasoning">{prose(c.note)}</p> })}
                {bare.then(|| view! { <p class="reasoning soft">{text::NO_RECORD}</p> })}
                <RecordList records=c.records />
            </div>
        </li>
    }
}

fn relatives(heading: &'static str, list: Vec<Relative>) -> Option<impl IntoView> {
    (!list.is_empty()).then(|| {
        view! {
            <h3>{heading}</h3>
            <ul class="relatives">
                {list.into_iter().map(|person| view! { <li><PersonLink person /></li> }).collect_view()}
            </ul>
        }
    })
}

fn children(list: Vec<(Relative, Parentage, Certainty)>) -> Option<impl IntoView> {
    (!list.is_empty()).then(|| {
        view! {
            <h3>{text::CHILDREN}</h3>
            <ul class="relatives">
                {list.into_iter().map(|(person, parentage, certainty)| view! {
                    <li>
                        <PersonLink person />
                        {(!parentage.is_birth()).then(|| view! {
                            " " <span class="status">{text::parentage(parentage)}</span>
                        })}
                        {(certainty != Certainty::Certain).then(|| view! { " " <Badge certainty /> })}
                    </li>
                }).collect_view()}
            </ul>
        }
    })
}

fn record_view(record: model::RecordView, users: Vec<Relative>) -> impl IntoView {
    let over = view! { <p class="over">{text::record(record.kind)}</p> };
    let written = (!record.date_text.is_empty()).then(|| text::as_written(&record.date_text));
    let date: Vec<String> = record
        .date
        .map(text::date)
        .into_iter()
        .chain(written)
        .collect();
    let under = view! {
        {line("lifespan", date.join(", "))}
        <Audience of=record.audience.clone() />
    };
    view! {
        <article class=format!("entry {}", Line::Outside.class())>
            {heading(over, record.title.clone(), under)}
            <RecordBody record />
            {relatives(text::CONCERNS, users)}
        </article>
    }
}

fn source_view(s: SourceView) -> impl IntoView {
    let place = [s.source.repository, s.source.call_number]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let over = view! { <p class="over">{text::quality(s.source.quality)}</p> };
    let under = view! {
        {line("lifespan", s.date.map(text::date).unwrap_or_default())}
        {line("relation", place)}
        {places(s.places)}
        {note(s.note)}
        {(!s.rights.is_empty()).then(|| view! { <p class="note">{text::RIGHTS}": "{s.rights}</p> })}
        {crate::markdown::is_web(&s.source.url).then(|| view! {
            <p class="act"><a href=s.source.url target="_blank" rel="noreferrer noopener">{text::OPEN_SOURCE}</a></p>
        })}
    };
    view! {
        <article class=format!("entry {}", Line::Outside.class())>
            {heading(over, s.source.title, under)}
            {(!s.records.is_empty()).then(|| view! {
                <section><h2>{text::RECORDS}</h2><RecordList records=s.records /></section>
            })}
            <Lookups lookups=s.lookups />
        </article>
    }
}

/// Places in one line.
fn places(list: Vec<model::PlaceLink>) -> Option<impl IntoView> {
    (!list.is_empty()).then(|| {
        view! {
            <p class="relation">
                {list.into_iter().enumerate().map(|(n, place)| view! {
                    {(n > 0).then_some(", ")}<PlaceName place />
                }).collect_view()}
            </p>
        }
    })
}

fn place_view(p: PlaceView, at: Option<[f64; 2]>) -> impl IntoView {
    let kind = if p.kind.is_empty() {
        text::PLACE.to_owned()
    } else {
        p.kind
    };
    let under = view! {
        {places(p.around)}
        {(!p.variants.is_empty()).then(|| view! {
            <p class="variants">{text::ALSO_WRITTEN}" "<em>{p.variants.join(", ")}</em></p>
        })}
        {note(p.note)}
        {at.map(|[latitude, longitude]| {
            let url = format!("https://www.openstreetmap.org/?mlat={latitude}&mlon={longitude}#map=13/{latitude}/{longitude}");
            view! {
                <p class="act"><a href=url target="_blank" rel="noreferrer noopener">{text::ON_MAP}</a></p>
            }
        })}
    };
    view! {
        <article class=format!("entry {}", Line::Outside.class())>
            {heading(view! { <p class="over">{kind}</p> }, p.name, under)}
            {(!p.inside.is_empty()).then(|| view! {
                <section>
                    <h2>{text::PLACES_INSIDE}</h2>
                    <ul class="links">
                        {p.inside.into_iter().map(|place| view! { <li><PlaceName place /></li> }).collect_view()}
                    </ul>
                </section>
            })}
            {(!p.people.is_empty()).then(|| view! {
                <section>
                    <h2>{text::PEOPLE}</h2>
                    <ul class="relatives">
                        {p.people.into_iter().map(|person| view! { <li><PersonLink person /></li> }).collect_view()}
                    </ul>
                </section>
            })}
            {(!p.photos.is_empty()).then(|| view! {
                <section><h2>{text::PHOTOS}</h2><Files files=p.photos /></section>
            })}
            {(!p.sources.is_empty()).then(|| view! {
                <section><h2>{text::SOURCES}</h2><Links links=p.sources /></section>
            })}
        </article>
    }
}

fn file_view(f: FileView) -> impl IntoView {
    let url = model::file_url(f.card.id);
    let under = view! {
        {line("lifespan", f.card.date.map(text::date).unwrap_or_default())}
        {places(f.place.into_iter().collect())}
        <Audience of=f.audience />
    };
    let content = if f.card.is_picture {
        view! {
            <figure class="scan whole">
                <a href=url.clone() target="_blank" title=text::OPEN_IMAGE>
                    <Picture src=model::picture_url(f.card.id) alt=f.card.title.clone() />
                </a>
            </figure>
        }
        .into_any()
    } else {
        view! { <p><a href=url download="">{text::OPEN_FILE}</a></p> }.into_any()
    };
    view! {
        <article class=format!("entry {}", Line::Outside.class())>
            {heading((), f.card.title, under)}
            <div class="record-body">
                {content}
                {note(f.note)}
                {(!f.rights.is_empty()).then(|| view! { <p class="citation">{text::RIGHTS}": "{f.rights}</p> })}
                {f.source.map(|source| view! { <Citation source /> })}
            </div>
            {relatives(text::PEOPLE, f.people)}
        </article>
    }
}
