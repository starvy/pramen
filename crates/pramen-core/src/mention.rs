//! People named in running text.
//!
//! Whoever is hidden must not turn up in a sentence, and languages decline names: *s Karlem Novákem* is
//! Karel Novák. Two different words of somebody's names close to each other count as a mention. This finds
//! too much rather than too little, and still not everything: a first name alone means nobody.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{Id, name::fold};

/// Words between two parts of a name: `Karel a Marie Novákovi`.
const REACH: usize = 3;

/// The names of some people, to be looked for in text.
#[derive(Debug, Default)]
pub struct Names {
    people: BTreeSet<Id>,
    /// Beginnings of words that belong to somebody's names, each with the word it stands for.
    stems: BTreeMap<String, Vec<(Id, String)>>,
}

impl Names {
    pub fn add<'a>(&mut self, id: Id, names: impl IntoIterator<Item = &'a str>) {
        self.people.insert(id);
        for word in names.into_iter().flat_map(words) {
            // `von`, `de la`: too common to mean anything.
            if word.chars().count() < 2 || word.len() <= 3 && word.chars().all(char::is_lowercase) {
                continue;
            }
            let [first, other @ ..] = &stems(&fold(word))[..] else {
                continue;
            };
            for stem in std::iter::once(first).chain(other) {
                let entries = self.stems.entry(stem.clone()).or_default();
                let entry = (id, first.clone());
                if !entries.contains(&entry) {
                    entries.push(entry);
                }
            }
        }
    }

    /// Everybody `text` names, in any case or by id.
    pub fn found_in(&self, text: &str) -> BTreeSet<Id> {
        let mut found = BTreeSet::new();
        if self.people.is_empty() {
            return found;
        }
        let mut before: VecDeque<Vec<&(Id, String)>> = VecDeque::new();
        for word in words(text) {
            found.extend(word.parse().ok().filter(|id| self.people.contains(id)));
            let hits = self.meanings(&fold(word));
            for (id, part) in &hits {
                if before.iter().flatten().any(|(i, p)| i == id && p != part) {
                    found.insert(*id);
                }
            }
            before.push_back(hits);
            if before.len() > REACH {
                before.pop_front();
            }
        }
        found
    }

    /// Words of `text` that may be a part of somebody's name, in any case. Most often they are not, so this
    /// is only good for asking somebody to look.
    pub fn parts_in<'t>(&self, text: &'t str) -> BTreeSet<&'t str> {
        words(text)
            .filter(|word| word.starts_with(char::is_uppercase))
            .filter(|word| !self.meanings(&fold(word)).is_empty())
            .collect()
    }

    fn meanings(&self, word: &str) -> Vec<&(Id, String)> {
        let ends = word.char_indices().map(|(at, c)| at + c.len_utf8());
        ends.filter_map(|end| {
            let ending = word[end..].chars().count();
            // `Eva` must not find every word that starts with `ev`.
            let longest = if end <= 3 { 3 } else { 5 };
            (ending <= longest).then(|| self.stems.get(&word[..end]))?
        })
        .flatten()
        .collect()
    }
}

pub(crate) fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

/// What stays of a folded name when it is declined, the most typical form first.
fn stems(word: &str) -> Vec<String> {
    let feminine = word
        .strip_suffix("ova")
        .or_else(|| word.strip_suffix("owa"));
    let plain = word.strip_suffix(['a', 'e', 'i', 'o', 'u', 'y']);
    let base = feminine
        .filter(|stem| stem.len() > 2)
        .or(plain.filter(|stem| stem.len() > 1))
        .unwrap_or(word);
    let mut stems = vec![base.to_owned()];
    // Karel -> Karla, Němec -> Němce
    let mut end = base.char_indices().rev();
    if let (Some((last, _)), Some((e, 'e'))) = (end.next(), end.next())
        && e > 1
    {
        stems.push(format!("{}{}", &base[..e], &base[last..]));
    }
    // Procházka -> Procházce
    if let Some(stem) = word.strip_suffix("ka").filter(|stem| stem.len() > 1) {
        stems.push(format!("{stem}c"));
    }
    stems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    fn names(people: &[&str], text: &str) -> usize {
        let mut names = Names::default();
        for (n, name) in (1..).zip(people) {
            names.add(Id::new(Kind::Person, n), [*name]);
        }
        names.found_in(text).len()
    }

    #[test]
    fn finds_declined_names_in_any_order() {
        for (name, text) in [
            ("Karel Novák", "Zapsal KAREL NOVÁK."),
            ("Karel Novák", "podle Karla Nováka z Lhoty"),
            ("Karel Novák", "Novák, Karel (1960)"),
            ("Karel Novák", "s Karlem a Marií Novákovými"),
            ("Anna Nováková", "Anně Novákové"),
            ("Marek Němec", "dům Marka Němce"),
            ("Eva Procházková", "Evou Procházkovou"),
            ("Jan Procházka", "Janu Procházkovi"),
            ("Božka Malá", "Božce Malé"),
            ("Karl von Stein", "Karl Stein's house"),
            ("Eva", "the child is P1"),
        ] {
            assert_eq!(names(&[name], text), 1, "{name} in {text}");
        }
    }

    #[test]
    fn leaves_others_alone() {
        for (name, text) in [
            (
                "Karel Novák",
                "Karel, son of the miller, and later one Petr Novák",
            ),
            ("Karel Novák", "Karolina Nováková"),
            ("Eva Malá", "events in Malá Lhota"),
            ("Karl von Stein", "Anna von Stein"),
            ("Eva", "Eva"),
        ] {
            assert_eq!(names(&[name], text), 0, "{name} in {text}");
        }
    }
}
