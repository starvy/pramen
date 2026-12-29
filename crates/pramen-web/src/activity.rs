//! What agents would like to change, what they did and nobody has looked at yet, and all that came before.

use std::collections::BTreeSet;

use leptos::{prelude::*, task::spawn_local};
use pramen_core::{ActorKind, change::Suggestion};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{HtmlElement, KeyboardEvent};

use crate::{
    api::{self, ChangeEntry, Failure},
    app::{State, is_unreviewed},
    diff::{self, Field, Happened, Told},
    edit, model,
    presence::AtWork,
    record::prose,
    route::href,
    text,
};

/// Entities named in one change; the rest is counted.
const NAMED: usize = 6;

/// Changes of one agent on one day, which are looked at together.
#[derive(Debug, Clone, PartialEq)]
struct Group {
    day: String,
    actor: String,
    changes: Vec<ChangeEntry>,
}

/// The newest first, as in `changes`.
fn groups(changes: Vec<ChangeEntry>, by_actor: bool) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for c in changes {
        let day = local(&c.at).0;
        let actor = if by_actor {
            text::actor(&c.actor)
        } else {
            String::new()
        };
        match groups.iter_mut().find(|g| g.day == day && g.actor == actor) {
            Some(group) => group.changes.push(c),
            None => groups.push(Group {
                day,
                actor,
                changes: vec![c],
            }),
        }
    }
    groups
}

/// What nobody has looked at yet, as it stands on the page.
fn to_review(mut changes: Vec<ChangeEntry>) -> Vec<Group> {
    changes.retain(is_unreviewed);
    groups(changes, true)
}

#[component]
pub fn Activity() -> impl IntoView {
    let state = expect_context::<State>();
    let waiting = Memo::new(move |_| to_review(state.changes.get()));
    let done = Memo::new(move |_| {
        let mut changes = state.changes.get();
        changes.retain(|c| !is_unreviewed(c));
        groups(changes, false)
    });
    let asked = move || state.suggestions.with(Vec::len);
    let lead = move || {
        let open = waiting.with(|w| w.iter().map(|g| g.changes.len()).sum());
        if state.changes.with(Vec::is_empty) {
            text::NO_ACTIVITY.to_owned()
        } else {
            text::waiting(open, asked())
        }
    };
    view! {
        <div class="page activity">
            <h1>{text::ACTIVITY}</h1>
            <p class="lead">{lead}</p>
            <AtWork />
            <Show when=move || { asked() > 0 }>
                <section>
                    <h2>{text::SUGGESTIONS}</h2>
                    <p class="hint">{text::SUGGESTIONS_HELP}</p>
                    <For each=move || state.suggestions.get() key=|s| s.number let:s>
                        <Asked suggestion=s />
                    </For>
                </section>
            </Show>
            <Show when=move || !waiting.with(Vec::is_empty)>
                <section class="to-review" on:keydown=move |e| on_key(state, &e)>
                    <h2>{text::TO_REVIEW}</h2>
                    <p class="hint keys">{text::REVIEW_KEYS}</p>
                    {move || waiting.get().into_iter().map(|g| review_group(state, g)).collect_view()}
                </section>
            </Show>
            {move || done.get().into_iter().map(|g| view! {
                <section>
                    <h2>{g.day}</h2>
                    {g.changes.into_iter().map(|c| view! { <Entry change=c /> }).collect_view()}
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
    (
        String::from(date.to_locale_date_string("en-GB", &day)),
        time,
    )
}

fn review_group(state: State, group: Group) -> impl IntoView {
    let numbers: Vec<u32> = group.changes.iter().map(|c| c.number).collect();
    let all = (numbers.len() > 1).then(|| {
        view! {
            <button class="quiet-button" on:click=move |_| review(state, numbers.clone())>
                {text::review_all(numbers.len())}
            </button>
        }
    });
    view! {
        <div class="group">
            <h3>{text::group(&group.actor, &group.day)}</h3>
            {all}
        </div>
        {group.changes.into_iter().map(|c| view! { <Entry change=c /> }).collect_view()}
    }
}

/// Marks changes as looked at, at once on the screen, and moves on to the next one.
fn review(state: State, numbers: Vec<u32>) {
    let order = to_review(state.changes.get_untracked());
    let left = order.iter().flat_map(|g| &g.changes).map(|c| c.number);
    let next = left
        .skip_while(|n| !numbers.contains(n))
        .find(|n| !numbers.contains(n));
    state.changes.update(|changes| {
        for c in changes.iter_mut().filter(|c| numbers.contains(&c.number)) {
            c.reviewed_at = Some(String::new());
        }
    });
    if let Some(next) = next {
        request_animation_frame(move || focus(&format!("[data-change='{next}']")));
    }
    spawn_local(async move {
        if api::review(&numbers).await.is_err() {
            state.tell(text::REVIEW_FAILED.to_owned());
            state.reload(false);
        }
    });
}

fn focus(selector: &str) {
    let found = document().query_selector(selector).ok().flatten();
    if let Some(el) = found.and_then(|el| el.dyn_into::<HtmlElement>().ok()) {
        let _ = el.focus();
    }
}

/// `j` and `k` or the arrows walk through the changes; what is focused is reviewed, opened or undone.
fn on_key(state: State, e: &KeyboardEvent) {
    if e.ctrl_key() || e.meta_key() || e.alt_key() {
        return;
    }
    let target = e.target().and_then(|t| t.dyn_into::<HtmlElement>().ok());
    let Some(target) = target else { return };
    let Ok(Some(entry)) = target.closest(".change") else {
        return;
    };
    let number = entry
        .get_attribute("data-change")
        .and_then(|n| n.parse::<u32>().ok());
    let Some(number) = number else { return };
    let step = |by: isize| {
        let order: Vec<u32> = to_review(state.changes.get_untracked())
            .iter()
            .flat_map(|g| g.changes.iter().map(|c| c.number))
            .collect();
        let here = order.iter().position(|n| *n == number)?;
        order.get(here.checked_add_signed(by)?).copied()
    };
    let on_entry = target == entry.clone().unchecked_into::<HtmlElement>();
    match e.key().as_str() {
        "j" | "ArrowDown" => {
            if let Some(next) = step(1) {
                focus(&format!("[data-change='{next}']"));
            }
        }
        "k" | "ArrowUp" => {
            if let Some(next) = step(-1) {
                focus(&format!("[data-change='{next}']"));
            }
        }
        "Enter" | " " if on_entry => {
            if let Ok(Some(button)) = entry.query_selector(".show-more") {
                button.unchecked_into::<HtmlElement>().click();
            }
        }
        "r" => review(state, vec![number]),
        "u" => state.undo(vec![number]),
        _ => return,
    }
    e.prevent_default();
}

/// A suggestion with what would change, and the two answers.
#[component]
fn Asked(suggestion: Suggestion) -> impl IntoView {
    let state = expect_context::<State>();
    let busy = RwSignal::new(false);
    let Suggestion {
        number,
        ref at,
        ref actor,
        ref reason,
        ..
    } = suggestion;
    let who = view! { <Who actor=actor.clone() at=at.clone() /> };
    let reason = reason.clone();
    let touched = StoredValue::new(edit::touched(&suggestion.ops));
    let told = Memo::new(move |_| {
        state
            .project
            .with(|p| diff::suggested(p.as_deref()?, &suggestion))
    });
    let decide = move |accept: bool| {
        // What is on the screen now is what the person decides about.
        let seen = state.with_untracked(|p| {
            let ids = touched.get_value();
            ids.into_iter().map(|id| (id, p.revision(id))).collect()
        });
        busy.set(true);
        spawn_local(async move {
            let result = if accept {
                api::accept(number, &seen).await
            } else {
                api::decline(number).await.map(|()| None)
            };
            let _ = busy.try_set(false);
            match result {
                Ok(change) => {
                    state
                        .suggestions
                        .update(|s| s.retain(|s| s.number != number));
                    match change {
                        Some(change) => state.saved(text::ACCEPTED.to_owned(), vec![change]),
                        None => state.tell(text::DECLINED.to_owned()),
                    }
                }
                Err(Failure::Conflict { .. }) => {
                    state.tell(text::SUGGESTION_MOVED.to_owned());
                    state.reload(false);
                }
                Err(failure) => state.tell(failure.to_string()),
            }
        });
    };
    let fits = move || told.with(Option::is_some);
    view! {
        <article class="change waiting">
            {who}
            <div>
                <p class="reason">{reason}</p>
                {move || match told.get() {
                    Some(told) => told.into_iter().map(entity).collect_view().into_any(),
                    None => view! { <p class="soft">{text::DOES_NOT_FIT}</p> }.into_any(),
                }}
                <div class="form-end">
                    <button class="main-button" hidden=move || !fits() disabled=busy on:click=move |_| decide(true)>{text::ACCEPT}</button>
                    <button class="plain-button" disabled=busy on:click=move |_| decide(false)>{text::DECLINE}</button>
                </div>
            </div>
        </article>
    }
}

/// Who did it, and when.
#[component]
fn Who(actor: pramen_core::Actor, at: String) -> impl IntoView {
    let time = local(&at).1;
    view! {
        <p class="who">
            <svg viewBox="0 0 20 20" aria-hidden="true">
                {match actor.kind {
                    ActorKind::Agent => view! { <path d="M10 2.5l1.8 5.7 5.7 1.8-5.7 1.8L10 17.5l-1.8-5.7L2.5 10l5.7-1.8z" /> }.into_any(),
                    ActorKind::Import => view! { <path d="M10 3v9M6 8.5l4 4 4-4M3.5 16.5h13" /> }.into_any(),
                    ActorKind::Human => view! { <circle cx="10" cy="6.5" r="3.5" /><path d="M3.5 17.5c.6-4 3-6 6.5-6s5.9 2 6.5 6" /> }.into_any(),
                }}
            </svg>
            <span class="actor">{text::actor(&actor)}</span>
            <time datetime=at>{time}</time>
        </p>
    }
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
    let waiting = is_unreviewed(&change);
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
        <article class="change" class:waiting=waiting data-change=number.to_string() tabindex=waiting.then_some("0")>
            <Who actor=c.actor at=c.at />
            <div>
                <p class="reason">{c.reason}</p>
                {move || (!open.get()).then(|| touched(state, &change))}
                <div class="told" hidden=move || !open.get()>
                    {move || match details.get() {
                        None => ().into_any(),
                        Some(Err(why)) => view! { <p class="failed" role="alert">{why}</p> }.into_any(),
                        Some(Ok(changes)) => state
                            .with(|p| diff::tell(p, &changes))
                            .into_iter()
                            .map(entity)
                            .collect_view()
                            .into_any(),
                    }}
                </div>
                <button class="show-more" aria-expanded=move || open.get().to_string() on:click=toggle>
                    {move || if open.get() { text::SHOW_LESS } else { text::SHOW_MORE }}
                </button>
            </div>
            <div class="verdict">
                {waiting.then(|| view! {
                    <button class="plain-button" on:click=move |_| review(state, vec![number])>{text::LOOKS_RIGHT}</button>
                })}
                {move || if undone.get() {
                    view! { <span class="soft">{text::TAKEN_BACK}</span> }.into_any()
                } else {
                    view! {
                        <button class="quiet-button" on:click=move |_| state.undo(vec![number])>{text::UNDO}</button>
                    }.into_any()
                }}
            </div>
        </article>
    }
}

/// One entity before and after.
fn entity(told: Told) -> impl IntoView {
    let mark = match told.what {
        Happened::New => text::NEW,
        Happened::Changed => "",
        Happened::Removed => text::REMOVED,
    };
    let title = match told.link {
        Some(id) => view! { <a href=href(id)>{told.title}</a> }.into_any(),
        None => told.title.into_any(),
    };
    let changed = told.what == Happened::Changed;
    let side = move |field: Field| {
        let Field {
            label,
            before,
            after,
        } = field;
        let (was, is) = (!before.is_empty(), !after.is_empty());
        view! {
            <dt>{label}</dt>
            <dd>
                {was.then(|| view! { <del>{prose(before)}</del> })}
                {(was && is).then_some(" ")}
                {if is {
                    view! { <ins>{prose(after)}</ins> }.into_any()
                } else if changed {
                    view! { <span class="soft">{text::NOTHING}</span> }.into_any()
                } else {
                    ().into_any()
                }}
            </dd>
        }
    };
    view! {
        <div class="entity" class:compared=changed>
            <p>{(!mark.is_empty()).then(|| view! { <span class="mark">{mark}</span>" " })}{title}</p>
            <dl>{told.fields.into_iter().map(side).collect_view()}</dl>
        </div>
    }
}
