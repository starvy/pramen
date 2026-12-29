//! Writing a story: Markdown on one side, how it will read on the other, and citing by name.

use std::sync::Arc;

use leptos::{html, prelude::*, wasm_bindgen::JsCast};
use pramen_core::{Entity, Id, Kind, Project, model::Story};
use web_sys::{HtmlElement, HtmlTextAreaElement, KeyboardEvent};

use crate::{
    app::{State, current_route, go},
    edit::{self, Pick},
    form::{Form, Frame, Picker, Text},
    model::{self, Choice, find_files, find_people, find_records},
    route::{Page, Route, href},
    stories::Told,
    text, word,
};

/// Stands for the story that is being written first.
pub const NEW_STORY: Id = Id::new(Kind::Story, 0);

/// What was typed and not saved yet. It outlives the form, because somebody may look something up.
#[derive(Debug, Clone)]
pub struct Draft {
    pub on: Id,
    /// The project when it was begun. A change of somebody else since then must not be overwritten unseen.
    pub base: Arc<Project>,
    pub title: String,
    pub text: String,
}

/// People, records and pictures a story can name.
fn find_anything(project: &Project, query: &str) -> Vec<Choice> {
    [find_people, find_records, find_files]
        .into_iter()
        .flat_map(|find| find(project, query).into_iter().take(5))
        .collect()
}

/// The Markdown that names `id`.
fn citation(project: &Project, id: Id) -> String {
    let label = model::mention(project, id).map(|l| l.label);
    let label = label.unwrap_or_default().replace(['[', ']'], "");
    match id.kind {
        Kind::Record => format!("[{id}]"),
        Kind::File => format!("![{label}]({id})"),
        _ => format!("[{label}]({id})"),
    }
}

#[component]
pub fn StoryForm(id: Id) -> impl IntoView {
    let state = expect_context::<State>();
    let draft = state.draft.get_untracked().filter(|d| d.on == id);
    let form = match &draft {
        Some(draft) => Form::on(state, Arc::clone(&draft.base)),
        None => Form::new(state),
    };
    let before = form.base().story(id).cloned();
    let restored = draft.is_some();
    let (title, words) = match (draft, &before) {
        (Some(d), _) => (d.title, d.text),
        (None, Some(s)) => (s.title.clone(), s.text.clone()),
        (None, None) => (String::new(), String::new()),
    };
    state.typed.set(restored);
    let title = RwSignal::new(title);
    let words = RwSignal::new(words);
    Effect::new(move |_| {
        let (title, text) = (title.get(), words.get());
        if state.typed.get() {
            state.draft.set(Some(Draft {
                on: id,
                base: form.base(),
                title,
                text,
            }));
        }
    });

    let area = NodeRef::<html::Textarea>::new();
    let cite = RwSignal::new(None::<Pick>);
    let citing = NodeRef::<html::Div>::new();
    Effect::new(move |_| {
        if let (Some(Pick::Known(chosen)), Some(area)) = (cite.get(), area.get_untracked()) {
            let markdown = state.with_untracked(|p| citation(p, chosen));
            insert(&area, &markdown);
            words.set(area.value());
            state.typed.set(true);
            cite.set(None);
        }
    });
    // An @ at the start of a word goes to the field that finds what to name.
    let on_key = move |e: KeyboardEvent| {
        let area = area.get_untracked().filter(|_| e.key() == "@");
        if area.is_some_and(|area| starts_word(&area)) {
            e.prevent_default();
            let field = citing
                .get_untracked()
                .and_then(|c| c.query_selector("input").ok().flatten());
            if let Some(field) = field.and_then(|f| f.dyn_into::<HtmlElement>().ok()) {
                let _ = field.focus();
            }
        }
    };

    let heading = before
        .as_ref()
        .map_or_else(|| word::write_story().to_owned(), |s| text::edit(&s.title));
    let save = move |()| {
        let after = Story {
            title: title.get_untracked().trim().to_owned(),
            text: words.get_untracked().trim().to_owned(),
            ..before.clone().unwrap_or_default()
        };
        if after.title.is_empty() || after.text.is_empty() {
            return form.refuse(word::needs_story());
        }
        let reason = text::wrote(&after.title);
        let json = |s: Story| Entity::Story(s).to_json();
        let op = match &before {
            Some(before) => edit::update(id, &json(before.clone()), &json(after)),
            None => Some(edit::create(Kind::Story, None, json(after))),
        };
        form.save(op.into_iter().collect(), reason, move |applied| {
            if let Some((_, new)) = applied.created.first() {
                go(&href(*new));
            }
        });
    };
    view! {
        <Frame form title=heading save>
            {restored.then(|| view! { <p class="hint">{word::draft_back()}</p> })}
            <Text label=word::title() value=title />
            <div class="writing">
                <div class="write">
                    <label class="field">
                        <span>{word::story_text()}</span>
                        <textarea node_ref=area rows=18 bind:value=words on:keydown=on_key></textarea>
                        <small>{word::markdown_help()}</small>
                    </label>
                    <div node_ref=citing>
                        <Picker label=word::cite() value=cite find=find_anything />
                    </div>
                </div>
                <section class="preview" aria-label=word::preview()>
                    <h4>{word::preview()}</h4>
                    {move || state.with(|p| words.with(|w| Some(Told::new(p, w)))).map(Told::show)}
                </section>
            </div>
        </Frame>
    }
}

/// Whether the cursor stands where a word may begin.
fn starts_word(area: &HtmlTextAreaElement) -> bool {
    let Ok(Some(at @ 1..)) = area.selection_start() else {
        return true;
    };
    // The browser counts in UTF-16.
    let before = area.value().encode_utf16().nth(at as usize - 1);
    before
        .and_then(|unit| char::from_u32(u32::from(unit)))
        .is_some_and(char::is_whitespace)
}

/// Puts `markdown` where the cursor is, and the cursor behind it.
fn insert(area: &HtmlTextAreaElement, markdown: &str) {
    let start = area.selection_start().ok().flatten().unwrap_or(0);
    let end = area.selection_end().ok().flatten().unwrap_or(start);
    // Fails only for a selection that does not exist.
    let _ = area.set_range_text_with_start_and_end_and_mode(markdown, start, end, "end");
    let _ = area.focus();
}

/// A new story on a page of its own.
#[component]
pub fn NewStory() -> impl IntoView {
    let state = expect_context::<State>();
    state.open_here(NEW_STORY);
    // Cancelled, unless saving has already led on to the story.
    Effect::new(move |_| {
        let here = current_route() == Route::Page(Page::NewStory);
        if state.open.with(Option::is_none) && here {
            go(&Page::Stories.href());
        }
    });
    view! {
        <div class="page story editing">
            <StoryForm id=NEW_STORY />
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{id, project};

    #[test]
    fn citations_are_what_the_core_reads() {
        let project = project();
        assert_eq!(citation(&project, id("P1")), "[Jan Novák](P1)");
        assert_eq!(citation(&project, id("R1")), "[R1]");
    }
}
