//! Two readings of one entry in old handwriting, compared word by word.
//!
//! Where two readers who did not see each other's work agree, the reading is most likely right. Where they
//! differ, somebody has to look again, and only there.

use std::fmt;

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
pub fn compare(first: &str, second: &str) -> Vec<Difference> {
    let (a, b) = (words(first), words(second));
    // How many words the rest of both texts have in common, from every pair of positions.
    let width = b.len() + 1;
    let mut common = vec![0_u16; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            common[i * width + j] = if a[i].1 == b[j].1 {
                common[(i + 1) * width + j + 1] + 1
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }

    let mut found: Vec<Difference> = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut after = "";
    let mut open = false;
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i].1 == b[j].1 {
            after = a[i].0;
            (i, j, open) = (i + 1, j + 1, false);
            continue;
        }
        if !open {
            found.push(Difference {
                first: String::new(),
                second: String::new(),
                after: after.to_owned(),
            });
            open = true;
        }
        let Some(difference) = found.last_mut() else {
            break;
        };
        let from_first =
            j == b.len() || i < a.len() && common[(i + 1) * width + j] >= common[i * width + j + 1];
        let (side, word) = if from_first {
            i += 1;
            (&mut difference.first, a[i - 1].0)
        } else {
            j += 1;
            (&mut difference.second, b[j - 1].0)
        };
        if !side.is_empty() {
            side.push(' ');
        }
        side.push_str(word);
    }
    found
}

/// Words as written and as compared. Marks of doubt such as `(?)` and `[…]` are no words.
fn words(text: &str) -> Vec<(&str, String)> {
    text.split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|word| !word.is_empty())
        .map(|word| (word, fold(word)))
        .take(MOST_WORDS)
        .collect()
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
}
