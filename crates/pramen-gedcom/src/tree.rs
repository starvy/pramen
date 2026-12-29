//! Lines of a GEDCOM file as a tree of structures.

use std::borrow::Cow;

use crate::{Fate, Report};

/// Levels are at most two digits, which also bounds every recursion over the tree.
const MAX_LEVEL: u8 = 99;

#[derive(Debug, Default)]
pub struct Node<'a> {
    pub line: usize,
    pub tag: &'a str,
    /// Id of a record, without the `@`.
    pub xref: &'a str,
    /// What a pointer points to, without the `@`.
    pub pointer: Option<&'a str>,
    value: Cow<'a, str>,
    pub children: Vec<Node<'a>>,
}

impl<'a> Node<'a> {
    pub fn text(&self) -> &str {
        self.value.trim()
    }

    pub fn child(&self, tag: &str) -> Option<&Node<'a>> {
        self.children.iter().find(|c| c.tag == tag)
    }

    /// Text of the first structure with this tag; empty if there is none.
    pub fn get(&self, tag: &str) -> &str {
        self.child(tag).map_or("", |c| c.text())
    }

    pub fn all<'n>(&'n self, tag: &'n str) -> impl Iterator<Item = &'n Node<'a>> {
        self.children.iter().filter(move |c| c.tag == tag)
    }
}

struct Line<'a> {
    level: u8,
    xref: &'a str,
    tag: &'a str,
    value: &'a str,
}

fn parse_line(line: &str) -> Option<Line<'_>> {
    let line = line.trim_start();
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let level = line[..digits].parse().ok().filter(|l| *l <= MAX_LEVEL)?;
    let mut rest = line[digits..].strip_prefix([' ', '\t'])?.trim_start();
    let mut xref = "";
    if let Some(after) = rest.strip_prefix('@') {
        let (id, tail) = after.split_once('@')?;
        xref = id.trim();
        rest = tail.trim_start();
    }
    let (tag, value) = rest.split_once([' ', '\t']).unwrap_or((rest, ""));
    let tag = tag.trim_end();
    let allowed = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_';
    let starts_well = tag.starts_with(|c: char| c.is_ascii_uppercase() || c == '_');
    (starts_well && tag.bytes().all(allowed)).then_some(Line {
        level,
        xref,
        tag,
        value,
    })
}

fn pointer(value: &str) -> Option<&str> {
    let inner = value.trim().strip_prefix('@')?.strip_suffix('@')?;
    let plain = !inner.is_empty() && !inner.contains('@') && !inner.starts_with('#');
    plain.then(|| inner.trim())
}

/// Reads leniently: a level may skip some, and a line that is none belongs to the text before it.
pub fn parse<'a>(text: &'a str, report: &mut Report) -> Vec<Node<'a>> {
    let mut roots = Vec::new();
    // The structures that are still open, each with the level it claimed.
    let mut open: Vec<(u8, Node<'a>)> = Vec::new();
    // Old Macintosh files end lines with a carriage return alone.
    let end = if text.contains('\n') { '\n' } else { '\r' };
    for (index, raw) in text.split(end).enumerate() {
        let raw = raw.trim_end_matches('\r');
        if raw.trim().is_empty() {
            continue;
        }
        let number = index + 1;
        let Some(line) = parse_line(raw) else {
            if let Some((_, last)) = open.last_mut() {
                let value = last.value.to_mut();
                value.push('\n');
                value.push_str(raw);
            }
            report.add(
                Fate::Changed,
                "line without level and tag",
                "joined to the text before it",
                line_no(number),
            );
            continue;
        };
        close(&mut open, &mut roots, line.level);
        if let ("CONC" | "CONT", Some((_, node))) = (line.tag, open.last_mut()) {
            let value = node.value.to_mut();
            if line.tag == "CONT" {
                value.push('\n');
            }
            value.push_str(&unescape(line.value));
            continue;
        }
        let expected = open.last().map_or(0, |(level, _)| level + 1);
        if line.level > expected {
            report.add(
                Fate::Changed,
                "level skipped",
                "attached to the structure before it",
                line_no(number),
            );
        }
        let pointer = pointer(line.value);
        let node = Node {
            line: number,
            tag: line.tag,
            xref: line.xref,
            pointer,
            value: unescape(line.value),
            children: Vec::new(),
        };
        open.push((line.level, node));
    }
    close(&mut open, &mut roots, 0);
    roots
}

pub fn line_no(line: usize) -> String {
    format!("line {line}")
}

fn unescape(value: &str) -> Cow<'_, str> {
    if value.contains("@@") {
        Cow::Owned(value.replace("@@", "@"))
    } else {
        Cow::Borrowed(value)
    }
}

/// Finishes every structure that cannot contain a line of this level.
fn close<'a>(open: &mut Vec<(u8, Node<'a>)>, roots: &mut Vec<Node<'a>>, level: u8) {
    while let Some((_, node)) = open.pop_if(|(open, _)| *open >= level) {
        match open.last_mut() {
            Some((_, parent)) => parent.children.push(node),
            None => roots.push(node),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_are_joined() {
        let text = "0 @N1@ NOTE One wo\n1 CONC rd,\n1 CONC  a space\n1 CONT next@@line\n1 CONT\n1 CONT end";
        let mut report = Report::default();
        let nodes = parse(text, &mut report);
        assert_eq!(nodes[0].text(), "One word, a space\nnext@line\n\nend");
        assert_eq!(nodes[0].xref, "N1");
        assert!(report.is_empty());
    }

    #[test]
    fn broken_files_are_read_as_far_as_possible() {
        let text = "0 @I1@ INDI\r\n  1 NOTE He wrote:\r\nDear brother,\r\n1850 was hard\r\n1 BIRT\r\n3 DATE 1850\r\n3 PLAC Lhota\r\n2 NOTE x\r\n1 FAMC @F1@\r";
        let mut report = Report::default();
        let nodes = parse(text, &mut report);
        let [note, birth, family] = &nodes[0].children[..] else {
            panic!("{nodes:?}");
        };
        assert_eq!(note.text(), "He wrote:\nDear brother,\n1850 was hard");
        assert_eq!(
            (birth.get("DATE"), birth.get("PLAC"), birth.get("NOTE")),
            ("1850", "Lhota", "x")
        );
        assert_eq!(family.pointer, Some("F1"));
        assert_eq!(family.line, 9);
        assert_eq!(report.count(), 4);
    }

    #[test]
    fn old_line_ends_and_calendar_escapes() {
        let nodes = parse(
            "0 HEAD\r1 DATE @#DJULIAN@ 1 JAN 1700\r1 EMAIL a@@b.cz",
            &mut Report::default(),
        );
        let date = &nodes[0].children[0];
        assert_eq!((date.pointer, date.text()), (None, "@#DJULIAN@ 1 JAN 1700"));
        assert_eq!(nodes[0].get("EMAIL"), "a@b.cz");
    }
}
