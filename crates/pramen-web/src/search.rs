//! Finding a person by any spelling of their name, and everything else by what is written in it.

use leptos::{ev, html, prelude::*};
use pramen_core::Id;
use web_sys::KeyboardEvent;

use crate::{
    app::{State, go},
    model::{self, Entry, Findable, Link, Relative},
    record::PersonLink,
    route::href,
    text, word,
};

/// How many people, and how many other entries.
const SHOWN: (usize, usize) = (8, 8);

#[derive(Debug, Clone, Default, PartialEq)]
struct Hits {
    people: Vec<Relative>,
    all_people: usize,
    entries: Vec<Link>,
    all_entries: usize,
}

impl Hits {
    fn of(state: State, index: Memo<Vec<Findable>>, entries: Memo<Vec<Entry>>, q: &str) -> Self {
        if q.trim().is_empty() {
            return Self::default();
        }
        state.with(|p| {
            let (people, all_people) = state
                .lines
                .with(|lines| index.with(|index| model::search(p, lines, index, q, SHOWN.0)));
            let (entries, all_entries) =
                entries.with(|entries| model::search_entries(p, entries, q, SHOWN.1));
            Self {
                people,
                all_people,
                entries,
                all_entries,
            }
        })
    }

    fn len(&self) -> usize {
        self.people.len() + self.entries.len()
    }

    /// Where the `n`th leads, counted from the top of the list.
    fn get(&self, n: usize) -> Option<Id> {
        let entry = || Some(self.entries.get(n - self.people.len())?.to);
        self.people.get(n).map(|p| p.id).or_else(entry)
    }
}

#[component]
pub fn Search() -> impl IntoView {
    let state = expect_context::<State>();
    let query = RwSignal::new(String::new());
    let open = RwSignal::new(false);
    let picked = RwSignal::new(0_usize);
    let input = NodeRef::<html::Input>::new();
    let index =
        Memo::new(move |_| state.with(|p| state.lines.with(|lines| model::index(p, lines))));
    let entries = Memo::new(move |_| state.with(model::entries));
    let hits = Memo::new(move |_| query.with(|q| Hits::of(state, index, entries, q)));

    // `/` jumps to the search from anywhere outside a text field.
    let _ = window_event_listener(ev::keydown, move |e| {
        let typing = document()
            .active_element()
            .is_some_and(|el| matches!(&*el.tag_name(), "INPUT" | "TEXTAREA" | "SELECT"));
        if e.key() == "/" && !typing {
            e.prevent_default();
            if let Some(input) = input.get_untracked() {
                let _ = input.focus();
            }
        }
    });

    let close = move || {
        open.set(false);
        query.set(String::new());
    };
    let choose = move |id| {
        go(&href(id));
        close();
    };
    let on_key = move |e: KeyboardEvent| {
        let shown = hits.with_untracked(Hits::len);
        match e.key().as_str() {
            "ArrowDown" if shown > 0 => picked.update(|n| *n = (*n + 1) % shown),
            "ArrowUp" if shown > 0 => picked.update(|n| *n = (*n + shown - 1) % shown),
            "Enter" => hits
                .with_untracked(|h| h.get(picked.get_untracked()).map(choose))
                .unwrap_or_default(),
            "Escape" if open.get_untracked() => open.set(false),
            _ => return,
        }
        e.prevent_default();
    };

    view! {
        <div
            class="search"
            role="search"
            on:focusout=move |e| {
                use leptos::wasm_bindgen::JsCast;
                let inside = e.related_target().zip(e.current_target()).is_some_and(|(to, here)| {
                    here.unchecked_ref::<web_sys::Element>().contains(to.dyn_ref::<web_sys::Node>())
                });
                if !inside {
                    open.set(false);
                }
            }
        >
            <svg viewBox="0 0 20 20" aria-hidden="true"><circle cx="8.5" cy="8.5" r="5.5" /><path d="M13 13l4.5 4.5" /></svg>
            <input
                node_ref=input
                type="search"
                autocomplete="off"
                spellcheck="false"
                placeholder=word::search()
                aria-label=word::search()
                title=word::search_hint()
                aria-controls="found"
                aria-expanded=move || open.get().to_string()
                prop:value=query
                on:input=move |e| {
                    query.set(event_target_value(&e));
                    picked.set(0);
                    open.set(true);
                }
                on:focus=move |_| open.set(true)
                on:keydown=on_key
            />
            <Show when=move || open.get() && !query.with(|q| q.trim().is_empty())>
                <div class="found" id="found">
                    <ul>
                        {move || hits.with(|h| {
                            let people = h.people.iter().cloned().map(|person| view! { <PersonLink person /> }.into_any());
                            let entries = h.entries.iter().cloned().map(|Link { to, label }| view! {
                                <a class="entry" href=href(to)>
                                    <span>{label}</span>
                                    <span class="kind">{text::kind(to.kind)}</span>
                                </a>
                            }.into_any());
                            people.chain(entries).enumerate().map(|(i, hit)| view! {
                                <li class:picked=move || picked.get() == i on:click=move |_| close()>{hit}</li>
                            }).collect_view()
                        })}
                    </ul>
                    <p role="status">{move || hits.with(|h| text::found(h.len(), h.all_people + h.all_entries))}</p>
                </div>
            </Show>
        </div>
    }
}
