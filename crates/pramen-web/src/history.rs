//! Everything that was changed, by whom and why, and the way to take it back.

use std::collections::BTreeSet;

use leptos::{prelude::*, task::spawn_local};
use pramen_core::ActorKind;
use wasm_bindgen::JsValue;

use crate::{
    api::{self, ChangeEntry},
    app::State,
    diff,
    icon::{Icon, icon},
    language::get,
    model,
    presence::AtWork,
    route::href,
    suggest::{Card, waiting},
    text, word,
};

/// Entities named in one change; the rest is counted.
const NAMED: usize = 6;

/// What was done on one day, the newest first.
#[derive(Debug, Clone, PartialEq)]
struct Day {
    name: String,
    changes: Vec<ChangeEntry>,
}

fn days(changes: Vec<ChangeEntry>) -> Vec<Day> {
    let mut days: Vec<Day> = Vec::new();
    for c in changes {
        let name = local(&c.at).0;
        match days.last_mut().filter(|day| day.name == name) {
            Some(day) => day.changes.push(c),
            None => days.push(Day {
                name,
                changes: vec![c],
            }),
        }
    }
    days
}

#[component]
pub fn History() -> impl IntoView {
    let state = expect_context::<State>();
    let days = Memo::new(move |_| days(state.changes.get()));
    let waiting = move || {
        let suggestions = state.suggestions.get();
        let waiting = state.with(|p| waiting(p, &suggestions));
        (!waiting.is_empty()).then(|| {
            view! {
                <section class="suggested">
                    <h2>{word::suggestions()}</h2>
                    <p class="hint">{word::suggestions_help()}</p>
                    <ul>
                        {waiting.into_iter().map(|(s, link)| match link {
                            Some(link) => view! {
                                <li>
                                    <a href=href(link.to) on:click=move |_| state.editing.set(true)>{link.label}</a>
                                    " "<span class="soft">{s.reason}</span>
                                </li>
                            }.into_any(),
                            // Nothing is left of what it was about, so it stands here.
                            None => view! { <li><Card suggestion=s /></li> }.into_any(),
                        }).collect_view()}
                    </ul>
                </section>
            }
        })
    };
    view! {
        <div class="page history">
            <h1>{word::history()}</h1>
            <p class="lead">{move || if state.changes.with(Vec::is_empty) { word::no_history() } else { word::history_help() }}</p>
            <AtWork />
            {waiting}
            {move || days.get().into_iter().map(|day| view! {
                <section class="day">
                    <h2>{day.name}</h2>
                    {day.changes.into_iter().map(|c| view! { <Entry change=c /> }).collect_view()}
                </section>
            }).collect_view()}
        </div>
    }
}

/// Date and time of day where the reader is.
fn local(at: &str) -> (String, String) {
    let date = js_sys::Date::new(&JsValue::from_str(at));
    if date.get_time().is_nan() {
        return (String::new(), at.to_owned());
    }
    let day = js_sys::Object::new();
    for (key, value) in [
        ("weekday", "long"),
        ("day", "numeric"),
        ("month", "long"),
        ("year", "numeric"),
    ] {
        // Setting a property of a new plain object cannot fail.
        let _ = js_sys::Reflect::set(&day, &key.into(), &value.into());
    }
    let time = format!("{:02}:{:02}", date.get_hours(), date.get_minutes());
    // Otherwise English comes with the American order.
    let locale = match get("code") {
        "en" => "en-GB",
        code => code,
    };
    (String::from(date.to_locale_date_string(locale, &day)), time)
}

/// A small sign of who did it: the name stands beside it.
fn mark(kind: ActorKind) -> impl IntoView {
    let (class, sign) = match kind {
        ActorKind::Agent => ("mark agent", Icon::Spark),
        ActorKind::Import => ("mark", Icon::Import),
        ActorKind::Human => ("mark", Icon::Person),
    };
    view! { <span class=class>{icon(sign)}</span> }
}

/// People and other things a change touched, each named once: claims of one person look alike in a list.
fn touched(state: State, c: &ChangeEntry) -> impl IntoView + use<> {
    let mut touched: Vec<(String, Option<String>)> = Vec::new();
    for id in &c.ids {
        let item = state.with(|p| model::mention(p, *id)).map_or_else(
            || (text::removed(*id), None),
            |link| (link.label, Some(href(link.to))),
        );
        if !touched.contains(&item) {
            touched.push(item);
        }
    }
    let rest = touched.len().saturating_sub(NAMED);
    view! {
        <ul class="touched">
            {touched.into_iter().take(NAMED).map(|(name, link)| match link {
                Some(link) => view! { <li><a href=link>{name}</a></li> }.into_any(),
                None => view! { <li>{name}</li> }.into_any(),
            }).collect_view()}
            {(rest > 0).then(|| view! { <li>{text::more(rest)}</li> })}
        </ul>
    }
}

#[component]
fn Entry(change: ChangeEntry) -> impl IntoView {
    let state = expect_context::<State>();
    let number = change.number;
    let c = change.clone();
    // Fetched when somebody wants to see it; `Err` says why it could not be.
    let details = RwSignal::new(None::<Result<Vec<pramen_core::Change>, String>>);
    let open = RwSignal::new(false);
    let toggle = move |_| {
        open.update(|open| *open = !*open);
        if open.get_untracked() && !matches!(details.get_untracked(), Some(Ok(_))) {
            spawn_local(async move {
                let found = api::change(number).await;
                let _ = details.try_set(Some(found.map(|c| c.changes).map_err(|e| e.to_string())));
            });
        }
    };
    // What was taken back already, and not brought back since.
    let undone = Memo::new(move |_| {
        state.changes.with(|changes| {
            let mut gone = BTreeSet::new();
            for c in changes {
                if let Some(target) = c.undoes.filter(|_| !gone.contains(&c.number)) {
                    gone.insert(target);
                }
            }
            gone.contains(&number)
        })
    });
    view! {
        <article class="change">
            {mark(c.actor.kind)}
            <div>
                <p class="reason">{c.reason}</p>
                <p class="who">
                    <span class="actor">{text::actor(&c.actor)}</span>
                    <time datetime=c.at.clone()>{local(&c.at).1}</time>
                    <button class="show-more" aria-expanded=move || open.get().to_string() on:click=toggle>
                        {move || if open.get() { word::show_less() } else { word::show_more() }}
                    </button>
                </p>
                {move || (!open.get()).then(|| touched(state, &change))}
                <div class="told" hidden=move || !open.get()>
                    {move || match details.get() {
                        None => ().into_any(),
                        Some(Err(why)) => view! { <p class="failed" role="alert">{why}</p> }.into_any(),
                        Some(Ok(changes)) => state
                            .with(|p| diff::tell(p, &changes))
                            .into_iter()
                            .map(diff::entity)
                            .collect_view()
                            .into_any(),
                    }}
                </div>
            </div>
            <div class="verdict">
                {move || if undone.get() {
                    view! { <span class="soft">{word::taken_back()}</span> }.into_any()
                } else {
                    view! {
                        <button class="quiet-button" on:click=move |_| state.undo(vec![number])>{icon(Icon::Undo)}{word::undo()}</button>
                    }.into_any()
                }}
            </div>
        </article>
    }
}
