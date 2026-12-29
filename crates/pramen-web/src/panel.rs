//! The panel over the page: a person, a record, a source, a place or a file.

use std::sync::Arc;

use leptos::{html, prelude::*};
use pramen_core::{Id, Kind, model::Certainty};

use crate::{
    app::State,
    chart::Line,
    class::class,
    edit::Role,
    editor::{
        AddButton, DeleteForm, EditButton, FactForm, Open, PersonForm, RelativeForm, SameForm,
        What, or_form,
    },
    face::{Face, portrait},
    icon::{Icon, icon},
    journey::{follow_fact, follow_person},
    model::{
        self, ChildView, ClaimView, FileView, PersonView, PlaceView, Prose, Relative, Sight,
        SourceView,
    },
    pictures::{FileForm, MarksForm, Uploader, place_of},
    publication::Publication,
    questions::QuestionForm,
    record::{
        Audience, Badge, Citation, Files, Links, Lookups, Mark, PersonLink, PlaceName, RecordBody,
        RecordList, prose,
    },
    research::{RecordForm, SourceForm},
    route::{Page, Route, href},
    suggest::Suggested,
    text,
    viewer::Close,
    word,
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
            // The first field of a form takes the focus itself.
            if state.open.with_untracked(Option::is_none) {
                let _ = el.focus();
            }
        }
    });
    let open = Memo::new(move |_| shown.get().is_some());
    view! {
        <Show when=move || open.get()>
            <aside class="panel" class:away=move || state.journey.with(Option::is_some) node_ref=element tabindex="-1">
                <button class="close" title=word::close() aria-label=word::close() on:click=move |_| state.close_panel()>
                    {icon(Icon::Cross)}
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
            move |(record, users)| record_view(state, record, users).into_any(),
        ),
        Kind::Source => follow(
            state,
            move |p, lines| model::source(p, lines, id),
            move |s| source_view(state, s).into_any(),
        ),
        Kind::Place => {
            let at = move || state.with(|p| p.place(id).and_then(|p| p.at));
            follow(
                state,
                move |p, lines| model::place(p, lines, id),
                move |p| place_view(id, p, at()).into_any(),
            )
        }
        Kind::File => follow(
            state,
            move |p, lines| model::file(p, lines, id),
            move |f| file_view(state, f).into_any(),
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
    let found = Memo::new(move |before: Option<&Option<T>>| {
        // Nothing moves under the hands of somebody who is typing.
        // What is not there yet may still arrive.
        if let Some(Some(before)) = before
            && state.open.with(Option::is_some)
        {
            return Some(before.clone());
        }
        state.with(|p| state.lines.with(|lines| find(p, lines)))
    });
    (move || match found.get() {
        Some(found) => show(found),
        None => view! { <p class="gone">{word::gone()}</p> }.into_any(),
    })
    .into_any()
}

/// What kind of thing it is, its name, dates and what else belongs at the top, and what can be done with it.
fn heading(
    over: String,
    title: String,
    under: impl IntoView,
    actions: impl IntoView,
) -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <header>
            {line("over", over)}
            <h1>{title}</h1>
            {under}
            <div class="actions">
                {actions}
                // On a phone the panel lies over the switch.
                <button class="plain-button begin" hidden=move || state.editing.get() on:click=move |_| state.switch_editing()>
                    {icon(Icon::Pencil)}
                    {word::edit()}
                </button>
            </div>
        </header>
    }
}

fn variants(list: &[String]) -> Option<impl IntoView + use<>> {
    (!list.is_empty()).then(|| {
        view! { <p class="variants">{word::also_written()}" "<em>{list.join(", ")}</em></p> }
    })
}

fn line(class: &'static str, body: String) -> Option<impl IntoView> {
    (!body.is_empty()).then(|| view! { <p class=class>{body}</p> })
}

fn note(body: Prose) -> Option<impl IntoView> {
    (!body.is_empty()).then(|| view! { <p class="note">{prose(body)}</p> })
}

/// A button that adds something, and the form it opens in its place.
fn adding(
    state: State,
    on: Id,
    what: What,
    label: &'static str,
    form: impl Fn() -> AnyView + Send + 'static,
) -> impl IntoView {
    let button = move || view! { <AddButton on what label /> }.into_any();
    or_form(state, on, what, button, form)
}

fn person_heading(state: State, p: &PersonView) -> AnyView {
    let id = p.person.id;
    let p = p.clone();
    let face = move || view! { <Face person=id line=p.person.line side=240 /> };
    // Their portrait leads to the whole photograph.
    let picture = Memo::new(move |_| {
        state.with(|project| {
            let file = portrait(project, id)?;
            Some((file, project.file(file)?.title.clone()))
        })
    });
    let follow = follow_person(&p);
    let under = view! {
        {line("lifespan", p.person.dates)}
        {line("relation", p.relation)}
        <Audience of=p.audience />
        {variants(&p.variants)}
    };
    let actions = view! {
        {follow}
        {move || (state.chart.with(|c| c.as_ref().map(|c| c.centre)) != Some(id)).then(|| view! {
            <a class="plain-button" href=Page::Tree(Some(id)).href()>{word::centre()}</a>
        })}
        <EditButton on=id what=What::Entry label=text::edit(&p.person.name) worded=true />
    };
    view! {
        <div class="headed">
            {move || match picture.get() {
                Some((file, title)) => view! {
                    <a class="portrait" href=href(file) title=title.clone() aria-label=title>{face()}</a>
                }.into_any(),
                None => ().into_any(),
            }}
            {heading(String::new(), p.person.name, under, actions)}
        </div>
        {note(p.note)}
    }
    .into_any()
}

/// The relatives that can be added, and the form for one of them.
fn add_relatives(state: State, id: Id) -> impl IntoView {
    let role = Memo::new(move |_| match state.open.get() {
        Some(Open {
            on,
            what: What::Relative(role),
        }) if on == id => Some(role),
        _ => None,
    });
    move || match role.get() {
        Some(role) => view! { <RelativeForm person=id role /> }.into_any(),
        None => view! {
            <div class="add-relatives" hidden=move || state.is_closed()>
                <h3>{word::add_relative()}</h3>
                {Role::ALL.map(|role| view! {
                    <AddButton on=id what=What::Relative(role) label=text::add_role(role) />
                }).collect_view()}
            </div>
        }
        .into_any(),
    }
}

/// What is rarely needed: another start of the tree, joining two entries, and deleting one.
fn rare(state: State, id: Id) -> impl IntoView {
    let buttons = move || {
        let is_root = move || state.with(|p| p.root == Some(id));
        view! {
            <div class="rare" hidden=move || state.is_closed()>
                <button class="quiet-button" hidden=is_root on:click=move |_| state.start_from(id)>{word::start_here()}</button>
                <button class="quiet-button" on:click=move |_| state.open_form(id, What::Same)>{word::same()}</button>
                <button class="quiet-button" on:click=move |_| state.open_form(id, What::Delete)>{word::delete_person()}</button>
            </div>
        }
        .into_any()
    };
    let same = move || view! { <SameForm person=id /> }.into_any();
    let shown = move || or_form(state, id, What::Same, buttons, same).into_any();
    or_form(state, id, What::Delete, shown, move || {
        view! { <DeleteForm person=id /> }.into_any()
    })
}

fn person_view(state: State, p: PersonView) -> impl IntoView {
    let nothing = p.life.is_empty() && p.work.is_empty();
    let id = p.person.id;
    // One photograph that is the portrait already is not shown twice.
    let photos: Vec<Id> = p.photos.iter().map(|f| f.id).collect();
    let bare = Memo::new(move |_| match photos.as_slice() {
        [] => true,
        [only] => state.with(|project| portrait(project, id)) == Some(*only),
        _ => false,
    });
    let shown = p.clone();
    let claim = move |c: ClaimView| claim(state, id, c);
    view! {
        <article class=format!("entry {}", p.person.line.class())>
            {or_form(
                state,
                id,
                What::Entry,
                move || person_heading(state, &shown),
                move || view! { <PersonForm id /> }.into_any(),
            )}
            <Suggested on=id />
            {(!p.findings.is_empty()).then(|| view! {
                <section class="to-check" hidden=move || !state.editing.get()>
                    <h2>{word::to_check()}</h2>
                    <ul>{p.findings.into_iter().map(|f| view! { <li>{f}</li> }).collect_view()}</ul>
                </section>
            })}
            <section class="photos" hidden=move || bare.get() && !state.editing.get()>
                <h2 class="hidden">{word::photos()}</h2>
                {(!p.photos.is_empty()).then(|| view! {
                    <div class="strip" hidden=bare><Files files=p.photos /></div>
                })}
                <Show when=move || state.editing.get()><Uploader person=id /></Show>
            </section>
            {nothing.then(|| view! { <p class="gone">{word::nothing_known()}</p> })}
            {claims(word::life(), p.life, claim)}
            {claims(word::work_and_places(), p.work, claim)}
            <div class="add-fact">
                {adding(state, id, What::NewFact, word::add_fact(), move || view! { <FactForm person=id /> }.into_any())}
                {adding(state, id, What::NewRecord(None), word::record(), move || view! {
                    <RecordForm record=None person=Some(id) fact=None />
                }.into_any())}
            </div>
            <section>
                <h2>{word::family()}</h2>
                {(!p.parents.is_empty()).then(|| view! {
                    <h3>{word::parents()}</h3>
                    <ul class="claims parents">{p.parents.into_iter().map(claim).collect_view()}</ul>
                })}
                {partners(state, id, p.partners)}
                {children(state, id, p.children)}
                {add_relatives(state, id)}
            </section>
            {(!p.stories.is_empty()).then(|| view! {
                <section><h2>{word::stories()}</h2><Links links=p.stories /></section>
            })}
            <section hidden=move || !state.editing.get()>
                <h2>{word::questions()}</h2>
                <ul class="links">
                    {p.questions.into_iter().map(|(id, title, status)| view! {
                        <li><a href=href(id)>{title}</a>" "<span class="status">{text::status(status)}</span></li>
                    }).collect_view()}
                </ul>
                <div class="add-fact">
                    {adding(state, id, What::NewQuestion, word::ask(), move || view! {
                        <QuestionForm question=None person=Some(id) />
                    }.into_any())}
                </div>
            </section>
            {rare(state, id)}
        </article>
    }
}

fn claims<V: IntoView + 'static>(
    heading: &'static str,
    list: Vec<ClaimView>,
    claim: impl Fn(ClaimView) -> V,
) -> Option<impl IntoView> {
    (!list.is_empty()).then(|| {
        view! {
            <section>
                <h2>{heading}</h2>
                <ul class="claims life">{list.into_iter().map(claim).collect_view()}</ul>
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

/// A fact, or the form to correct it.
fn claim(state: State, on: Id, c: ClaimView) -> impl IntoView {
    let id = c.id;
    let certainty = c.certainty;
    let refuted = certainty == Certainty::Refuted;
    let shown = move || {
        let c = c.clone();
        let form = move || view! { <RecordForm record=None person=Some(on) fact=Some(id) /> };
        let said = move || said(state, on, c.clone()).into_any();
        or_form(state, on, What::NewRecord(Some(id)), said, move || {
            form().into_any()
        })
        .into_any()
    };
    view! {
        <li class=class("claim", &[(&format!("is-{}", certainty.as_str()), true), ("refuted", refuted)])>
            {or_form(
                state,
                on,
                What::Fact(id),
                shown,
                move || view! { <FactForm person=on claim=id /> }.into_any(),
            )}
            <Suggested on=id />
        </li>
    }
}

/// The one remark about how well a fact is known; none where it is certain and a record says so.
///
/// Without a record nothing is more than probable, so "no record yet" says that too. The mark before it still
/// shows how sure it is, and somebody who edits can add the record there.
fn sign(state: State, on: Id, c: &ClaimView) -> AnyView {
    let (id, kind, certainty) = (c.id, c.kind, c.certainty);
    if !c.records.is_empty() || certainty == Certainty::Refuted {
        return (certainty != Certainty::Certain)
            .then(|| view! { <Badge certainty /> })
            .into_any();
    }
    let words = move || {
        if certainty == Certainty::Possible && state.is_closed() {
            text::certainty(certainty)
        } else {
            word::no_record()
        }
    };
    let help = format!(
        "{}: {}. {}",
        text::certainty(certainty),
        text::certainty_help(certainty).trim_end_matches('.'),
        word::no_record_help()
    );
    view! {
        <button
            class=format!("unproven badge is-{}", certainty.as_str())
            title=help
            aria-label=move || if state.is_closed() {
                format!("{}, {}", text::certainty(certainty), word::no_record())
            } else {
                text::add_record_for(text::claim(kind))
            }
            disabled=move || state.is_closed()
            on:click=move |_| state.open_form(on, What::NewRecord(Some(id)))
        >
            <Mark certainty />
            {words}
        </button>
    }
    .into_any()
}

fn said(state: State, on: Id, c: ClaimView) -> impl IntoView {
    let is_parent = c.kind == pramen_core::model::ClaimKind::Parent;
    let edit = format!("{}: {}", word::edit(), text::claim(c.kind));
    let who = state.with_untracked(|p| {
        let lines = state.lines;
        Some(lines.with_untracked(|lines| model::relative(p, lines, on)))
    });
    let follow = who.and_then(|who| follow_fact(&who, &c));
    view! {
            <div>
                {(!is_parent).then(|| view! { <span class="what">{text::claim(c.kind)}</span> })}
                <p class="statement">
                    <span class="said">{statement(&c)}</span>
                    " "
                    {sign(state, on, &c)}
                    " "
                    <Audience of=c.audience />
                </p>
                {(!c.note.is_empty()).then(|| view! { <p class="reasoning">{prose(c.note)}</p> })}
                <RecordList records=c.records />
            </div>
            <div class="beside-fact">
                {follow}
                <EditButton on what=What::Fact(c.id) label=edit />
            </div>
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

/// A relative with the claim that makes them one, which can be corrected in place.
fn linked(
    state: State,
    on: Id,
    link: Id,
    name: &str,
    show: impl Fn() -> AnyView + Send + 'static,
) -> AnyView {
    let label = text::edit_link(name);
    let shown = move || {
        view! { <div class="linked">{show()}<EditButton on what=What::Fact(link) label=label.clone() /></div> }
            .into_any()
    };
    let form = move || view! { <FactForm person=on claim=link /> }.into_any();
    view! {
        {or_form(state, on, What::Fact(link), shown, form)}
        <Suggested on=link />
    }
    .into_any()
}

fn partners(state: State, on: Id, list: Vec<(Relative, Option<Id>)>) -> Option<impl IntoView> {
    (!list.is_empty()).then(|| {
        view! {
            <h3>{word::partners()}</h3>
            <ul class="relatives">
                {list.into_iter().map(|(person, link)| {
                    let name = person.name.clone();
                    let show = move || view! { <PersonLink person=person.clone() /> }.into_any();
                    view! {
                        <li>{match link {
                            Some(link) => linked(state, on, link, &name, show),
                            None => show(),
                        }}</li>
                    }
                }).collect_view()}
            </ul>
        }
    })
}

fn children(state: State, on: Id, list: Vec<ChildView>) -> Option<impl IntoView> {
    (!list.is_empty()).then(|| {
        view! {
            <h3>{word::children()}</h3>
            <ul class="relatives">
                {list.into_iter().map(|child| {
                    let ChildView { person, link, parentage, certainty } = child;
                    let name = person.name.clone();
                    let show = move || view! {
                        <PersonLink person=person.clone() />
                        {(!parentage.is_birth()).then(|| view! {
                            " " <span class="status">{text::parentage(parentage)}</span>
                        })}
                        {(certainty != Certainty::Certain).then(|| view! { " " <Badge certainty /> })}
                    }.into_any();
                    view! { <li>{linked(state, on, link, &name, show)}</li> }
                }).collect_view()}
            </ul>
        }
    })
}

fn record_view(state: State, record: model::RecordView, users: Vec<Relative>) -> impl IntoView {
    let id = record.id;
    let form = move || view! { <RecordForm record=Some(id) person=None fact=None /> }.into_any();
    let shown = move || record_entry(record.clone(), users.clone()).into_any();
    view! {
        <article class=format!("entry {}", Line::Outside.class())>
            <Suggested on=id />
            {or_form(state, id, What::Entry, shown, form)}
        </article>
    }
}

fn record_entry(record: model::RecordView, users: Vec<Relative>) -> impl IntoView {
    let edit = view! {
        <EditButton on=record.id what=What::Entry label=text::edit(&record.title) worded=true />
    };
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
        {heading(text::record(record.kind).to_owned(), record.title.clone(), under, edit)}
        <Publication of=record.id />
        <RecordBody record whole=true />
        {relatives(word::concerns(), users)}
    }
}

fn source_view(state: State, s: SourceView) -> impl IntoView {
    let id = s.source.id;
    let head = s.clone();
    let form = move || view! { <SourceForm id /> }.into_any();
    view! {
        <article class=format!("entry {}", Line::Outside.class())>
            {or_form(state, id, What::Entry, move || source_heading(head.clone()).into_any(), form)}
            <Suggested on=id />
            {(!s.records.is_empty()).then(|| view! {
                <section><h2>{word::records()}</h2><RecordList records=s.records /></section>
            })}
            <Lookups lookups=s.lookups />
        </article>
    }
}

fn source_heading(s: SourceView) -> impl IntoView {
    let place = [s.source.repository, s.source.call_number]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let under = view! {
        {line("lifespan", s.date.map(text::date).unwrap_or_default())}
        {line("relation", place)}
        {places(s.places)}
    };
    let id = s.source.id;
    let state = expect_context::<State>();
    let actions = view! {
        {move || (state.page.get() != Page::Source(id)).then(|| view! {
            <a class="plain-button" href=Page::Source(id).href()>{word::as_page()}</a>
        })}
        {crate::markdown::is_web(&s.source.url).then(|| view! {
            <a class="plain-button" href=s.source.url target="_blank" rel="noreferrer noopener">{word::open_source()}</a>
        })}
        <EditButton on=s.source.id what=What::Entry label=text::edit(&s.source.title) worded=true />
    };
    view! {
        {heading(text::quality(s.source.quality).to_owned(), s.source.title, under, actions)}
        {note(s.note)}
        {(!s.rights.is_empty()).then(|| view! { <p class="note soft">{word::rights()}": "{s.rights}</p> })}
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

fn place_view(id: Id, p: PlaceView, at: Option<[f64; 2]>) -> impl IntoView {
    let kind = if p.kind.is_empty() {
        word::place().to_owned()
    } else {
        p.kind
    };
    let under = view! {
        {places(p.around)}
        {variants(&p.variants)}
    };
    let on_map = at.map(|[latitude, longitude]| {
        let url = format!("https://www.openstreetmap.org/?mlat={latitude}&mlon={longitude}#map=13/{latitude}/{longitude}");
        view! {
            <a class="plain-button" href=url target="_blank" rel="noreferrer noopener">{word::on_map()}</a>
        }
    });
    view! {
        <article class=format!("entry {}", Line::Outside.class())>
            {heading(kind, p.name, under, on_map)}
            {note(p.note)}
            <Suggested on=id />
            {(!p.inside.is_empty()).then(|| view! {
                <section>
                    <h2>{word::places_inside()}</h2>
                    <ul class="links">
                        {p.inside.into_iter().map(|place| view! { <li><PlaceName place /></li> }).collect_view()}
                    </ul>
                </section>
            })}
            {(!p.people.is_empty()).then(|| view! {
                <section>
                    <h2>{word::people()}</h2>
                    <ul class="relatives">
                        {p.people.into_iter().map(|person| view! { <li><PersonLink person /></li> }).collect_view()}
                    </ul>
                </section>
            })}
            {(!p.photos.is_empty()).then(|| view! {
                <section><h2>{word::photos()}</h2><Files files=p.photos /></section>
            })}
            {(!p.sources.is_empty()).then(|| view! {
                <section><h2>{word::sources()}</h2><Links links=p.sources /></section>
            })}
        </article>
    }
}

fn file_heading(f: &FileView) -> AnyView {
    let under = view! {
        {line("lifespan", f.card.date.map(text::date).unwrap_or_default())}
        {places(f.place.clone().into_iter().collect())}
        <Audience of=f.audience.clone() />
    };
    let title = f.card.title.clone();
    let edit = view! {
        <EditButton on=f.card.id what=What::Entry label=text::edit(&title) worded=true />
    };
    heading(String::new(), title, under, edit).into_any()
}

/// The picture with the people on it, each a link in its box.
fn marked(f: &FileView) -> AnyView {
    let id = f.card.id;
    let boxes = f.people.iter().filter_map(|(person, region)| {
        let (person, region) = (person.clone(), (*region)?);
        Some(view! {
            <a class="mark-box" style=place_of(region) href=href(person.id)><span>{person.name}</span></a>
        })
    });
    let sight = Sight {
        about: id,
        title: f.card.title.clone(),
        label: String::new(),
        entry: model::file_url(id),
        page: model::file_url(id),
        region: None,
    };
    view! {
        <figure class="scan whole">
            <div class="marked">
                <Close all=Arc::new(vec![sight]) at=0 side=1200 />
                {boxes.collect_view()}
            </div>
        </figure>
        <AddButton on=id what=What::Marks label=word::who_is_on_it() />
    }
    .into_any()
}

fn file_view(state: State, f: FileView) -> impl IntoView {
    let id = f.card.id;
    let (head, picture) = (f.clone(), f.clone());
    let content = if f.card.is_picture {
        let form = move || view! { <MarksForm id /> }.into_any();
        or_form(state, id, What::Marks, move || marked(&picture), form).into_any()
    } else {
        let url = model::file_url(id);
        view! { <p><a class="plain-button" href=url download="">{word::open_file()}</a></p> }
            .into_any()
    };
    let form = move || view! { <FileForm id /> }.into_any();
    let people = f.people.into_iter().map(|(person, _)| person).collect();
    view! {
        <article class=format!("entry {}", Line::Outside.class())>
            {or_form(state, id, What::Entry, move || file_heading(&head), form)}
            <Suggested on=id />
            <Publication of=id />
            <div class="record-body">
                {content}
                {note(f.note)}
                {(!f.rights.is_empty()).then(|| view! { <p class="citation">{word::rights()}": "{f.rights}</p> })}
                {f.source.map(|source| view! { <Citation source /> })}
            </div>
            {relatives(word::people(), people)}
        </article>
    }
}
