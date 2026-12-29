//! Stories: the list, and one story with numbered citations and what they lead to.

use std::collections::BTreeMap;

use leptos::{prelude::*, task::spawn_local};
use pramen_core::{Id, Op, Project};

use crate::{
    api,
    app::State,
    editor::{EditButton, What},
    markdown::{Piece, Shape, cited, parse, plain},
    model::{self, Link, Relative, picture_url},
    record::{Links, PersonLink, Picture},
    route::{Page, href},
    text,
    writing::StoryForm,
};

/// Letters of a story shown in the list.
const EXCERPT: usize = 220;

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    id: Id,
    title: String,
    language: String,
    excerpt: String,
    outdated: bool,
}

#[component]
pub fn Stories() -> impl IntoView {
    let state = expect_context::<State>();
    let all = Memo::new(move |_| state.with(entries));
    view! {
        <div class="page">
            <h1>{text::STORIES}</h1>
            <p class="act"><a href=Page::NewStory.href()>{text::WRITE_STORY}</a></p>
            {move || {
                let all = all.get();
                if all.is_empty() {
                    return view! { <p class="lead">{text::NO_STORIES}</p> }.into_any();
                }
                all.into_iter().map(|s| view! {
                    <article class="teaser" lang=(!s.language.is_empty()).then_some(s.language)>
                        <h2><a href=href(s.id)>{s.title}</a></h2>
                        {s.outdated.then(|| view! { <p class="flag" lang="en">{text::CHECK_AGAIN}</p> })}
                        <p>{s.excerpt}</p>
                    </article>
                }).collect_view().into_any()
            }}
        </div>
    }
}

fn entries(project: &Project) -> Vec<Entry> {
    project
        .stories()
        .map(|(id, s)| Entry {
            id,
            title: s.title.clone(),
            language: s.language.clone(),
            excerpt: excerpt(&plain(&parse(&s.text))),
            outdated: !project.outdated(id).is_empty(),
        })
        .collect()
}

/// The beginning, cut between words.
fn excerpt(text: &str) -> String {
    let mut out = String::new();
    for word in text.split_whitespace() {
        if out.chars().count() + word.chars().count() > EXCERPT {
            out.push_str(" …");
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
struct StoryView {
    title: String,
    language: String,
    audience: Option<String>,
    people: Vec<Relative>,
    outdated: Vec<Link>,
    told: Told,
}

/// The text of a story, ready to be read.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    text: Vec<Piece>,
    /// What the numbers in the text stand for, in order.
    notes: Vec<(Id, Link)>,
}

impl Told {
    pub fn new(project: &Project, markdown: &str) -> Self {
        let text = parse(markdown);
        let notes = cited(&text)
            .into_iter()
            .filter_map(|id| Some((id, model::mention(project, id)?)))
            .collect();
        Self { text, notes }
    }

    pub fn show(self) -> impl IntoView {
        let numbers: Notes = self
            .notes
            .iter()
            .enumerate()
            .map(|(n, (id, link))| (*id, (n + 1, link.clone())))
            .collect();
        view! {
            <div class="prose">{pieces(self.text, &numbers)}</div>
            {(!self.notes.is_empty()).then(|| view! {
                <section class="notes" lang="en">
                    <h2>{text::RESTS_ON}</h2>
                    <ol>
                        {self.notes.into_iter().map(|(_, link)| view! {
                            <li><a href=href(link.to)>{link.label}</a></li>
                        }).collect_view()}
                    </ol>
                </section>
            })}
        }
    }
}

fn story(state: State, project: &Project, id: Id) -> Option<StoryView> {
    let s = project.story(id)?;
    let people = &s.people;
    Some(StoryView {
        title: s.title.clone(),
        language: s.language.clone(),
        audience: text::audience(s.visible_to.as_deref()),
        people: state.lines.with(|lines| {
            people
                .iter()
                .map(|p| model::relative(project, lines, *p))
                .collect()
        }),
        outdated: project
            .outdated(id)
            .into_iter()
            .filter_map(|id| model::mention(project, id))
            .collect(),
        told: Told::new(project, &s.text),
    })
}

#[component]
pub fn Story(id: Id) -> impl IntoView {
    let state = expect_context::<State>();
    let found = Memo::new(move |_| state.with(|p| story(state, p, id)));
    let open = Memo::new(move |_| state.open.with(|open| open.is_some_and(|o| o.on == id)));
    let show = move |s: StoryView| {
        view! {
            <article>
                <EditButton on=id what=What::Entry label=text::edit(&s.title) />
                <h1>{s.title}</h1>
                {s.audience.map(|who| view! { <p><span class="audience">{who}</span></p> })}
                {(!s.people.is_empty()).then(|| view! {
                    <ul class="about">
                        {s.people.into_iter().map(|person| view! { <li><PersonLink person /></li> }).collect_view()}
                    </ul>
                })}
                {(!s.outdated.is_empty()).then(|| view! {
                    <section class="to-check">
                        <h2>{text::CHECK_AGAIN}</h2>
                        <p>{text::CHECK_AGAIN_HELP}</p>
                        <Links links=s.outdated />
                        <button class="plain-button" on:click=move |_| still_right(state, id)>{text::STILL_RIGHT}</button>
                    </section>
                })}
                <div lang=(!s.language.is_empty()).then_some(s.language)>{s.told.show()}</div>
            </article>
        }
        .into_any()
    };
    view! {
        <div class="page story" class:editing=open>
            <p class="back"><a href=Page::Stories.href()>{text::ALL_STORIES}</a></p>
            {move || if open.get() {
                view! { <StoryForm id /> }.into_any()
            } else {
                found.get().map_or_else(
                    || view! { <p class="lead">{text::GONE}</p> }.into_any(),
                    show,
                )
            }}
        </div>
    }
}

/// Somebody read the story again after what it cites had changed.
fn still_right(state: State, id: Id) {
    let project = state.project.get_untracked().unwrap_or_default();
    let newest = state
        .changes
        .with_untracked(|c| c.first().map_or(0, |c| c.number));
    let checked = Op::Update {
        id: id.to_string(),
        set: [("checked".to_owned(), newest.into())]
            .into_iter()
            .collect(),
        add: serde_json::Map::new(),
        rev: None,
    };
    let title = project.story(id).map(|s| s.title.clone());
    let reason = text::read_again(&title.unwrap_or_default());
    let seen = [(id, project.revision(id))].into_iter().collect();
    spawn_local(async move {
        match api::apply(&[checked], &reason, &seen).await {
            Ok(applied) => state.saved(reason, applied.number.into_iter().collect()),
            Err(failure) => state.tell(failure.to_string()),
        }
    });
}

/// Number and target of everything cited.
type Notes = BTreeMap<Id, (usize, Link)>;

fn pieces(all: Vec<Piece>, notes: &Notes) -> AnyView {
    all.into_iter()
        .map(|p| piece(p, notes))
        .collect_view()
        .into_any()
}

fn piece(piece: Piece, notes: &Notes) -> AnyView {
    let (shape, inside) = match piece {
        Piece::Text(t) => return t.into_any(),
        Piece::Break => return view! { <br /> }.into_any(),
        Piece::Rule => return view! { <hr /> }.into_any(),
        Piece::Cite(ids) => return citation(&ids, notes),
        Piece::Picture(id, caption) => {
            return view! {
                <a class="picture" href=href(id)>
                    <Picture src=picture_url(id) alt=caption.clone() />
                    <span class="caption">{caption}</span>
                </a>
            }
            .into_any();
        }
        Piece::Part(shape, inside) => (shape, pieces(inside, notes)),
    };
    match shape {
        Shape::Paragraph => view! { <p>{inside}</p> }.into_any(),
        Shape::Heading => view! { <h2>{inside}</h2> }.into_any(),
        Shape::Quote => view! { <blockquote>{inside}</blockquote> }.into_any(),
        Shape::List { ordered: true } => view! { <ol>{inside}</ol> }.into_any(),
        Shape::List { ordered: false } => view! { <ul>{inside}</ul> }.into_any(),
        Shape::Item => view! { <li>{inside}</li> }.into_any(),
        Shape::Strong => view! { <strong>{inside}</strong> }.into_any(),
        Shape::Emphasis => view! { <em>{inside}</em> }.into_any(),
        Shape::Code => view! { <code>{inside}</code> }.into_any(),
        // A wide table is moved within its own frame, not together with the page.
        Shape::Table => {
            view! { <div class="table" tabindex="0"><table>{inside}</table></div> }.into_any()
        }
        Shape::Row { .. } => view! { <tr>{inside}</tr> }.into_any(),
        Shape::Cell { head: true } => view! { <th scope="col">{inside}</th> }.into_any(),
        Shape::Cell { head: false } => view! { <td>{inside}</td> }.into_any(),
        Shape::About(id) => view! { <a href=href(id)>{inside}</a> }.into_any(),
        Shape::Outside(url) => view! {
            <a href=url target="_blank" rel="noreferrer noopener">{inside}</a>
        }
        .into_any(),
    }
}

fn citation(ids: &[Id], notes: &Notes) -> AnyView {
    let links = ids
        .iter()
        .filter_map(|id| notes.get(id))
        .map(|(n, link)| view! { <a href=href(link.to) title=link.label.clone()>{*n}</a> })
        .collect_view();
    view! { <sup class="cite">{links}</sup> }.into_any()
}
