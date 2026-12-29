//! Small drawings that stand beside words or, where everybody knows them, for them.

use leptos::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Pencil,
    Plus,
    Minus,
    Check,
    Cross,
    /// An agent.
    Spark,
    Person,
    Import,
    Down,
    Undo,
    /// Lines of writing.
    Text,
    Bin,
    Play,
    Pause,
    /// Everything there is.
    Whole,
    /// A line that ends in a spring.
    Source,
    /// A stream on a framed sheet.
    Poster,
}

impl Icon {
    const fn path(self) -> &'static str {
        match self {
            Self::Pencil => "M4 16l1-4 8.5-8.5 3 3L8 15z",
            Self::Plus => "M10 4v12M4 10h12",
            Self::Minus => "M4 10h12",
            Self::Check => "M4 10.5l4 4 8-9",
            Self::Cross => "M4 4l12 12M16 4L4 16",
            Self::Spark => "M10 2.5l1.8 5.7 5.7 1.8-5.7 1.8L10 17.5l-1.8-5.7L2.5 10l5.7-1.8z",
            Self::Person => {
                "M13.5 6.5a3.5 3.5 0 1 1-7 0a3.5 3.5 0 1 1 7 0M3.5 17.5c.6-4 3-6 6.5-6s5.9 2 6.5 6"
            }
            Self::Import => "M10 3v9M6 8.5l4 4 4-4M3.5 16.5h13",
            Self::Down => "M5 7.5l5 5 5-5",
            Self::Bin => "M4 6h12M8 6V3.5h4V6M5.5 6l.8 10.5h7.4L14.5 6M8.5 9v5M11.5 9v5",
            Self::Play => "M6 3.5l10 6.5-10 6.5z",
            Self::Pause => "M7 4v12M13 4v12",
            Self::Whole => "M3.5 7.5v-4h4M12.5 3.5h4v4M16.5 12.5v4h-4M7.5 16.5h-4v-4",
            Self::Text => "M3.5 5h13M3.5 10h13M3.5 15h8",
            Self::Source => {
                "M1.5 4c5 0 2.5 9 7 9M18.5 13a5 5 0 1 1-10 0a5 5 0 1 1 10 0M13.5 13h.01"
            }
            Self::Poster => "M2.5 4h15v12h-15zM5 7c5 0 4 3 9.5 3M5 13c5 0 4-3 9.5-3",
            Self::Undo => "M4 8h8.5a4 4 0 0 1 0 8H8M7.5 4.5L4 8l3.5 3.5",
        }
    }
}

/// Never read aloud: what it means stands beside it or in the label of its button.
pub fn icon(icon: Icon) -> impl IntoView {
    view! { <svg class="icon" viewBox="0 0 20 20" aria-hidden="true"><path d=icon.path() /></svg> }
}
