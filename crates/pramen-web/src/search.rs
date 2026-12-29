//! Finding a person by any spelling of their name.

use leptos::{ev, html, prelude::*};
use web_sys::KeyboardEvent;

use crate::{
    app::{State, go},
    model::{self, Relative},
    record::PersonLink,
    route::href,
    text,
};

const SHOWN: usize = 12;

#[component]
pub fn Search() -> impl IntoView {
    let state = expect_context::<State>();
    let query = RwSignal::new(String::new());
    let open = RwSignal::new(false);
    let picked = RwSignal::new(0_usize);
    let input = NodeRef::<html::Input>::new();
    let index =
        Memo::new(move |_| state.with(|p| state.lines.with(|lines| model::index(p, lines))));
    let hits = Memo::new(move |_| {
        let search = |p: &_| {
            state.lines.with(|lines| {
                index.with(|index| query.with(|q| model::search(p, lines, index, q, SHOWN)))
            })
        };
        state.with(search)
    });

    // `/` jumps to the search from anywhere outside a text field.
    let _ = window_event_listener(ev::keydown, move |e| {
        let typing = document()
            .active_element()
            .is_some_and(|el| el.tag_name() == "INPUT");
        if e.key() == "/" && !typing {
            e.prevent_default();
            if let Some(input) = input.get_untracked() {
                let _ = input.focus();
            }
        }
    });

    let choose = move |person: &Relative| {
        go(&href(person.id));
        open.set(false);
        query.set(String::new());
    };
    let on_key = move |e: KeyboardEvent| {
        let shown = hits.with_untracked(|h| h.0.len());
        match e.key().as_str() {
            "ArrowDown" if shown > 0 => picked.update(|n| *n = (*n + 1) % shown),
            "ArrowUp" if shown > 0 => picked.update(|n| *n = (*n + shown - 1) % shown),
            "Enter" => hits
                .with_untracked(|h| h.0.get(picked.get_untracked()).map(choose))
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
                placeholder=text::SEARCH
                aria-label=text::SEARCH
                title=text::SEARCH_HINT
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
                            h.0.iter().cloned().enumerate().map(|(i, person)| view! {
                                <li class:picked=move || picked.get() == i on:click=move |_| { open.set(false); query.set(String::new()); }>
                                    <PersonLink person />
                                </li>
                            }).collect_view()
                        })}
                    </ul>
                    <p role="status">{move || match hits.with(|h| h.1) {
                        0 => text::NO_MATCH.to_owned(),
                        n if n > SHOWN => text::more(n - SHOWN),
                        n => text::people_found(n),
                    }}</p>
                </div>
            </Show>
        </div>
    }
}
