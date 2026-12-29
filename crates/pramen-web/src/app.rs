//! Shell: loads the snapshot, follows changes and decides which page and panel are open.

use std::{collections::BTreeSet, sync::Arc, time::Duration};

use leptos::{ev, prelude::*, task::spawn_local};
use pramen_core::{ActorKind, Finding, Id, Project, check::check};

use crate::{
    activity::Activity,
    api::{self, ChangeEntry},
    chart::{Chart, Lines, chart},
    panel::Panel,
    questions::Questions,
    route::{Page, Route},
    search::Search,
    stories::{Stories, Story},
    text,
    tree::Tree,
};

/// Shared by all views; every field is a cheap handle.
#[derive(Debug, Clone, Copy)]
pub struct State {
    pub project: RwSignal<Option<Arc<Project>>>,
    pub changes: RwSignal<Vec<ChangeEntry>>,
    /// Whose ancestors the tree shows; the person the research starts from if nobody was chosen.
    pub centre: RwSignal<Option<Id>>,
    /// People whose other relatives are listed under them in the tree.
    pub unfolded: RwSignal<BTreeSet<Id>>,
    pub chart: Memo<Option<Chart>>,
    pub lines: Memo<Lines>,
    pub findings: Memo<Vec<Finding>>,
    pub route: RwSignal<Route>,
    /// The page under the panel.
    pub page: RwSignal<Page>,
    failed: RwSignal<bool>,
    connected: RwSignal<bool>,
    /// What has just been changed by somebody else.
    notice: RwSignal<Option<String>>,
}

impl State {
    fn new() -> Self {
        let project = RwSignal::new(None::<Arc<Project>>);
        let route = current_route();
        let page = route.page().unwrap_or(Page::Tree(None));
        let centre = RwSignal::new(match page {
            Page::Tree(centre) => centre,
            _ => None,
        });
        let unfolded = RwSignal::new(BTreeSet::new());
        let chart = Memo::new(move |_| {
            project.with(|p| {
                let p = p.as_deref()?;
                let chosen = centre.get().filter(|id| p.person(*id).is_some());
                unfolded.with(|unfolded| chart(p, chosen.or(p.root)?, unfolded))
            })
        });
        Self {
            project,
            changes: RwSignal::new(Vec::new()),
            centre,
            unfolded,
            chart,
            lines: Memo::new(move |_| chart.with(|c| Lines::new(c.as_ref()))),
            findings: Memo::new(move |_| {
                project.with(|p| p.as_deref().map(check).unwrap_or_default())
            }),
            route: RwSignal::new(route),
            page: RwSignal::new(page),
            failed: RwSignal::new(false),
            connected: RwSignal::new(true),
            notice: RwSignal::new(None),
        }
    }

    /// Runs `f` on the project, or gives the default while there is none.
    pub fn with<T: Default>(self, f: impl FnOnce(&Project) -> T) -> T {
        self.project
            .with(|p| p.as_deref().map(f).unwrap_or_default())
    }

    /// Fetches everything again. Views keep their position, because they compare what they show.
    pub fn reload(self, announce: bool) {
        spawn_local(async move {
            match api::project().await {
                Ok(project) => {
                    self.failed.set(false);
                    self.project.set(Some(Arc::new(project)));
                }
                Err(_) => self.failed.set(true),
            }
            if let Ok(changes) = api::changes().await {
                let newest = changes.first().filter(|c| {
                    let known = self
                        .changes
                        .with_untracked(|old| old.first().map_or(0, |o| o.number));
                    announce && c.number > known
                });
                if let Some(c) = newest {
                    let message = text::just_changed(&c.actor.name, &c.reason);
                    self.notice.set(Some(message.clone()));
                    set_timeout(
                        move || {
                            if self.notice.with_untracked(|n| n.as_ref() == Some(&message)) {
                                self.notice.set(None);
                            }
                        },
                        Duration::from_secs(8),
                    );
                }
                self.changes.set(changes);
            }
        });
    }

    pub fn close_panel(self) {
        go(&self.page.get_untracked().href());
    }
}

pub fn go(href: &str) {
    // Setting the hash of the page one is on cannot fail.
    let _ = window().location().set_hash(href);
}

fn current_route() -> Route {
    Route::parse(&window().location().hash().unwrap_or_default())
}

/// Whether a change was made without a person judging it, and nobody has looked at it since.
pub fn is_unreviewed(change: &ChangeEntry) -> bool {
    change.actor.kind != ActorKind::Human && change.reviewed_at.is_none()
}

pub fn unreviewed(changes: &[ChangeEntry]) -> usize {
    changes.iter().filter(|c| is_unreviewed(c)).count()
}

#[component]
pub fn App() -> impl IntoView {
    let state = State::new();
    provide_context(state);
    state.reload(false);
    api::listen(
        move |_| state.reload(true),
        move |connected| {
            // After a break, something may have been missed.
            if connected && !state.connected.get_untracked() {
                state.reload(true);
            }
            state.connected.set(connected);
        },
    );
    let _ = window_event_listener(ev::hashchange, move |_| {
        let route = current_route();
        if let Some(page) = route.page() {
            if let Page::Tree(centre) = page {
                state.centre.set(centre);
            }
            // The same page underneath stays as it is, with its place and what is open on it.
            if state.page.get_untracked() != page {
                state.page.set(page);
            }
        }
        state.route.set(route);
    });
    let _ = window_event_listener(ev::keydown, move |e| {
        let open = matches!(state.route.get_untracked(), Route::Panel(_));
        if e.key() == "Escape" && open && !e.default_prevented() {
            state.close_panel();
        }
    });
    Effect::new(move |_| {
        let title = state.with(|p| p.title.clone());
        document().set_title(if title.is_empty() { "Pramen" } else { &title });
    });

    // Another centre is the same chart, so it is not built again.
    let is_tree = Memo::new(move |_| matches!(state.page.get(), Page::Tree(_)));
    // A page starts at its top, except where a route leads to something on it.
    Effect::new(move |_| {
        state.page.track();
        if !matches!(state.route.get_untracked(), Route::Listed(_)) {
            window().scroll_to_with_x_and_y(0.0, 0.0);
        }
    });
    let loaded = Memo::new(move |_| state.project.with(Option::is_some));
    view! {
        <Show when=move || loaded.get() fallback=move || view! { <Opening state /> }>
            <Masthead state />
            <main class=move || if is_tree.get() { "is-tree" } else { "is-page" }>
                {move || if is_tree.get() {
                    view! { <Tree /> }.into_any()
                } else {
                    match state.page.get() {
                        Page::Story(id) => view! { <Story id /> }.into_any(),
                        Page::Stories => view! { <Stories /> }.into_any(),
                        Page::Activity => view! { <Activity /> }.into_any(),
                        _ => view! { <Questions /> }.into_any(),
                    }
                }}
            </main>
            <Panel />
        </Show>
        <div class="notice" role="status">
            {move || match (state.connected.get() || state.failed.get(), state.notice.get()) {
                (false, _) => Some(view! { <p>{text::OFFLINE}</p> }.into_any()),
                (true, Some(message)) => Some(view! {
                    <p><a href=Page::Activity.href()>{message}</a></p>
                }.into_any()),
                _ => None,
            }}
        </div>
    }
}

#[component]
fn Opening(state: State) -> impl IntoView {
    view! {
        <div class="opening">
            {move || if state.failed.get() {
                view! {
                    <p>{text::LOAD_FAILED}</p>
                    <button class="plain-button" on:click=move |_| state.reload(false)>{text::RETRY}</button>
                }.into_any()
            } else {
                view! { <p>{text::LOADING}</p> }.into_any()
            }}
        </div>
    }
}

#[component]
fn Masthead(state: State) -> impl IntoView {
    let open = Memo::new(move |_| {
        state.with(|p| {
            p.questions()
                .filter(|(_, q)| q.status == pramen_core::model::Status::Open)
                .count()
        })
    });
    let waiting = Memo::new(move |_| state.changes.with(|c| unreviewed(c)));
    let tab = move |to: fn(State) -> Page, label: &'static str, count: Option<Memo<usize>>| {
        let here = move || match (state.page.get(), to(state)) {
            (Page::Tree(_), Page::Tree(_)) | (Page::Story(_), Page::Stories) => true,
            (page, to) => page == to,
        };
        view! {
            <a href=move || to(state).href() aria-current=move || here().then_some("page")>
                {label}
                {move || count.map(|c| c.get()).filter(|n| *n > 0).map(|n| view! { <span class="count">{n}</span> })}
            </a>
        }
    };
    view! {
        <header class="masthead">
            <a class="title" href=Page::Tree(None).href()>{move || state.with(|p| p.title.clone())}</a>
            <nav aria-label=text::SECTIONS>
                {tab(|state| Page::Tree(state.centre.get()), text::TREE, None)}
                {tab(|_| Page::Stories, text::STORIES, None)}
                {tab(|_| Page::Questions, text::QUESTIONS, Some(open))}
                {tab(|_| Page::Activity, text::ACTIVITY, Some(waiting))}
            </nav>
            <Search />
        </header>
    }
}
