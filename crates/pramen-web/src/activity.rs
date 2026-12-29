//! Who changed what and why, and the review of what agents did.

use leptos::{prelude::*, task::spawn_local};
use pramen_core::ActorKind;
use wasm_bindgen::JsValue;

use crate::{
    api::{self, ChangeEntry},
    app::{State, is_unreviewed, unreviewed},
    model,
    route::href,
    text,
};

/// Entities named in one change; the rest is counted.
const NAMED: usize = 6;

#[component]
pub fn Activity() -> impl IntoView {
    let state = expect_context::<State>();
    let list = move || {
        let changes = state.changes.get();
        let mut day = String::new();
        changes
            .into_iter()
            .map(|c| {
                let (date, time) = local(&c.at);
                let heading = (date != day).then(|| view! { <h2>{date.clone()}</h2> });
                day = date;
                view! { {heading} {entry(state, c, time)} }
            })
            .collect_view()
    };
    view! {
        <div class="page activity">
            <h1>{text::ACTIVITY}</h1>
            <p class="lead">{move || state.changes.with(|c| {
                if c.is_empty() { text::NO_ACTIVITY.to_owned() } else { text::waiting(unreviewed(c)) }
            })}</p>
            {list}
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
    (
        String::from(date.to_locale_date_string("en-GB", &day)),
        time,
    )
}

fn entry(state: State, c: ChangeEntry, time: String) -> impl IntoView {
    let by_person = c.actor.kind == ActorKind::Human;
    let waiting = is_unreviewed(&c);
    let failed = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let number = c.number;
    let review = move |_| {
        busy.set(true);
        spawn_local(async move {
            if api::review(&[number]).await.is_ok() {
                state.reload(false);
            } else {
                failed.set(true);
                busy.set(false);
            }
        });
    };
    // Claims of one person look alike in a list; say each thing once.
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
        <article class="change" class:waiting=waiting>
            <p class="who">
                <svg viewBox="0 0 20 20" aria-hidden="true">
                    {match c.actor.kind {
                        ActorKind::Agent => view! { <path d="M10 2.5l1.8 5.7 5.7 1.8-5.7 1.8L10 17.5l-1.8-5.7L2.5 10l5.7-1.8z" /> }.into_any(),
                        ActorKind::Import => view! { <path d="M10 3v9M6 8.5l4 4 4-4M3.5 16.5h13" /> }.into_any(),
                        ActorKind::Human => view! { <circle cx="10" cy="6.5" r="3.5" /><path d="M3.5 17.5c.6-4 3-6 6.5-6s5.9 2 6.5 6" /> }.into_any(),
                    }}
                </svg>
                <span class="actor">{text::actor(&c.actor)}</span>
                <time datetime=c.at>{time}</time>
            </p>
            <div>
                <p class="reason">{c.reason}</p>
                {c.undoes.map(|n| view! { <p class="undoes">{text::undoes(n)}</p> })}
                <ul class="touched">
                    {touched.into_iter().take(NAMED).map(|(name, link)| match link {
                        Some(link) => view! { <li><a href=link>{name}</a></li> }.into_any(),
                        None => view! { <li>{name}</li> }.into_any(),
                    }).collect_view()}
                    {(rest > 0).then(|| view! { <li>{text::more(rest)}</li> })}
                </ul>
            </div>
            <div class="verdict">
                {if waiting {
                    view! {
                        <span class="flag">{text::UNREVIEWED}</span>
                        <button class="plain-button" disabled=busy on:click=review>{text::REVIEW}</button>
                        {move || failed.get().then(|| view! { <p class="failed" role="alert">{text::REVIEW_FAILED}</p> })}
                    }.into_any()
                } else if !by_person {
                    view! { <span class="done">{text::REVIEWED}</span> }.into_any()
                } else {
                    ().into_any()
                }}
            </div>
        </article>
    }
}
