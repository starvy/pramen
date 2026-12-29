//! Stories: the list, and one story with numbered citations and what they lead to.

use std::{collections::BTreeMap, sync::Arc};

use leptos::{ev, prelude::*, task::spawn_local};
use pramen_core::{Id, Kind, Op, Project, model::RecordKind};

use crate::{
    api,
    app::State,
    chapters::{Chapter, chapters, pictures},
    chart::{Line, Lines},
    editor::{EditButton, What},
    face::{Face, portrait},
    language::get,
    markdown::{Piece, Shape, cited, parse, plain},
    model::{self, Link, Relative, Sight, file_url, picture_url, sized},
    record::{Links, PersonLink, Picture},
    route::{Page, href},
    suggest::Suggested,
    text,
    viewer::Close,
    word,
    writing::StoryForm,
};

/// Letters of a story shown in the list.
const EXCERPT: usize = 150;
/// Faces beside it.
const FACES: usize = 6;
/// Portraits on a cover.
const PORTRAITS: usize = 3;

/// What stands for a story at a glance.
#[derive(Debug, Clone, PartialEq)]
enum Cover {
    /// The address of a picture.
    Image(String),
    /// Those of its people whose faces are known.
    Portraits(Vec<(Id, Line)>),
    Initial,
}

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    id: Id,
    title: String,
    language: String,
    excerpt: String,
    outdated: bool,
    cover: Cover,
    people: Vec<Relative>,
}

#[component]
pub fn Stories() -> impl IntoView {
    let state = expect_context::<State>();
    let all = Memo::new(move |_| state.with(|p| state.lines.with(|lines| entries(p, lines))));
    view! {
        <div class="page stories">
            <h1>{word::stories()}</h1>
            <p class="act" hidden=move || state.is_closed()><a href=Page::NewStory.href()>{word::write_story()}</a></p>
            {move || {
                let all = all.get();
                if all.is_empty() {
                    return view! { <p class="lead">{word::no_stories()}</p> }.into_any();
                }
                let cards = all.into_iter().map(|s| card(state, s)).collect_view();
                view! { <div class="cards">{cards}</div> }.into_any()
            }}
        </div>
    }
}

/// The title is the only link to the story and covers the whole card; the faces lie above it.
fn card(state: State, s: Entry) -> impl IntoView {
    let initial = s.title.chars().next().map(String::from).unwrap_or_default();
    let people = s.people.into_iter().map(|person| {
        let Relative { id, name, line, .. } = person;
        view! { <li><a href=href(id) title=name.clone() aria-label=name><Face person=id line /></a></li> }
    });
    let people = people.collect_view();
    view! {
        <article class="story-card" lang=(!s.language.is_empty()).then_some(s.language)>
            {front(s.cover, initial)}
            <h2><a href=href(s.id)>{s.title}</a></h2>
            {s.outdated.then(|| view! { <p class="flag" lang=get("code") hidden=move || !state.editing.get()>{word::check_again()}</p> })}
            <p class="excerpt">{s.excerpt}</p>
            <ul class="faces">{people}</ul>
        </article>
    }
}

/// Decoration. Scans are not always kept on this computer, so the first letter stands in for a missing one.
fn front(cover: Cover, initial: String) -> impl IntoView {
    let cover = RwSignal::new(cover);
    view! {
        <div class="cover" aria-hidden="true">
            {move || match cover.get() {
                Cover::Image(src) => view! {
                    <img src=src alt="" loading="lazy" on:error=move |_| cover.set(Cover::Initial) />
                }.into_any(),
                Cover::Portraits(people) => people
                    .into_iter()
                    .map(|(person, line)| view! { <Face person line side=360 /> })
                    .collect_view()
                    .into_any(),
                Cover::Initial => view! { <span class="initial">{initial.clone()}</span> }.into_any(),
            }}
        </div>
    }
}

fn entries(project: &Project, lines: &Lines) -> Vec<Entry> {
    let entry = |(id, s): (Id, &pramen_core::model::Story)| {
        let text = parse(&s.text);
        let people = s.people.iter().take(FACES);
        let people: Vec<_> = people
            .map(|p| model::relative(project, lines, *p))
            .collect();
        let known = people.iter().filter(|p| portrait(project, p.id).is_some());
        let known: Vec<_> = known.map(|p| (p.id, p.line)).take(PORTRAITS).collect();
        let cover = match picture(project, &text) {
            Some(image) => Cover::Image(image),
            None if known.is_empty() => Cover::Initial,
            None => Cover::Portraits(known),
        };
        Entry {
            id,
            title: s.title.clone(),
            language: s.language.clone(),
            excerpt: excerpt(&plain(&text)),
            outdated: !project.outdated(id).is_empty(),
            cover,
            people,
        }
    };
    project.stories().map(entry).collect()
}

/// What the author placed first or, failing that, the cited record whose image tells most.
fn picture(project: &Project, text: &[Piece]) -> Option<String> {
    let mut placed = Vec::new();
    for piece in text {
        pictures(piece, &mut placed);
    }
    let image = |id: Id| match id.kind {
        Kind::File => model::file_card(project, id)?
            .is_picture
            .then(|| file_url(id)),
        _ => Some(model::sights(project, id).into_iter().next()?.entry),
    };
    let told = || {
        let ranked = cited(text)
            .into_iter()
            .filter_map(|id| Some((rank(project, id)?, id)));
        image(ranked.min_by_key(|(rank, _)| *rank)?.1)
    };
    let found = placed.into_iter().find_map(image).or_else(told)?;
    Some(sized(&found, 1000))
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
    chapters: Vec<Chapter>,
    /// What the numbers in the text stand for, in order.
    notes: Vec<(Id, Link)>,
    /// The images of records in the text.
    sights: Arc<Vec<Sight>>,
}

/// How much the image of a record tells about the people of a story; nothing if it has none.
fn rank(project: &Project, id: Id) -> Option<u8> {
    let record = project.record(id)?;
    let sight = model::sights(project, id).into_iter().next()?;
    let is_scan = record.parts.iter().any(|part| part.scan.is_some());
    match record.kind {
        RecordKind::Photo => Some(0),
        // A whole page of a register says nothing at a glance. A file of its own is what somebody cut out.
        _ if sight.region.is_none() && is_scan => None,
        RecordKind::Marriage => Some(1),
        RecordKind::Birth => Some(2),
        RecordKind::Death => Some(3),
        RecordKind::Index | RecordKind::Report => None,
        _ => Some(4),
    }
}

impl Told {
    pub fn new(project: &Project, markdown: &str) -> Self {
        let text = parse(markdown);
        let notes = cited(&text)
            .into_iter()
            .filter_map(|id| Some((id, model::mention(project, id)?)))
            .collect();
        let chapters = chapters(text, |id| rank(project, id));
        let images = chapters.iter().flat_map(Chapter::images);
        let sights = images.flat_map(|id| model::sights(project, id).into_iter().take(1));
        let sights = Arc::new(sights.collect());
        Self {
            chapters,
            notes,
            sights,
        }
    }

    pub fn show(self) -> impl IntoView {
        let numbers = self.notes.iter().enumerate();
        let within = Within {
            notes: numbers
                .map(|(n, (id, link))| (*id, (n + 1, link.clone())))
                .collect(),
            sights: self.sights,
        };
        view! {
            <div class="prose">
                {self.chapters.into_iter().enumerate().map(|(n, c)| chapter(n, c, &within)).collect_view()}
            </div>
            {(!self.notes.is_empty()).then(|| view! {
                <section class="notes" lang=get("code")>
                    <h2>{word::rests_on()}</h2>
                    <ol>
                        {self.notes.into_iter().map(|(_, link)| view! {
                            <li><a href=href(link.to)>{link.label}</a></li>
                        }).collect_view()}
                    </ol>
                </section>
            })}
        }
    }

    /// Titles of the chapters that have one, with their number.
    fn contents(&self) -> Vec<(usize, String)> {
        let chapters = self.chapters.iter().enumerate();
        chapters
            .filter(|(_, c)| !c.title.is_empty())
            .map(|(n, c)| (n, c.title.clone()))
            .collect()
    }
}

/// What the pieces of a text refer to.
struct Within {
    /// Number and target of everything cited.
    notes: BTreeMap<Id, (usize, Link)>,
    sights: Arc<Vec<Sight>>,
}

impl Within {
    /// The image of a record that is among those of the story.
    fn image(&self, id: Id) -> Option<impl IntoView + use<>> {
        let at = self.sights.iter().position(|s| s.about == id)?;
        let title = self.sights[at].title.clone();
        let all = Arc::clone(&self.sights);
        Some(view! {
            <figure class="cutting">
                <Close all at side=2000 />
                <figcaption><a href=href(id)>{title}</a></figcaption>
            </figure>
        })
    }
}

fn chapter(n: usize, chapter: Chapter, within: &Within) -> impl IntoView + use<> {
    let blocks = chapter.blocks.into_iter().map(|block| {
        let image = block.image.and_then(|id| within.image(id));
        view! { {piece(block.piece, within)}{image} }
    });
    view! {
        <section class="chapter" id=anchor(n)>
            {(!chapter.title.is_empty()).then(|| view! { <h2>{chapter.title}</h2> })}
            {blocks.collect_view()}
        </section>
    }
}

fn anchor(chapter: usize) -> String {
    format!("chapter-{chapter}")
}

/// The chapters, with the one marked that is being read.
#[component]
fn Contents(titles: Vec<(usize, String)>) -> impl IntoView {
    let numbers: Vec<usize> = titles.iter().map(|(n, _)| *n).collect();
    let here = RwSignal::new(None::<usize>);
    let look = move || {
        let top = |n: usize| {
            let chapter = document().get_element_by_id(&anchor(n))?;
            Some(chapter.get_bounding_client_rect().top())
        };
        let line = window().inner_height().ok().and_then(|h| h.as_f64());
        let line = line.unwrap_or(800.0) * 0.35;
        let begun = |n: &&usize| top(**n).is_some_and(|top| top < line);
        let reading = numbers.iter().take_while(begun).last().copied();
        if here.get_untracked() != reading {
            here.set(reading);
        }
    };
    let scrolled = window_event_listener(ev::scroll, move |_| look());
    on_cleanup(move || scrolled.remove());
    let jump = |e: &ev::MouseEvent, n: usize| {
        // The address says which story it is, so there is no room in it for a chapter.
        e.prevent_default();
        if let Some(chapter) = document().get_element_by_id(&anchor(n)) {
            chapter.scroll_into_view();
        }
    };
    let list = titles
        .into_iter()
        .map(|(n, title)| {
            view! {
                <li>
                    <a
                        href=format!("#{}", anchor(n))
                        aria-current=move || (here.get() == Some(n)).then_some("location")
                        on:click=move |e| jump(&e, n)
                    >
                        {title}
                    </a>
                </li>
            }
        })
        .collect_view();
    view! {
        <nav class="contents" aria-label=word::chapters()>
            <ol>{list}</ol>
        </nav>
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
        let titles = s.told.contents();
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
                    <section class="to-check" hidden=move || !state.editing.get()>
                        <h2>{word::check_again()}</h2>
                        <p>{word::check_again_help()}</p>
                        <Links links=s.outdated />
                        <button class="plain-button" on:click=move |_| still_right(state, id)>{word::still_right()}</button>
                    </section>
                })}
                <div lang=(!s.language.is_empty()).then_some(s.language)>{s.told.show()}</div>
            </article>
            {(titles.len() > 1).then(|| view! { <Contents titles /> })}
        }
        .into_any()
    };
    view! {
        <div class="page story" class:editing=open>
            <p class="back"><a href=Page::Stories.href()>{word::all_stories()}</a></p>
            <Suggested on=id />
            {move || if open.get() {
                view! { <StoryForm id /> }.into_any()
            } else {
                found.get().map_or_else(
                    || view! { <p class="lead">{word::gone()}</p> }.into_any(),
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

fn pieces(all: Vec<Piece>, within: &Within) -> AnyView {
    all.into_iter()
        .map(|p| piece(p, within))
        .collect_view()
        .into_any()
}

fn piece(piece: Piece, within: &Within) -> AnyView {
    let (shape, inside) = match piece {
        Piece::Text(t) => return t.into_any(),
        Piece::Break => return view! { <br /> }.into_any(),
        Piece::Rule => return view! { <hr /> }.into_any(),
        Piece::Cite(ids) => return citation(&ids, within),
        Piece::Picture(id, _) if id.kind == Kind::Record => {
            return within.image(id).into_any();
        }
        Piece::Picture(id, caption) => {
            return view! {
                <a class="picture" href=href(id)>
                    <Picture src=picture_url(id) alt=caption.clone() />
                    <span class="caption">{caption}</span>
                </a>
            }
            .into_any();
        }
        Piece::Part(shape, inside) => (shape, pieces(inside, within)),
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

fn citation(ids: &[Id], within: &Within) -> AnyView {
    let links = ids
        .iter()
        .filter_map(|id| within.notes.get(id))
        .map(|(n, link)| view! { <a href=href(link.to) title=link.label.clone()>{*n}</a> })
        .collect_view();
    view! { <sup class="cite">{links}</sup> }.into_any()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use pramen_core::change::apply;
    use serde_json::json;

    use super::*;
    use crate::fixture::project;

    #[test]
    fn the_first_letter_stands_for_a_story_until_there_is_a_picture() {
        let mut project = project();
        let mut add = |ops: serde_json::Value| {
            let ops: Vec<Op> = serde_json::from_value(ops).unwrap();
            let mut used = BTreeMap::from([(Kind::Record, 1), (Kind::Source, 1)]);
            let next = |kind| {
                let n = used.entry(kind).or_insert(0);
                *n += 1;
                *n
            };
            apply(&mut project, &ops, next).unwrap();
            let lines = Lines::default();
            entries(&project, &lines).remove(0).cover
        };
        let story = json!({"op": "create", "kind": "story", "data": {"title": "Jan", "text": "Born [R1]."}});
        assert_eq!(add(json!([story])), Cover::Initial);
        let cut = json!([{"op": "update", "id": "R1", "set": {"parts": [{"scan": 3, "region": "0,0,0.5,0.5"}]}}]);
        let Cover::Image(image) = add(cut) else {
            panic!()
        };
        assert!(image.starts_with("media/records/R1/0"), "{image}");
    }
}
