//! Web UI, compiled to WebAssembly.
//!
//! The browser loads one snapshot of the project and answers everything else itself with `pramen-core`,
//! the same code the engine uses. `layout`, `chart`, `model` and `markdown` are pure and tested natively;
//! the rest draws them.

mod api;
mod app;
mod atlas;
mod canvas;
mod chapters;
mod chart;
mod class;
mod dates;
mod diff;
mod edit;
mod editor;
mod face;
#[cfg(test)]
mod fixture;
mod flight;
mod form;
mod gallery;
mod history;
mod icon;
mod journey;
mod language;
mod layout;
mod markdown;
mod model;
mod panel;
mod pictures;
mod poster;
mod presence;
mod publication;
mod questions;
mod record;
mod research;
mod river;
mod route;
mod scene;
mod search;
mod sources;
mod stories;
mod suggest;
mod text;
mod tree;
mod viewer;
mod welcome;
mod word;
mod writing;

fn main() {
    console_error_panic_hook::set_once();
    wasm_bindgen_futures::spawn_local(async {
        // Without the server, the app opens too and says that it has no connection.
        let languages = language::choose(api::languages().await.unwrap_or_default());
        leptos::mount::mount_to_body(move || app::App(app::AppProps { languages }));
    });
}
