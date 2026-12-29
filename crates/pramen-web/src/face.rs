//! A small portrait beside a name. Most people of the past left no picture, and nothing pretends to be one.

use leptos::prelude::*;
use pramen_core::{Id, Project, model::File};

use crate::{app::State, chart::Line, class::class};

/// Pictures a browser can show. Anything else is a document.
fn is_picture(file: &File) -> bool {
    matches!(file.extension.as_str(), "jpg" | "jpeg" | "png" | "webp")
}

/// The photograph that shows best what somebody looked like: one on which their place is marked or on which
/// nobody else is.
pub fn portrait(project: &Project, person: Id) -> Option<Id> {
    let shows = |file: &File| {
        let there = file.people.iter().find(|d| d.person == person);
        there.is_some_and(|d| d.region.is_some() || file.people.len() == 1)
    };
    let mut files = project.files();
    files
        .find(|(_, file)| is_picture(file) && shows(file))
        .map(|(id, _)| id)
}

/// Decoration: the name always stands beside it. Its size is that of `.face` where it is used. Without a portrait
/// it is `blank`: a dot in the ink of the line where faces stand in a column, and nothing elsewhere.
#[component]
pub fn Face(person: Id, line: Line, #[prop(default = 96)] side: u32) -> impl IntoView {
    let state = expect_context::<State>();
    let file = Memo::new(move |_| state.with(|p| portrait(p, person)));
    view! {
        <span
            class=move || class("face", &[(line.class(), true), ("blank", file.get().is_none())])
            aria-hidden="true"
        >
            {move || file.get().map(|file| view! {
                <img src=format!("media/faces/{file}/{person}?side={side}") alt="" loading="lazy" draggable="false" />
            })}
        </span>
    }
}
