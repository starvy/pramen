//! What a conversion could not carry over.

use std::{collections::BTreeMap, fmt::Write as _};

/// What became of something the other side has no place for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fate {
    /// It is gone.
    Lost,
    /// It is there, but says something a little different.
    Changed,
    /// It was kept as plain text in a note.
    Text,
}

impl Fate {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Lost => "left out",
            Self::Changed => "changed",
            Self::Text => "kept as text only",
        }
    }
}

/// Everything that did not fit, grouped by what it is and why.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    groups: BTreeMap<(Fate, String, String), Vec<String>>,
}

impl Report {
    /// `place` is a line of the file or an id.
    pub(crate) fn add(&mut self, fate: Fate, what: &str, why: &str, place: String) {
        self.groups
            .entry((fate, what.to_owned(), why.to_owned()))
            .or_default()
            .push(place);
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Number of things that did not fit.
    pub fn count(&self) -> usize {
        self.groups.values().map(Vec::len).sum()
    }

    /// `(what became of it, what it is, why, where)`, the losses first.
    pub fn groups(&self) -> impl Iterator<Item = (Fate, &str, &str, &[String])> {
        self.groups
            .iter()
            .map(|((fate, what, why), places)| (*fate, what.as_str(), why.as_str(), &places[..]))
    }

    /// One line per group. With a `limit`, at most so many groups of each fate and places of each group.
    pub fn text(&self, limit: Option<usize>) -> String {
        let limit = limit.unwrap_or(usize::MAX);
        let mut out = String::new();
        for fate in [Fate::Lost, Fate::Changed, Fate::Text] {
            let groups: Vec<_> = self.groups().filter(|g| g.0 == fate).collect();
            if groups.is_empty() {
                continue;
            }
            let _ = writeln!(out, "{}:", fate.as_str());
            for (_, what, why, places) in groups.iter().take(limit) {
                let _ = write!(out, "  {what}");
                if places.len() > 1 {
                    let _ = write!(out, " ×{}", places.len());
                }
                if !why.is_empty() {
                    let _ = write!(out, ": {why}");
                }
                let shown: Vec<&str> = places.iter().take(limit).map(String::as_str).collect();
                let _ = write!(out, " ({}", shown.join(", "));
                let more = if places.len() > limit { ", …" } else { "" };
                let _ = writeln!(out, "{more})");
            }
            if groups.len() > limit {
                let _ = writeln!(out, "  … {} more kinds", groups.len() - limit);
            }
        }
        out
    }
}
