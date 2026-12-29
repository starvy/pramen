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
mod dates;
mod diff;
mod edit;
mod editor;
#[cfg(test)]
mod fixture;
mod form;
mod gallery;
mod history;
mod icon;
mod layout;
mod markdown;
mod model;
mod panel;
mod pictures;
mod presence;
mod questions;
mod record;
mod research;
mod route;
mod scene;
mod search;
mod stories;
mod suggest;
mod text;
mod tree;
mod viewer;
mod welcome;
mod writing;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(app::App);
}
