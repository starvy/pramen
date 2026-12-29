//! What an agent would like to change in the words of a person, shown beside those words.

use leptos::{prelude::*, task::spawn_local};
use pramen_core::{Id, Kind, Project, change::Suggestion};

use crate::{
    api::{self, Failure},
    app::State,
    diff, edit,
    icon::{Icon, icon},
    model::{self, Link},
    text, word,
};

/// The entry beside which a suggestion stands: the first one it would change.
fn home(project: &Project, suggestion: &Suggestion) -> Option<Id> {
    let first = *edit::touched(&suggestion.ops).first()?;
    match first.kind {
        // A fact has a line of its own on the panel of its person.
        Kind::Claim => Some(first),
        _ => model::mention(project, first).map(|link| link.to),
    }
}

/// Reason of every suggestion, with the way to it.
pub fn waiting(project: &Project, suggestions: &[Suggestion]) -> Vec<(Suggestion, Option<Link>)> {
    let with_link = |s: &Suggestion| {
        let link = home(project, s).and_then(|id| model::mention(project, id));
        (s.clone(), link)
    };
    suggestions.iter().map(with_link).collect()
}

/// The suggestions about `on`, while somebody edits.
#[component]
pub fn Suggested(on: Id) -> impl IntoView {
    let state = expect_context::<State>();
    let here = Memo::new(move |_| {
        if !state.editing.get() {
            return Vec::new();
        }
        state.with(|p| {
            state.suggestions.with(|all| {
                let here = all.iter().filter(|s| home(p, s) == Some(on));
                here.cloned().collect()
            })
        })
    });
    view! { <For each=move || here.get() key=|s| s.number let:s><Card suggestion=s /></For> }
}

/// Who suggests it and why, what would change, and the two answers.
#[component]
pub fn Card(suggestion: Suggestion) -> impl IntoView {
    let state = expect_context::<State>();
    let busy = RwSignal::new(false);
    let number = suggestion.number;
    let who = text::suggests(&suggestion.actor);
    let reason = suggestion.reason.clone();
    let touched = StoredValue::new(edit::touched(&suggestion.ops));
    let told = Memo::new(move |_| {
        let project = state.project.get()?;
        diff::suggested(&project, &suggestion)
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
                    let _ = state
                        .suggestions
                        .try_update(|all| all.retain(|s| s.number != number));
                    match change {
                        Some(change) => state.saved(word::accepted().to_owned(), vec![change]),
                        None => state.tell(word::declined().to_owned()),
                    }
                }
                Err(Failure::Conflict { .. }) => {
                    state.tell(word::suggestion_moved().to_owned());
                    state.reload(false);
                }
                Err(failure) => state.tell(failure.to_string()),
            }
        });
    };
    let fits = move || told.with(Option::is_some);
    view! {
        <aside class="suggestion" class:single=move || told.with(|t| t.as_ref().is_some_and(|t| t.len() == 1))>
            <p class="why">{icon(Icon::Spark)}<span><b>{who}</b>" "{reason}</span></p>
            {move || match told.get() {
                Some(told) => told.into_iter().map(diff::entity).collect_view().into_any(),
                None => view! { <p class="soft">{word::does_not_fit()}</p> }.into_any(),
            }}
            <div class="answers">
                <button class="take" hidden=move || !fits() disabled=busy on:click=move |_| decide(true)>
                    {icon(Icon::Check)}{word::accept()}
                </button>
                <button class="leave" disabled=busy on:click=move |_| decide(false)>
                    {icon(Icon::Cross)}{word::decline()}
                </button>
            </div>
        </aside>
    }
}
