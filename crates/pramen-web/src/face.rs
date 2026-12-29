//! A small portrait beside a name. Most people of the past left no picture, so the initials that stand in
//! for one have to look as if they belonged there.

use leptos::prelude::*;
use pramen_core::{Id, Project, model::File};

use crate::{app::State, chart::Line, model::person_name};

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

/// First letters of the first and the last name, without what stands in brackets or tells two of a name apart:
/// "the younger" is written small, as are "von" and "de".
pub fn initials(name: &str) -> String {
    let first_letters = || {
        name.split_whitespace()
            .filter_map(|word| word.chars().next())
    };
    let mut words: Vec<char> = first_letters().filter(|c| c.is_uppercase()).collect();
    if words.is_empty() {
        // Scripts without capitals, and names somebody typed small.
        words = first_letters().filter(|c| c.is_alphabetic()).collect();
    }
    match words.as_slice() {
        [] => "?".to_owned(),
        [only] => only.to_uppercase().collect(),
        [first, .., last] => first.to_uppercase().chain(last.to_uppercase()).collect(),
    }
}

/// Decoration: the name always stands beside it. Its size is that of `.face` where it is used.
#[component]
pub fn Face(person: Id, line: Line, #[prop(default = 96)] side: u32) -> impl IntoView {
    let state = expect_context::<State>();
    let found = Memo::new(move |_| {
        state.with(|p| (portrait(p, person), initials(&person_name(p, person))))
    });
    view! {
        <span class=format!("face {}", line.class()) aria-hidden="true">
            {move || match found.get() {
                (Some(file), _) => view! {
                    <img src=format!("media/faces/{file}/{person}?side={side}") alt="" loading="lazy" draggable="false" />
                }
                .into_any(),
                (None, initials) => initials.into_any(),
            }}
        </span>
    }
}

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn initials_are_the_first_and_the_last() {
        assert_eq!(initials("Karel Novák"), "KN");
        assert_eq!(initials("Marie Anna Černá (mladší)"), "MČ");
        assert_eq!(initials("Karel Novák mladší"), "KN");
        assert_eq!(initials("karel novák"), "KN");
        assert_eq!(initials("eva"), "E");
        assert_eq!(initials("…"), "?");
    }
}
