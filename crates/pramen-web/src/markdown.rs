//! Stories as a tree of pieces: Markdown in which `[R12, S3]` is a citation and `[the miller](P4)` a link.
//!
//! HTML in a story is shown as the text it is and never becomes part of the page, because stories are also
//! written by agents that read letters and websites.

use pramen_core::{Id, Kind, cite::citations};
use pulldown_cmark::{BrokenLink, CowStr, Event, Options, Parser, Tag};

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Text(String),
    Break,
    Rule,
    Cite(Vec<Id>),
    /// `![caption](F3)`
    Picture(Id, String),
    Part(Shape, Vec<Piece>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Paragraph,
    Heading,
    Quote,
    List {
        ordered: bool,
    },
    Item,
    Strong,
    Emphasis,
    Code,
    Table,
    Row {
        head: bool,
    },
    Cell {
        head: bool,
    },
    /// Words that lead to an entity.
    About(Id),
    /// Words that lead to a website.
    Outside(String),
}

/// What an open Markdown element becomes when it ends.
enum Open {
    Part(Shape),
    Cite(Vec<Id>),
    Picture(Id),
    /// Nothing of its own; only what is inside.
    Plain,
}

const CITATION: &str = "cite:";

/// Ids of `R12, S3`; empty if there is anything else in it.
fn ids(list: &str) -> Vec<Id> {
    let cited = citations(&format!("[{list}]"));
    cited.into_iter().map(|(_, id)| id).collect()
}

/// Markdown allows no spaces in the target of a link unless it is in angle brackets.
fn bracket_lists(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("](") {
        let (before, after) = rest.split_at(at + 2);
        out.push_str(before);
        rest = after;
        if let Some(end) = rest.find(')')
            && rest[..end].contains(' ')
            && !ids(&rest[..end]).is_empty()
        {
            out.push('<');
            out.push_str(&rest[..end]);
            out.push('>');
            rest = &rest[end..];
        }
    }
    out.push_str(rest);
    out
}

pub fn parse(text: &str) -> Vec<Piece> {
    let text = bracket_lists(text);
    let cite = |link: BrokenLink| {
        let target = format!("{CITATION}{}", link.reference);
        (!ids(&link.reference).is_empty()).then(|| (CowStr::from(target), CowStr::from("")))
    };
    let events = Parser::new_with_broken_link_callback(&text, Options::ENABLE_TABLES, Some(cite));
    let mut open: Vec<(Open, Vec<Piece>)> = vec![(Open::Plain, Vec::new())];
    for event in events {
        let piece = match event {
            Event::Start(tag) => {
                let head = matches!(
                    open.last(),
                    Some((Open::Part(Shape::Row { head: true }), _))
                );
                open.push((opening(&tag, head), Vec::new()));
                continue;
            }
            Event::End(_) => {
                let Some((shape, inside)) = open.pop() else {
                    break;
                };
                match shape {
                    Open::Part(shape) => Piece::Part(shape, inside),
                    Open::Cite(ids) => Piece::Cite(ids),
                    Open::Picture(id) => Piece::Picture(id, plain(&inside)),
                    Open::Plain => {
                        if let Some((_, around)) = open.last_mut() {
                            around.extend(inside);
                        }
                        continue;
                    }
                }
            }
            Event::Code(code) => Piece::Part(Shape::Code, vec![Piece::Text(code.into_string())]),
            Event::SoftBreak => Piece::Text(" ".to_owned()),
            Event::HardBreak => Piece::Break,
            Event::Rule => Piece::Rule,
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => Piece::Text(t.into_string()),
            // Extensions that are not switched on.
            _ => continue,
        };
        if let Some((_, around)) = open.last_mut() {
            // The number of a citation stands right behind the word.
            if let (Piece::Cite(_), Some(Piece::Text(before))) = (&piece, around.last_mut()) {
                before.truncate(before.trim_end().len());
            }
            around.push(piece);
        }
    }
    open.into_iter().flat_map(|(_, pieces)| pieces).collect()
}

/// `head` tells whether the tag stands in the first row of a table.
fn opening(tag: &Tag, head: bool) -> Open {
    Open::Part(match tag {
        Tag::Paragraph | Tag::HtmlBlock => Shape::Paragraph,
        Tag::Heading { .. } => Shape::Heading,
        Tag::BlockQuote(_) => Shape::Quote,
        Tag::List(first) => Shape::List {
            ordered: first.is_some(),
        },
        Tag::Item => Shape::Item,
        Tag::Strong => Shape::Strong,
        Tag::Emphasis => Shape::Emphasis,
        Tag::CodeBlock(_) => Shape::Code,
        Tag::Table(_) => Shape::Table,
        Tag::TableHead => Shape::Row { head: true },
        Tag::TableRow => Shape::Row { head: false },
        Tag::TableCell => Shape::Cell { head },
        Tag::Link { dest_url, .. } => return link(dest_url),
        Tag::Image { dest_url, .. } => {
            return match ids(dest_url).first() {
                Some(id) if matches!(id.kind, Kind::File | Kind::Record) => Open::Picture(*id),
                _ => Open::Plain,
            };
        }
        _ => return Open::Plain,
    })
}

fn link(target: &str) -> Open {
    if let Some(list) = target.strip_prefix(CITATION) {
        return Open::Cite(ids(list));
    }
    match ids(target).first() {
        Some(id) => Open::Part(Shape::About(*id)),
        None if is_web(target) => Open::Part(Shape::Outside(target.to_owned())),
        None => Open::Plain,
    }
}

/// Links come from the data, so only web addresses are made clickable.
pub fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// The words alone, without headings.
pub fn plain(pieces: &[Piece]) -> String {
    pieces
        .iter()
        .map(|piece| match piece {
            Piece::Text(t) => t.clone(),
            Piece::Break => " ".to_owned(),
            Piece::Part(Shape::Paragraph | Shape::Item | Shape::Cell { .. }, inside) => {
                format!("{} ", plain(inside))
            }
            Piece::Rule | Piece::Cite(_) | Piece::Picture(..) | Piece::Part(Shape::Heading, _) => {
                String::new()
            }
            Piece::Part(_, inside) => plain(inside),
        })
        .collect()
}

/// Everything cited, each once, in the order of the text.
pub fn cited(pieces: &[Piece]) -> Vec<Id> {
    let mut found: Vec<Id> = Vec::new();
    for piece in pieces {
        let ids = match piece {
            Piece::Cite(ids) => ids.clone(),
            Piece::Part(_, inside) => cited(inside),
            _ => continue,
        };
        for id in ids {
            if !found.contains(&id) {
                found.push(id);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::id;

    #[test]
    fn finds_the_citations_the_core_finds() {
        let text =
            "Born [R12, S3], son of [the *miller*](P4). [sic] [P4?]\n\nHe [R12] [left](R2, R3).";
        let pieces = parse(text);
        assert_eq!(cited(&pieces), [id("R12"), id("S3")]);
        let shown = format!("{pieces:?}");
        for wanted in [
            "About(Id { kind: Person, number: 4 })",
            "About(Id { kind: Record, number: 2 })",
        ] {
            assert!(shown.contains(wanted), "{shown}");
        }
        assert_eq!(
            plain(&pieces).trim(),
            "Born, son of the miller. [sic] [P4?] He left."
        );
    }

    #[test]
    fn tables_have_a_head_and_citations() {
        let pieces = parse("|Year|Crop|\n|-|-|\n|1801|rye [R12]|");
        let [Piece::Part(Shape::Table, rows)] = &pieces[..] else {
            panic!("{pieces:?}");
        };
        let heads: Vec<bool> = rows
            .iter()
            .map(|row| {
                matches!(row, Piece::Part(Shape::Row { head: true }, cells)
                if cells.iter().all(|c| matches!(c, Piece::Part(Shape::Cell { head: true }, _))))
            })
            .collect();
        assert_eq!(heads, [true, false]);
        assert_eq!(cited(&pieces), [id("R12")]);
        assert_eq!(plain(&pieces).trim(), "Year Crop 1801 rye");
    }

    #[test]
    fn html_and_script_links_stay_harmless() {
        let pieces = parse(
            "a <img src=x onerror=alert(1)> [b](javascript:alert(1)) ![c](https://example.org/c.png)",
        );
        assert_eq!(plain(&pieces).trim(), "a <img src=x onerror=alert(1)> b c");
        assert!(!format!("{pieces:?}").contains("Outside"));
    }
}
