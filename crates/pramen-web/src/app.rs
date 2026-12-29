//! Shell: loads the snapshot, follows changes and decides which page and panel are open.

use std::{collections::BTreeSet, sync::Arc, time::Duration};

use leptos::{ev, prelude::*, task::spawn_local};
use pramen_core::{
    ActorKind, Finding, Id, Kind, Op, Project, change::Suggestion, check::check, model::Status,
};
use wasm_bindgen::JsCast;

use crate::{
    api::{self, ChangeEntry, Failure, Presence},
    atlas::Atlas,
    chart::{Chart, Detail, Lines, chart},
    edit,
    editor::{Open, What},
    gallery::Gallery,
    history::History,
    icon::{Icon, icon},
    journey::{Journey, Skip},
    language::{Choice, get, switch},
    model,
    panel::Panel,
    poster::PosterPage,
    presence::concerned,
    questions::{NEW_QUESTION, Questions},
    route::{Page, Route, href},
    search::Search,
    sources::{SourcePage, Sources},
    stories::{Stories, Story},
    text,
    tree::Tree,
    viewer::{Shown, Viewer},
    word,
    writing::{Draft, NEW_STORY, NewStory},
};

/// Where the browser remembers that somebody was editing.
const EDITING: &str = "pramen.editing";
/// And that they would rather see years in the tree.
const YEARS: &str = "pramen.years";
/// And that they do not want to look over the shoulder of agents.
const UNWATCHED: &str = "pramen.unwatched";

/// Ancestors in a tree that is still being entered.
const SMALL: usize = 15;

/// Shared by all views; every field is a cheap handle.
#[derive(Debug, Clone, Copy)]
pub struct State {
    pub project: RwSignal<Option<Arc<Project>>>,
    pub changes: RwSignal<Vec<ChangeEntry>>,
    /// Whose ancestors the tree shows; the person the research starts from if nobody was chosen.
    pub centre: RwSignal<Option<Id>>,
    /// People whose other relatives are listed under them in the tree.
    pub unfolded: RwSignal<BTreeSet<Id>>,
    /// Whether the tree shows where parents are missing; a small tree does so unless told otherwise.
    pub gaps: RwSignal<Option<bool>>,
    /// Whether the tree shows years instead of exact dates.
    pub years: RwSignal<bool>,
    /// Whether the pages that agents read are put away.
    pub unwatched: RwSignal<bool>,
    pub chart: Memo<Option<Chart>>,
    pub lines: Memo<Lines>,
    pub findings: Memo<Vec<Finding>>,
    pub route: RwSignal<Route>,
    /// The page under the panel.
    pub page: RwSignal<Page>,
    /// What agents would like to change in what a person wrote.
    pub suggestions: RwSignal<Vec<Suggestion>>,
    pub agents: RwSignal<Vec<Presence>>,
    /// People the agents are working on.
    pub concerned: Memo<BTreeSet<Id>>,
    /// People who have just come into the tree, for as long as it takes to see it.
    pub arrived: RwSignal<BTreeSet<Id>>,
    /// Whether the ways to change something are in sight. Without them the app only shows the family.
    pub editing: RwSignal<bool>,
    pub open: RwSignal<Option<Open>>,
    /// The page or picture that is looked at closely.
    pub shown: RwSignal<Option<Shown>>,
    /// On the way from a fact to its page.
    pub journey: RwSignal<Option<Journey>>,
    /// Whether somebody would rather be there already.
    pub hurry: RwSignal<bool>,
    /// Whether the page they are on the way to has been fetched.
    pub fetched: RwSignal<bool>,
    /// Whether something was typed into the open form.
    pub typed: RwSignal<bool>,
    /// A story that is not saved yet.
    pub draft: RwSignal<Option<Draft>>,
    /// Why the project could not be read the last time.
    failed: RwSignal<Option<Failure>>,
    connected: RwSignal<bool>,
    notice: RwSignal<Option<Notice>>,
}

/// A line that says what has just happened, for a while.
#[derive(Debug, Clone, PartialEq)]
struct Notice {
    text: String,
    then: Then,
}

/// What can be done about it.
#[derive(Debug, Clone, PartialEq)]
enum Then {
    Nothing,
    /// Somebody else did it; the history says more.
    Look,
    /// Take back these change sets.
    Undo(Vec<u32>),
    /// Start from this person again.
    Root(Id),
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
        let gaps = RwSignal::new(None);
        let years = RwSignal::new(remembers(YEARS));
        let editing = RwSignal::new(remembers(EDITING));
        let agents = RwSignal::new(Vec::new());
        let concerned = Memo::new(move |_| {
            project.with(|p| {
                let p = p.as_deref();
                p.map(|p| agents.with(|agents| concerned(p, agents)))
                    .unwrap_or_default()
            })
        });
        let chart = Memo::new(move |_| {
            project.with(|p| {
                let p = p.as_deref()?;
                let chosen = centre.get().filter(|id| p.person(*id).is_some());
                let centre = chosen.or(p.root)?;
                let small = || p.ancestors(centre).len() < SMALL;
                let gaps = editing.get() && gaps.get().unwrap_or_else(small);
                let detail = Detail {
                    gaps,
                    years: years.get(),
                };
                unfolded.with(|unfolded| chart(p, centre, unfolded, detail))
            })
        });
        Self {
            project,
            changes: RwSignal::new(Vec::new()),
            centre,
            unfolded,
            gaps,
            years,
            unwatched: RwSignal::new(remembers(UNWATCHED)),
            chart,
            lines: Memo::new(move |_| chart.with(|c| Lines::new(c.as_ref()))),
            findings: Memo::new(move |_| {
                project.with(|p| p.as_deref().map(check).unwrap_or_default())
            }),
            route: RwSignal::new(route),
            page: RwSignal::new(page),
            suggestions: RwSignal::new(Vec::new()),
            agents,
            concerned,
            arrived: RwSignal::new(BTreeSet::new()),
            editing,
            open: RwSignal::new(None),
            shown: RwSignal::new(None),
            journey: RwSignal::new(None),
            hurry: RwSignal::new(false),
            fetched: RwSignal::new(false),
            typed: RwSignal::new(false),
            draft: RwSignal::new(None),
            failed: RwSignal::new(None),
            connected: RwSignal::new(true),
            notice: RwSignal::new(None),
        }
    }

    /// Runs `f` on the project, or gives the default while there is none.
    pub fn with<T: Default>(self, f: impl FnOnce(&Project) -> T) -> T {
        self.project
            .with(|p| p.as_deref().map(f).unwrap_or_default())
    }

    pub fn with_untracked<T: Default>(self, f: impl FnOnce(&Project) -> T) -> T {
        self.project
            .with_untracked(|p| p.as_deref().map(f).unwrap_or_default())
    }

    /// Whether buttons that open a form are out of sight: nobody edits, or a form is open already.
    pub fn is_closed(self) -> bool {
        !self.editing.get() || self.open.with(Option::is_some)
    }

    /// Shows or hides the ways to change something. Asks before anything typed is lost.
    pub fn switch_editing(self) {
        let on = !self.editing.get_untracked();
        if !on && self.open.get_untracked().is_some() {
            let lost = self.typed.get_untracked();
            if lost && !window().confirm_with_message(word::leave()).unwrap_or(true) {
                return;
            }
            self.close_form();
        }
        self.editing.set(on);
    }

    /// Opens a form on the panel of `on`.
    pub fn open_form(self, on: Id, what: What) {
        self.editing.set(true);
        self.typed.set(false);
        self.open.set(Some(Open { on, what }));
        if !shows(self.route.get_untracked(), on) {
            go(&address(on));
        }
    }

    /// The form that makes up the page itself.
    pub fn open_here(self, on: Id) {
        self.open.set(Some(Open {
            on,
            what: What::Entry,
        }));
    }

    pub fn close_form(self) {
        self.typed.set(false);
        if self.open.get_untracked().is_none() {
            return;
        }
        self.open.set(None);
        self.draft.set(None);
        // The focus was in the form; keep it near for the keyboard.
        request_animation_frame(|| {
            let panel = document().query_selector(".panel").ok().flatten();
            if let Some(panel) = panel.and_then(|p| p.dyn_into::<web_sys::HtmlElement>().ok()) {
                let _ = panel.focus();
            }
        });
        self.typed.set(false);
    }

    /// Fetches everything again. Views keep their position, because they compare what they show.
    pub fn reload(self, announce: bool) {
        spawn_local(async move {
            match api::project().await {
                Ok(project) => {
                    self.failed.set(None);
                    self.welcome(&project);
                    self.project.set(Some(Arc::new(project)));
                }
                Err(failure) => self.failed.set(Some(failure)),
            }
            if let Ok(changes) = api::changes().await {
                let newest = changes.first().filter(|c| {
                    let known = self
                        .changes
                        .with_untracked(|old| old.first().map_or(0, |o| o.number));
                    // People know what they have just done, and agents have a sign of their own.
                    announce && c.number > known && c.actor.kind == ActorKind::Import
                });
                if let Some(c) = newest {
                    let text = text::just_changed(&text::actor(&c.actor), &c.reason);
                    self.notify(text, Then::Look);
                }
                self.changes.set(changes);
            }
            if let Ok(suggestions) = api::suggestions().await {
                self.suggestions.set(suggestions);
            }
        });
    }

    /// Remembers who is new in `next`, so that the tree can let them grow in.
    fn welcome(self, next: &Project) {
        let new = self.with_untracked(|old| {
            let ids = next.persons().map(|(id, _)| id);
            ids.filter(|id| old.person(*id).is_none()).collect()
        });
        if self.project.with_untracked(Option::is_none) || BTreeSet::is_empty(&new) {
            return;
        }
        self.arrived.set(new);
        set_timeout(
            move || self.arrived.update_untracked(BTreeSet::clear),
            Duration::from_secs(3),
        );
    }

    fn notify(self, text: String, then: Then) {
        // Taking something back needs time to read, find and reach the button.
        let seconds = if matches!(then, Then::Undo(_) | Then::Root(_)) {
            20
        } else {
            8
        };
        let notice = Notice { text, then };
        self.notice.set(Some(notice.clone()));
        set_timeout(
            move || {
                if self.notice.with_untracked(|n| n.as_ref() == Some(&notice)) {
                    self.notice.set(None);
                }
            },
            Duration::from_secs(seconds),
        );
    }

    /// Says what was stored under `numbers` and offers to take it back.
    pub fn saved(self, text: String, numbers: Vec<u32>) {
        self.notify(text, Then::Undo(numbers));
        self.after_write();
    }

    pub fn tell(self, text: String) {
        self.notify(text, Then::Nothing);
    }

    /// Stores `ops` without a form: one press, and a way to take it back.
    pub fn act(self, ops: Vec<Op>, reason: String) {
        let seen = edit::touched(&ops).into_iter();
        let seen = self.with_untracked(|p| seen.map(|id| (id, p.revision(id))).collect());
        spawn_local(async move {
            match api::apply(&ops, &reason, &seen).await {
                Ok(applied) => self.saved(reason, applied.number.into_iter().collect()),
                Err(failure) => self.tell(failure.to_string()),
            }
        });
    }

    /// The server announces every change; only without a connection do we have to ask.
    fn after_write(self) {
        if !self.connected.get_untracked() {
            self.reload(false);
        }
    }

    /// Takes back change sets, the newest first.
    pub fn undo(self, numbers: Vec<u32>) {
        spawn_local(async move {
            for number in numbers.into_iter().rev() {
                if let Err(failure) = api::undo(number).await {
                    let text = match failure {
                        Failure::Conflict { by, .. } => self.changes.with_untracked(|changes| {
                            let later = changes.iter().find(|c| c.number == by);
                            text::cannot_undo(later.map(|c| c.reason.as_str()))
                        }),
                        Failure::Refused(why) => {
                            let why = why.replace('`', "");
                            text::undo_refused(&self.with_untracked(|p| model::plain(p, &why)))
                        }
                        Failure::Offline | Failure::SignedOut => failure.to_string(),
                    };
                    self.notify(text, Then::Look);
                    return;
                }
            }
            self.tell(word::undone().to_owned());
            self.after_write();
        });
    }

    /// The tree starts with `person` from now on.
    pub fn start_from(self, person: Id) {
        let before = self.with_untracked(|p| p.root);
        spawn_local(async move {
            if let Err(failure) = api::set_root(person).await {
                return self.tell(failure.to_string());
            }
            let name = self.with_untracked(|p| model::person_name(p, person));
            let then = before.map_or(Then::Nothing, Then::Root);
            self.notify(text::start_here(&name), then);
            self.after_write();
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

/// Where a form for `on` stands. What is new has no address of its own yet.
fn address(on: Id) -> String {
    match on {
        NEW_STORY => Page::NewStory.href(),
        NEW_QUESTION => Page::Questions.href(),
        _ => href(on),
    }
}

/// Whether `on` is what `route` is about, so that a form for it can stand there.
fn shows(route: Route, on: Id) -> bool {
    if on == NEW_QUESTION {
        // Also while one of the questions there is the address.
        route.page() == Some(Page::Questions)
    } else {
        route == Route::parse(&address(on))
    }
}

pub fn current_route() -> Route {
    Route::parse(&window().location().hash().unwrap_or_default())
}

fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

fn remembers(what: &str) -> bool {
    let kept = storage().and_then(|s| s.get_item(what).ok().flatten());
    kept.is_some()
}

/// A browser that keeps nothing starts with the plain view each time.
fn remember(what: &str, on: bool) {
    let _ = storage().map(|s| {
        if on {
            s.set_item(what, "yes")
        } else {
            s.remove_item(what)
        }
    });
}

/// The name of the tab: what is open, then the family.
fn title(state: State) -> String {
    let page = match state.route.get() {
        Route::Panel(id)
        | Route::Listed(id)
        | Route::Page(Page::Story(id) | Page::Source(id) | Page::Tree(Some(id))) => {
            state.with(|p| model::mention(p, id)).map(|m| m.label)
        }
        Route::Page(Page::Stories | Page::NewStory) => Some(word::stories().to_owned()),
        Route::Page(Page::Map) => Some(word::map().to_owned()),
        Route::Page(Page::Poster) => Some(word::poster().to_owned()),
        Route::Page(Page::Gallery) => Some(word::gallery().to_owned()),
        Route::Page(Page::Sources) => Some(word::sources().to_owned()),
        Route::Page(Page::Questions) => Some(word::questions().to_owned()),
        Route::Page(Page::History) => Some(word::history().to_owned()),
        Route::Page(Page::Tree(None)) => None,
    };
    let family = match state.with(|p| p.title.clone()) {
        empty if empty.is_empty() => "Pramen".to_owned(),
        title => title,
    };
    page.map_or_else(|| family.clone(), |page| format!("{page} – {family}"))
}

/// Goes where the address says, unless somebody wants to keep what they typed.
fn follow(state: State) {
    let route = current_route();
    // A form belongs to the entry it was opened on.
    if let Some(open) = state.open.get_untracked()
        && !shows(route, open.on)
        // Somebody who writes a story may look things up in the panel beside it.
        && !(open.on.kind == Kind::Story && matches!(route, Route::Panel(_)))
    {
        // A story is kept as a draft; anything else would be lost.
        let lost = state.typed.get_untracked() && open.on.kind != Kind::Story;
        if lost && !window().confirm_with_message(word::leave()).unwrap_or(true) {
            return go(&address(open.on));
        }
        state.open.set(None);
        state.typed.set(false);
    }
    // The form of an empty project belongs to the page and is never open in the sense above.
    let page = state.page.get_untracked();
    let leaves = route.page().is_some_and(|next| next != page);
    if leaves && state.open.get_untracked().is_none() && state.typed.get_untracked() {
        if !window().confirm_with_message(word::leave()).unwrap_or(true) {
            return go(&page.href());
        }
        state.typed.set(false);
    }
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
}

#[component]
pub fn App(
    /// Those that the interface can speak.
    languages: Vec<Choice>,
) -> impl IntoView {
    let state = State::new();
    provide_context(state);
    state.reload(false);
    api::listen(
        move |_| state.reload(true),
        move |agents| state.agents.set(agents),
        move |connected| {
            // After a break, something may have been missed.
            if connected && !state.connected.get_untracked() {
                state.reload(true);
            }
            state.connected.set(connected);
            if !connected {
                state.agents.set(Vec::new());
                // Asking tells whether the server is gone or no longer lets this browser in.
                state.reload(false);
            }
        },
    );
    let _ = window_event_listener(ev::hashchange, move |_| follow(state));
    let _ = window_event_listener(ev::beforeunload, move |e| {
        if state.typed.get_untracked() {
            e.prevent_default();
        }
    });
    let _ = window_event_listener(ev::keydown, move |e| {
        if state.journey.with_untracked(Option::is_some) {
            if e.key() == "Escape" {
                state.journey.set(None);
            } else {
                state.hurry.set(true);
            }
            return;
        }
        let open = matches!(state.route.get_untracked(), Route::Panel(_));
        // Those close first, by themselves.
        let above = state.open.with_untracked(Option::is_some)
            || state.shown.with_untracked(Option::is_some);
        if e.key() == "Escape" && open && !above && !e.default_prevented() {
            state.close_panel();
        }
    });
    Effect::new(move |_| {
        document().set_title(&title(state));
    });
    Effect::new(move |_| remember(EDITING, state.editing.get()));
    Effect::new(move |_| remember(YEARS, state.years.get()));
    Effect::new(move |_| remember(UNWATCHED, state.unwatched.get()));

    // Another centre is the same chart, so it is not built again.
    // Both take the whole window.
    let is_tree = Memo::new(move |_| matches!(state.page.get(), Page::Tree(_)));
    let is_drawing = Memo::new(move |_| matches!(state.page.get(), Page::Tree(_) | Page::Map));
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
            <Masthead state languages=languages.clone() />
            <main class=move || if is_drawing.get() { "is-tree" } else { "is-page" }>
                {move || if is_tree.get() {
                    view! { <Tree /> }.into_any()
                } else {
                    match state.page.get() {
                        Page::Story(id) => view! { <Story id /> }.into_any(),
                        Page::Stories => view! { <Stories /> }.into_any(),
                        Page::NewStory => view! { <NewStory /> }.into_any(),
                        Page::Map => view! { <Atlas /> }.into_any(),
                        Page::Poster => view! { <PosterPage /> }.into_any(),
                        Page::Gallery => view! { <Gallery /> }.into_any(),
                        Page::Sources => view! { <Sources /> }.into_any(),
                        Page::Source(id) => view! { <SourcePage id /> }.into_any(),
                        Page::History => view! { <History /> }.into_any(),
                        _ => view! { <Questions /> }.into_any(),
                    }
                }}
            </main>
            <Panel />
            <Skip />
            <Viewer />
        </Show>
        <div class="notice" role="status">
            {move || match (state.failed.get(), state.connected.get(), state.notice.get()) {
                (Some(Failure::SignedOut), ..) => Some(view! { <p>{word::signed_out()}</p> }.into_any()),
                (None, false, _) => Some(view! { <p>{word::offline()}</p> }.into_any()),
                (_, _, Some(notice)) => Some(notice_view(state, notice)),
                (Some(_), ..) if loaded.get() => Some(view! { <p>{word::offline()}</p> }.into_any()),
                _ => None,
            }}
        </div>
    }
}

fn notice_view(state: State, notice: Notice) -> AnyView {
    let Notice { text, then } = notice;
    let undo = match then {
        Then::Nothing => return view! { <p>{text}</p> }.into_any(),
        Then::Look => {
            return view! { <p><a href=Page::History.href()>{text}</a></p> }.into_any();
        }
        undo => undo,
    };
    let take_back = move |_| {
        state.notice.set(None);
        match &undo {
            Then::Undo(numbers) => state.undo(numbers.clone()),
            Then::Root(root) => state.start_from(*root),
            Then::Nothing | Then::Look => {}
        }
    };
    view! { <p>{text}<button on:click=take_back>{word::undo()}</button></p> }.into_any()
}

#[component]
fn Opening(state: State) -> impl IntoView {
    view! {
        <div class="opening">
            {move || match state.failed.get() {
                None => view! { <p>{word::loading()}</p> }.into_any(),
                Some(failure) => view! {
                    <p>{if failure == Failure::SignedOut { word::not_signed_in() } else { word::load_failed() }}</p>
                    <button class="plain-button" on:click=move |_| state.reload(false)>{word::retry()}</button>
                }.into_any(),
            }}
        </div>
    }
}

#[component]
fn Masthead(state: State, languages: Vec<Choice>) -> impl IntoView {
    let tab = move |to: fn(State) -> Page, label: &'static str| {
        let here = move || match (state.page.get(), to(state)) {
            (Page::Tree(_), Page::Tree(_))
            | (Page::Story(_), Page::Stories)
            | (Page::Source(_), Page::Sources) => true,
            (page, to) => page == to,
        };
        view! {
            <a href=move || to(state).href() aria-current=move || here().then_some("page")>{label}</a>
        }
    };
    view! {
        <header class="masthead">
            <a class="title" href=Page::Tree(None).href()>{move || state.with(|p| p.title.clone())}</a>
            <nav aria-label=word::sections()>
                {tab(|state| Page::Tree(state.centre.get()), word::tree())}
                {tab(|_| Page::Map, word::map())}
                {tab(|_| Page::Stories, word::stories())}
                {tab(|_| Page::Gallery, word::gallery())}
                {tab(|_| Page::Sources, word::sources())}
            </nav>
            <Search />
            <Research state languages />
            <button
                class="edit-switch"
                role="switch"
                aria-checked=move || state.editing.get().to_string()
                on:click=move |_| state.switch_editing()
            >
                {icon(Icon::Pencil)}
                <span>{word::edit()}</span>
            </button>
        </header>
    }
}

/// The way to what is behind the family: open questions, and who changed what. Apart from what one shows
/// to others.
#[component]
fn Research(state: State, languages: Vec<Choice>) -> impl IntoView {
    let open = RwSignal::new(false);
    let questions = Memo::new(move |_| {
        state.with(|p| {
            let open = |q: &pramen_core::model::Question| q.status == Status::Open;
            p.questions().filter(|(_, q)| open(q)).count()
        })
    });
    let suggestions = Memo::new(move |_| state.suggestions.with(Vec::len));
    let here = move || matches!(state.page.get(), Page::Questions | Page::History);
    let entry = move |to: Page,
                      label: &'static str,
                      count: Memo<usize>,
                      what: fn(usize) -> String| {
        view! {
            <li>
                <a
                    href=to.href()
                    aria-current=move || (state.page.get() == to).then_some("page")
                    on:click=move |_| open.set(false)
                >
                    {label}
                    {move || Some(count.get()).filter(|n| *n > 0).map(|n| view! { <small>{what(n)}</small> })}
                </a>
            </li>
        }
    };
    let root = NodeRef::<leptos::html::Div>::new();
    // A click elsewhere takes the focus away, and so does the keyboard.
    let on_blur = move |e: ev::FocusEvent| {
        let next = e
            .related_target()
            .and_then(|t| t.dyn_into::<web_sys::Node>().ok());
        if !root
            .get_untracked()
            .is_some_and(|root| root.contains(next.as_ref()))
        {
            open.set(false);
        }
    };
    let on_key = move |e: ev::KeyboardEvent| {
        if e.key() == "Escape" && open.get_untracked() {
            e.prevent_default();
            open.set(false);
        }
    };
    view! {
        <div class="menu" node_ref=root on:focusout=on_blur on:keydown=on_key>
            <button
                class:here=here
                aria-expanded=move || open.get().to_string()
                on:click=move |_| open.update(|open| *open = !*open)
            >
                {word::research()}
                {icon(Icon::Down)}
                {move || (suggestions.get() > 0).then(|| view! { <span class="dot" title=text::suggestions(suggestions.get())></span> })}
            </button>
            <ul hidden=move || !open.get()>
                {entry(Page::Questions, word::questions(), questions, text::open_questions)}
                {entry(Page::History, word::history(), suggestions, text::suggestions)}
                <li class="languages">{languages.into_iter().map(|(code, name)| {
                    let current = code == get("code");
                    let to = code.clone();
                    view! {
                        <button lang=code aria-pressed=current.to_string() on:click=move |_| if !current { switch(&to) }>{name}</button>
                    }
                }).collect_view()}</li>
            </ul>
        </div>
    }
}
