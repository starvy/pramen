//! The first start: a small form for the family one knows by heart, or an agent that asks.

use leptos::{prelude::*, task::spawn_local};
use pramen_core::{Id, Kind};
use serde_json::json;

use crate::{
    api,
    app::State,
    chart::Line,
    edit::{self, Known},
    form::{DateText, Form, Frame, Text, date_of},
    model, text, word,
};

/// Paths from oneself, in the order of [`edit::family`].
const PATHS: [&str; edit::FAMILY] = ["", "f", "m", "ff", "fm", "mf", "mm"];

#[derive(Debug, Clone, Copy)]
struct Slot {
    name: RwSignal<String>,
    born: RwSignal<String>,
}

/// Shown while nobody is in the project. `asked` gets the person to start from once there is one.
#[component]
pub fn Welcome(asked: RwSignal<Option<Id>>) -> impl IntoView {
    let state = expect_context::<State>();
    let form = Form::new(state);
    let slots = PATHS.map(|_| Slot {
        name: RwSignal::new(String::new()),
        born: RwSignal::new(String::new()),
    });
    let save = move |()| {
        let mut family = Vec::new();
        for slot in slots {
            let Ok(born) = date_of(slot.born) else {
                return form.refuse(word::date_unreadable());
            };
            let name = slot.name.get_untracked().trim().to_owned();
            if name.is_empty() && born.is_some() {
                return form.refuse(word::name_the_date());
            }
            family.push((!name.is_empty()).then_some(Known { name, born }));
        }
        let Some(ops) = edit::family(&family) else {
            return form.refuse(word::family_has_gap());
        };
        form.save(ops, word::first_entry().to_owned(), move |applied| {
            let Some(me) = applied.created.first().map(|(_, id)| *id) else {
                return;
            };
            asked.set(Some(me));
            state.editing.set(true);
            spawn_local(async move {
                if let Err(failure) = api::set_root(me).await {
                    state.tell(failure.to_string());
                }
            });
        });
    };
    let setup = RwSignal::new(None::<api::Setup>);
    spawn_local(async move {
        // The page may be left by now; without an answer the general command stands there.
        let _ = setup.try_set(api::setup().await.ok());
    });
    let command = Signal::derive(move || {
        setup.with(|s| {
            let places = s.as_ref().map(|s| (s.program.as_str(), s.project.as_str()));
            text::connect_command(places)
        })
    });
    let slot = move |n: usize| {
        let Slot { name, born } = slots[n];
        let path = PATHS[n];
        view! {
            <fieldset class=format!("kin {} at-{n}", Line::of_key(path).class())>
                <legend>{text::me_and_mine(n)}</legend>
                <Text label=word::name() value=name />
                <DateText label=word::born() value=born example=word::year_example() />
            </fieldset>
        }
    };
    view! {
        <div class="page welcome">
            <h1>{word::welcome()}</h1>
            <p class="lead">{word::welcome_help()}</p>
            <Frame form title=word::first_family().to_owned() cancel=false save>
                <div class="first-family">{(0..PATHS.len()).map(slot).collect_view()}</div>
            </Frame>
            <section class="interview">
                <h2>{word::interview()}</h2>
                <p>{word::interview_help()}</p>
                <Copied label=word::connect() words=command />
                <Copied label=word::then_say() words=Signal::stored(word::interview_me().to_owned()) />
            </section>
        </div>
    }
}

/// Words to take along to another window.
#[component]
fn Copied(label: &'static str, words: Signal<String>) -> impl IntoView {
    let done = RwSignal::new(false);
    let copy = move |_| {
        let writing = window()
            .navigator()
            .clipboard()
            .write_text(&words.get_untracked());
        spawn_local(async move {
            // Refused, the words can still be selected.
            let written = wasm_bindgen_futures::JsFuture::from(writing).await;
            let _ = done.try_set(written.is_ok());
        });
    };
    view! {
        <p>{label}</p>
        <div class="copied">
            <code>{words}</code>
            <button class="plain-button" on:click=copy>
                {move || if done.get() { word::copied() } else { word::copy() }}
            </button>
        </div>
    }
}

/// The end of the first start: a question that an agent can begin with.
#[component]
pub fn FirstQuestion(me: Id, asked: RwSignal<Option<Id>>) -> impl IntoView {
    let state = expect_context::<State>();
    let about = Memo::new(move |_| {
        state.with(|p| Some((model::first_question(p, me)?, p.persons().count())))
    });
    let keep = move |_| {
        let Some((person, _)) = about.get_untracked() else {
            return asked.set(None);
        };
        let name = state.with_untracked(|p| model::person_name(p, person));
        let title = text::first_question(&name);
        let question = json!({"title": title, "persons": [person]});
        spawn_local(async move {
            let ops = [edit::create(Kind::Question, None, question)];
            match api::apply(&ops, &text::asked(&title), &api::Seen::new()).await {
                Ok(applied) => {
                    let _ = asked.try_set(None);
                    state.saved(text::asked(&title), applied.number.into_iter().collect());
                }
                Err(failure) => state.tell(failure.to_string()),
            }
        });
    };
    view! {
        <div class="page welcome">
            {move || about.get().map(|(person, people)| {
                let name = state.with(|p| model::person_name(p, person));
                view! {
                    <h1>{text::entered(people)}</h1>
                    <p class="lead">{word::question_help()}</p>
                    <blockquote>{text::first_question(&name)}</blockquote>
                    <div class="form-end">
                        <button class="main-button" on:click=keep>{word::keep_question()}</button>
                        <button class="plain-button" on:click=move |_| asked.set(None)>{word::show_tree()}</button>
                    </div>
                }
            })}
        </div>
    }
}
