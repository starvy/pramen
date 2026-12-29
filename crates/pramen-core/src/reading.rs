//! Two readings of one entry in old handwriting, compared word by word.
//!
//! Where two readers who did not see each other's work agree, the reading is most likely right. Where they
//! differ, somebody has to look again, and only there.

use std::{fmt, ops::Range};

use serde::{Deserialize, Serialize};

use crate::{model::Record, name::fold};

/// Words of longer texts are not compared; nobody reads that much as one entry.
const MOST_WORDS: usize = 3000;

/// A place where two readings differ. Empty where one of them has nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    pub first: String,
    pub second: String,
    /// The word both have before it, to find the place.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub after: String,
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let shown = |text: &str| match text {
            "" => "nothing".to_owned(),
            text => format!("`{text}`"),
        };
        write!(f, "{} / {}", shown(&self.first), shown(&self.second))?;
        if !self.after.is_empty() {
            write!(f, " after `{}`", self.after)?;
        }
        Ok(())
    }
}

/// Where the readings differ in more than case, accents and punctuation.
///
/// Not compared are notes of a reader, which stand in brackets of their own such as `[Father]`. Letters that
/// somebody added to an abbreviation, as in `e[st]`, may be there or not, and a word broken at the end of
/// a line is one word.
pub fn compare(first: &str, second: &str) -> Vec<Difference> {
    let (a, b) = (words(first), words(second));
    let told = |words: &[Word]| {
        let words: Vec<String> = words.iter().map(ToString::to_string).collect();
        words.join(" ")
    };
    let places = places(&a, &b).into_iter();
    let differences = places.map(|(i, j)| Difference {
        after: i
            .start
            .checked_sub(1)
            .map(|before| a[before].text.clone())
            .unwrap_or_default(),
        first: told(&a[i]),
        second: told(&b[j]),
    });
    differences.collect()
}

/// The first of two readings after somebody looked again. For every place where they differ, in the order of
/// [`compare`], `theirs` says whether the second one is right.
pub fn decide(first: &str, second: &str, theirs: &[bool]) -> String {
    let (a, b) = (words(first), words(second));
    let span = |words: &[Word]| {
        let (from, to) = (words.first()?, words.last()?);
        Some(from.at.start..to.at.end)
    };
    let (mut text, mut done) = (String::new(), 0);
    let places = places(&a, &b).into_iter().zip(theirs);
    for ((i, j), _) in places.filter(|(_, theirs)| **theirs) {
        let new = span(&b[j]).map_or("", |at| &second[at]);
        let (at, new) = match (span(&a[i.clone()]), a.get(i.start)) {
            // The space before a word goes with it.
            (Some(at), _) if new.is_empty() => {
                (first[..at.start].trim_end().len()..at.end, String::new())
            }
            (Some(at), _) => (at, new.to_owned()),
            (None, Some(next)) => (next.at.start..next.at.start, format!("{new} ")),
            (None, None) => {
                let end = a.last().map_or(first.len(), |last| last.at.end);
                (end..end, format!(" {new}"))
            }
        };
        // A note between two words keeps its place, so a deletion may reach back to the one before.
        text.push_str(&first[done..at.start.max(done)]);
        text.push_str(&new);
        done = at.end;
    }
    text.push_str(&first[done..]);
    text.trim().to_owned()
}

/// The words of both texts that have no counterpart, as ranges that belong together.
fn places(a: &[Word], b: &[Word]) -> Vec<(Range<usize>, Range<usize>)> {
    // How many words the rest of both texts have in common, from every pair of positions.
    let width = b.len() + 1;
    let mut common = vec![0_u16; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            let without = common[(i + 1) * width + j].max(common[i * width + j + 1]);
            common[i * width + j] = if a[i].is(&b[j]) {
                without.max(common[(i + 1) * width + j + 1] + 1)
            } else {
                without
            };
        }
    }
    let mut found = Vec::new();
    let (mut i, mut j) = (0, 0);
    let (mut from_i, mut from_j) = (0, 0);
    loop {
        let same = i < a.len()
            && j < b.len()
            && a[i].is(&b[j])
            && common[i * width + j] == common[(i + 1) * width + j + 1] + 1;
        let end = i == a.len() && j == b.len();
        if (same || end) && (from_i, from_j) != (i, j) {
            found.push((from_i..i, from_j..j));
        }
        if end {
            return found;
        }
        if same {
            (i, j) = (i + 1, j + 1);
            (from_i, from_j) = (i, j);
        } else if j == b.len()
            || i < a.len() && common[(i + 1) * width + j] >= common[i * width + j + 1]
        {
            i += 1;
        } else {
            j += 1;
        }
    }
}

/// A word of a reading.
#[derive(Debug)]
struct Word {
    /// Where it is, without the marks around it.
    at: Range<usize>,
    /// As it is written there, in one piece.
    text: String,
    /// As it is compared, with the letters that a reader added.
    full: String,
    /// The same without them.
    short: String,
    doubted: bool,
}

impl Word {
    fn is(&self, other: &Self) -> bool {
        self.full == other.full || self.full == other.short || self.short == other.full
    }
}

impl fmt::Display for Word {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)?;
        f.write_str(if self.doubted { " (?)" } else { "" })
    }
}

/// Words that a reader has seen. Marks such as `(?)` and `[…]` are none, and neither are notes in brackets.
fn words(text: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    // The end of a line that breaks the last word.
    let mut broken = None;
    let mut at = 0;
    while words.len() < MOST_WORDS {
        at += text[at..].len() - text[at..].trim_start().len();
        let rest = &text[at..];
        if rest.is_empty() {
            break;
        }
        let end = |s: &str| s.find(char::is_whitespace).unwrap_or(s.len());
        let note = note(rest).filter(|_| !rest.starts_with("[?"));
        let piece = match note {
            Some(length) => &rest[..length + end(&rest[length..])],
            None => &rest[..end(rest)],
        };
        let start = at;
        at += piece.len();
        if note.is_some() {
            continue;
        }
        if piece.starts_with("(?") || piece.starts_with("[?") {
            if let Some(last) = words.last_mut() {
                last.doubted = true;
            }
            continue;
        }
        let (marked, doubted) = ["(?)", "[?]"]
            .iter()
            .find_map(|mark| piece.find(mark))
            .map_or((piece, false), |mark| (&piece[..mark], true));
        let bare = marked.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '[');
        let start = start + marked.len() - bare.len();
        let bare = bare.trim_end_matches(|c: char| !c.is_alphanumeric() && c != ']');
        if !bare.contains(char::is_alphanumeric) {
            continue;
        }
        let mut word = Word {
            at: start..start + bare.len(),
            text: bare.to_owned(),
            full: fold(&without_brackets(bare, true)),
            short: fold(&without_brackets(bare, false)),
            doubted,
        };
        let goes_on = broken.take().is_some_and(|line_end: usize| {
            text[line_end..start].contains('\n') && bare.starts_with(char::is_lowercase)
        });
        if let Some(begun) = words.last_mut().filter(|_| goes_on) {
            word.at.start = begun.at.start;
            word.text.insert_str(0, &begun.text);
            word.full.insert_str(0, &begun.full);
            word.short.insert_str(0, &begun.short);
            word.doubted |= begun.doubted;
            *begun = word;
        } else {
            words.push(word);
        }
        if piece.ends_with(['-', '=', '„', '¬', '⸗']) {
            broken = Some(at);
        }
    }
    words
}

/// The length of a note in brackets at the start of a text, if it stands alone.
fn note(text: &str) -> Option<usize> {
    let inside = text.strip_prefix('[')?;
    let end = inside.find([']', '['])?;
    let after = inside[end..].strip_prefix(']')?;
    (!after.starts_with(|c: char| c.is_alphanumeric() || c == '[')).then_some(end + 2)
}

/// A word with the letters somebody added in brackets, or without them.
fn without_brackets(word: &str, added: bool) -> String {
    let mut inside = false;
    let seen = word.chars().filter(|c| {
        match c {
            '[' => inside = true,
            ']' => inside = false,
            _ => return added || !inside,
        }
        false
    });
    seen.collect()
}

impl Record {
    /// Where a second reading differs from the transcription and nobody has looked again yet.
    pub fn unsettled(&self) -> Vec<Difference> {
        let open = self.readings.iter().filter(|reading| !reading.settled);
        open.flat_map(|reading| compare(&self.transcription, &reading.text))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(first: &str, second: &str) -> Vec<String> {
        let differences = compare(first, second);
        differences.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn only_what_matters_is_different() {
        assert!(
            told(
                "Joannes, pater Wáclaw NOWAK.",
                "joannes pater Waclaw Nowak (?)"
            )
            .is_empty()
        );
        assert_eq!(
            told(
                "Joannes, pater Wenceslaus Nowak ex Lhota",
                "Joannes pater Wenceslaus Nowatny, molitor, ex Lhota"
            ),
            ["`Nowak` / `Nowatny molitor` after `Wenceslaus`"]
        );
        assert_eq!(told("a b", "b"), ["`a` / nothing"]);
        assert_eq!(
            told("patrinus […] Dworzak", "patrinus Petrus Dworzak"),
            ["nothing / `Petrus` after `patrinus`"]
        );
        assert_eq!(told("", ""), [""; 0]);
    }

    #[test]
    fn what_a_reader_added_is_no_difference() {
        assert_eq!(
            told(
                "[1731] May 12.[?] Bapt. e[st] Joan[nes] [Father] P[ater]: Matth.",
                "12. Bapt: est Joannes P: Matth."
            ),
            ["`May` / nothing"]
        );
        assert_eq!(
            told("[House No.] 63(?), [Mother] Anna", "13 (?) Anna"),
            ["`63 (?)` / `13 (?)`"]
        );
        // Brackets do not make everything equal.
        assert_eq!(told("Now[ak]", "Nowotny"), ["`Now[ak]` / `Nowotny`"]);
        assert_eq!(told("[a [b] c", "b c"), ["`[a` / `b`"]);
    }

    #[test]
    fn a_word_broken_at_the_end_of_a_line_is_one() {
        assert!(told("Anna Magdalena, uxor", "Anna Magda=\nlena uxor").is_empty());
        // Neither a dash between words nor a new name.
        assert_eq!(
            told("Anna Maria", "Anna -\nMaria-\nBarbara"),
            ["nothing / `Barbara` after `Maria`"]
        );
    }

    #[test]
    fn a_reading_is_decided_place_by_place() {
        let first = "Joannes, filius Petri Nowak (?), molitoris de Lhota.";
        let second = "joannes filius legitimus Petri Novotny molitoris Lhota Kunov";
        assert_eq!(compare(first, second).len(), 4);
        let all = |theirs| decide(first, second, &[theirs; 4]);
        assert_eq!(all(false), first);
        assert_eq!(
            all(true),
            "Joannes, filius legitimus Petri Novotny (?), molitoris Lhota Kunov."
        );
        assert_eq!(
            decide(first, second, &[false, true, false, false]),
            "Joannes, filius Petri Novotny (?), molitoris de Lhota."
        );
        // The same word again and again, and nothing in common.
        assert_eq!(decide("a b a c a", "a b a d a", &[true]), "a b a d a");
        assert_eq!(decide("", "Petr", &[true]), "Petr");
        assert_eq!(decide("Jan", "", &[true]), "");
        // Notes stay where they are.
        assert_eq!(
            decide("[Father] Jan [Mother] Anna", "Jiri Anna", &[true]),
            "[Father] Jiri [Mother] Anna"
        );
    }
}
