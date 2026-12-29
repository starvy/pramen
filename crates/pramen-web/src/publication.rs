//! What of a record or picture a published website shows: one choice, while somebody edits.

use leptos::{ev, prelude::*};
use pramen_core::{
    FAMILY, Id, Kind, Op, PUBLIC, Project, Viewer,
    model::{Part, Record},
};
use serde_json::{Value, json};

use crate::{
    app::State,
    form::next_id,
    model::{self, Link},
    route::href,
    text, word,
};

/// How much of it the website shows. Whoever may be living is left out whatever is chosen here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    Nothing,
    /// What was read, without the picture it was read from.
    Words,
    All,
}

#[derive(Debug, Clone, PartialEq)]
struct Choice {
    title: String,
    now: Reach,
    /// Each with its name. Empty if something else decides.
    options: Vec<(Reach, &'static str)>,
    /// What keeps it from the website although it was allowed.
    because: Option<Link>,
}

fn groups(project: &Project, id: Id) -> Option<&[String]> {
    project.get(id).and_then(|entity| entity.visible_to())
}

/// Whether it is expressly kept from the public, and not only waiting for a decision.
fn is_kept(project: &Project, id: Id) -> bool {
    groups(project, id).is_some() && !is_public(project, id)
}

fn is_public(project: &Project, id: Id) -> bool {
    project
        .get(id)
        .is_some_and(pramen_core::Entity::is_published)
}

fn files(record: &Record) -> impl Iterator<Item = Id> {
    record.parts.iter().filter_map(|part| part.file)
}

fn choice(project: &Project, id: Id, year: i32) -> Option<Choice> {
    let mut decided = false;
    let (title, now, options) = if let Some(record) = project.record(id) {
        // The document it was read from decides about it too.
        decided = files(record).any(|file| is_kept(project, file));
        let pictured = !record.parts.is_empty();
        let now = reach(project, id, record);
        (record.title.clone(), now, options(pictured, true))
    } else {
        let card = model::file_card(project, id)?;
        let words = project.referrers(id).any(|id| id.kind == Kind::Record);
        let now = match groups(project, id) {
            _ if is_public(project, id) => Reach::All,
            None if words => Reach::Words,
            _ => Reach::Nothing,
        };
        (card.title, now, options(words, card.is_picture))
    };
    // A document whose picture cannot be shown and from which nothing was read.
    if options.len() < 2 {
        return None;
    }
    let because = if now == Reach::Nothing {
        None
    } else {
        let hidden = project.hidden_from(&Viewer::Public { year });
        // A picture that waits for a decision hides itself.
        let cause = hidden.get(&id).filter(|cause| **cause != id);
        cause.and_then(|cause| model::mention(project, *cause))
    };
    Some(Choice {
        title,
        now,
        options: if decided { Vec::new() } else { options },
        because,
    })
}

fn reach(project: &Project, id: Id, record: &Record) -> Reach {
    let shown = |part: &Part| is_public(project, part.file.unwrap_or(id));
    if is_kept(project, id) {
        Reach::Nothing
    } else if record.parts.iter().all(shown) {
        Reach::All
    } else {
        Reach::Words
    }
}

fn options(words: bool, picture: bool) -> Vec<(Reach, &'static str)> {
    let all = if words {
        word::text_and_picture()
    } else {
        word::shown()
    };
    let mut options = vec![(Reach::Nothing, word::not_shown())];
    options.extend(words.then(|| (Reach::Words, word::text_only())));
    options.extend(picture.then_some((Reach::All, all)));
    options
}

/// What has to change. A picture may belong to several records, so that a record takes back what was allowed
/// for its pictures, but never keeps the others that were read from them.
fn ops(project: &Project, id: Id, to: Reach) -> Vec<Op> {
    let mut wanted = Vec::new();
    let (kept, open, public) = (json!([FAMILY]), Value::Null, json!([PUBLIC]));
    if let Some(record) = project.record(id) {
        let scans = record.parts.iter().any(|part| part.scan.is_some());
        wanted.push(match to {
            Reach::Nothing => (id, kept),
            Reach::All if scans => (id, public.clone()),
            Reach::Words | Reach::All => (id, open.clone()),
        });
        wanted.extend(files(record).map(|file| match to {
            Reach::All => (file, public.clone()),
            Reach::Nothing | Reach::Words => (file, open.clone()),
        }));
    } else {
        wanted.push(match to {
            Reach::Nothing => (id, kept),
            Reach::Words => (id, open),
            Reach::All => (id, public),
        });
    }
    wanted.sort_by_key(|(id, _)| *id);
    wanted.dedup_by_key(|(id, _)| *id);
    let changes = |(id, to): &(Id, Value)| json!(groups(project, *id)) != *to;
    wanted
        .into_iter()
        .filter(changes)
        .filter_map(|(id, to)| {
            let op = json!({"op": "update", "id": id, "set": {"visible_to": to}});
            serde_json::from_value(op).ok()
        })
        .collect()
}

pub fn this_year() -> i32 {
    i32::try_from(js_sys::Date::new_0().get_full_year()).unwrap_or(i32::MAX)
}

/// The choice for one record or picture, stored at once.
#[component]
pub fn Publication(of: Id) -> impl IntoView {
    let state = expect_context::<State>();
    let choice = Memo::new(move |_| {
        if state.is_closed() {
            return None;
        }
        state.with(|p| choice(p, of, this_year()))
    });
    let name = format!("publication-{}", next_id());
    move || {
        choice.get().map(|Choice { title, now, options, because }| {
            // Nobody reads anything from a portrait.
            let words = of.kind == Kind::Record || options.len() > 2;
            let hint = match now {
                _ if because.is_some() || !words => None,
                Reach::Nothing => Some(word::stays_in_family()),
                Reach::Words => Some(word::picture_not_shown()),
                Reach::All => None,
            };
            let name = name.clone();
            let title = StoredValue::new(title);
            view! {
                <section class="publication">
                    {(!options.is_empty()).then(|| view! {
                            <fieldset class="field options">
                                <legend>{word::on_website()}</legend>
                                <div>{options.into_iter().map(|(option, label)| {
                                    // What is marked is what is stored, also if storing fails.
                                    let choose = move |e: ev::MouseEvent| {
                                        e.prevent_default();
                                        let ops = state.with_untracked(|p| ops(p, of, option));
                                        if !ops.is_empty() {
                                            state.act(ops, title.with_value(|t| text::published(t, label)));
                                        }
                                    };
                                    view! {
                                        <label>
                                            <input type="radio" name=name.clone() prop:checked=now == option on:click=choose />
                                            <span>{label}</span>
                                        </label>
                                    }
                                }).collect_view()}</div>
                            </fieldset>
                    })}
                    {hint.map(|hint| view! { <p class="hint">{hint}</p> })}
                    {because.map(|link| {
                        let [before, after] = text::hidden_with();
                        view! { <p class="hint">{before}<a href=href(link.to)>{link.label}</a>{after}</p> }
                    })}
                </section>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::fixture;

    #[test]
    fn one_choice_decides_about_a_record_and_its_pictures() {
        let mut p = fixture::project();
        let file = |title: &str, letter: &str| json!({"op": "create", "kind": "file", "data": {"title": title, "hash": letter.repeat(64), "extension": "jpg"}});
        let record = |file: &str| json!({"op": "create", "kind": "record", "data": {"source": "S1", "kind": "letter", "title": "Letter", "parts": [{"file": file}]}});
        fixture::change(&mut p, json!([file("Page", "a"), file("Photo", "b")]));
        let [page, photo]: [Id; 2] = p.files().map(|(id, _)| id).collect::<Vec<_>>()[..]
            .try_into()
            .unwrap();
        fixture::change(
            &mut p,
            json!([record(&page.to_string()), record(&page.to_string())]),
        );
        let letters: Vec<Id> = p.referrers(page).collect();
        let now = |p: &Project, id: Id| choice(p, id, 2026).unwrap().now;
        assert_eq!(
            (now(&p, letters[0]), now(&p, page), now(&p, photo)),
            (Reach::Words, Reach::Words, Reach::Nothing)
        );

        let mut choose = |id: Id, to: Reach| {
            let ops = ops(&p, id, to);
            fixture::change(&mut p, serde_json::to_value(ops).unwrap());
            [letters[0], letters[1], page].map(|id| now(&p, id))
        };
        assert_eq!(choose(letters[0], Reach::All), [Reach::All; 3]);
        // The other entry on the page keeps its words, but the picture shows both.
        assert_eq!(
            choose(letters[0], Reach::Nothing),
            [Reach::Nothing, Reach::Words, Reach::Words]
        );
        assert_eq!(choose(letters[0], Reach::Words), [Reach::Words; 3]);
        choose(page, Reach::Nothing);
        let held = choice(&p, letters[1], 2026).unwrap();
        assert!(held.options.is_empty() && held.because.unwrap().to == page);
    }
}
