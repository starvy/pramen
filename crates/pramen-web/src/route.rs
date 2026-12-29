//! Hash routes, so any static server can deliver the app: `#/`, `#/tree/P12`, `#/questions`, `#/P12`.

use pramen_core::{Id, Kind};

/// What fills the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Ancestors of somebody, or of the person the research starts from.
    Tree(Option<Id>),
    Stories,
    Story(Id),
    NewStory,
    Gallery,
    Sources,
    /// One source with all its records and scans; its panel says only the most important.
    Source(Id),
    Map,
    /// The tree that is open, on one sheet.
    Poster,
    Questions,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Page(Page),
    /// One entity, in the panel over the page that was open.
    Panel(Id),
    /// A question or letter, on the page that lists them.
    Listed(Id),
}

impl Route {
    pub fn parse(hash: &str) -> Self {
        let path = hash.trim_start_matches('#').trim_matches('/');
        match path {
            "stories" => return Self::Page(Page::Stories),
            "stories/new" => return Self::Page(Page::NewStory),
            "gallery" => return Self::Page(Page::Gallery),
            "sources" => return Self::Page(Page::Sources),
            "map" => return Self::Page(Page::Map),
            "poster" => return Self::Page(Page::Poster),
            "questions" => return Self::Page(Page::Questions),
            "history" => return Self::Page(Page::History),
            _ => {}
        }
        if let Some(centre) = path.strip_prefix("tree/") {
            let centre = centre.parse().ok();
            return Self::Page(Page::Tree(centre.filter(|id: &Id| id.kind == Kind::Person)));
        }
        let source = path.strip_prefix("sources/").and_then(|id| id.parse().ok());
        if let Some(source) = source.filter(|id: &Id| id.kind == Kind::Source) {
            return Self::Page(Page::Source(source));
        }
        path.parse()
            .map_or(Self::Page(Page::Tree(None)), |id: Id| match id.kind {
                Kind::Story => Self::Page(Page::Story(id)),
                Kind::Question | Kind::Request => Self::Listed(id),
                _ => Self::Panel(id),
            })
    }

    /// The page the route needs underneath; a panel opens over any.
    pub const fn page(self) -> Option<Page> {
        match self {
            Self::Page(page) => Some(page),
            Self::Listed(_) => Some(Page::Questions),
            Self::Panel(_) => None,
        }
    }
}

impl Page {
    pub fn href(self) -> String {
        match self {
            Self::Tree(None) => "#/".into(),
            Self::Tree(Some(id)) => format!("#/tree/{id}"),
            Self::Stories => "#/stories".into(),
            Self::Story(id) => href(id),
            Self::NewStory => "#/stories/new".into(),
            Self::Gallery => "#/gallery".into(),
            Self::Sources => "#/sources".into(),
            Self::Source(id) => format!("#/sources/{id}"),
            Self::Map => "#/map".into(),
            Self::Poster => "#/poster".into(),
            Self::Questions => "#/questions".into(),
            Self::History => "#/history".into(),
        }
    }
}

pub fn href(id: Id) -> String {
    format!("#/{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_parse_and_unknown_ones_show_the_tree() {
        let id = |s: &str| s.parse::<Id>().unwrap();
        for page in [
            Page::Tree(None),
            Page::Tree(Some(id("P7"))),
            Page::Stories,
            Page::NewStory,
            Page::Gallery,
            Page::Sources,
            Page::Source(id("S3")),
            Page::Map,
            Page::Poster,
            Page::Story(id("T2")),
            Page::Questions,
            Page::History,
        ] {
            assert_eq!(Route::parse(&page.href()), Route::Page(page));
        }
        assert_eq!(Route::parse("#/P12"), Route::Panel(id("P12")));
        assert_eq!(Route::parse("#/A3"), Route::Listed(id("A3")));
        for odd in ["", "#/nonsense", "#/tree/S1", "#/tree/", "#/sources/P1"] {
            assert_eq!(Route::parse(odd), Route::Page(Page::Tree(None)));
        }
    }
}
