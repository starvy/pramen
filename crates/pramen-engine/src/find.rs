//! Search over a project in memory: names by sound, everything else by text.

use pramen_core::{
    Entity, HistoricalDate, Id, Kind, Project,
    model::ClaimKind,
    name::{fold, key},
};
use serde_json::Value;

/// Ids matching every word of the query, best first.
///
/// A four-digit number matches a person alive in that year. Other words match a name in any spelling, or
/// text without regard to case and accents.
pub fn find(project: &Project, query: &str, kind: Option<Kind>) -> Vec<Id> {
    let words: Vec<Word> = query.split_whitespace().map(Word::new).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(u32, Id)> = project
        .iter()
        .filter(|(id, _)| kind.is_none_or(|k| k == id.kind))
        .filter_map(|(id, entity)| {
            let text = Text::of(project, id, entity);
            let score: Option<u32> = words.iter().map(|w| w.score(&text)).sum();
            Some((score?, id))
        })
        .collect();
    hits.sort_by_key(|(score, id)| (std::cmp::Reverse(*score), *id));
    hits.into_iter().map(|(_, id)| id).collect()
}

struct Word {
    folded: String,
    key: String,
    year: Option<i32>,
}

impl Word {
    fn new(word: &str) -> Self {
        Self {
            folded: fold(word),
            key: key(word),
            year: word.parse().ok().filter(|_| word.len() == 4),
        }
    }

    fn score(&self, text: &Text) -> Option<u32> {
        if text.names.iter().any(|n| fold(n) == self.folded) {
            Some(4)
        } else if text
            .names
            .iter()
            .any(|n| !self.key.is_empty() && key(n) == self.key)
        {
            Some(3)
        } else if self.year.is_some_and(|y| {
            text.years
                .is_some_and(|(from, to)| (from..=to).contains(&y))
        }) {
            Some(2)
        } else if text.body.contains(&self.folded) {
            Some(1)
        } else {
            None
        }
    }
}

struct Text {
    /// Single words of a person's names.
    names: Vec<String>,
    years: Option<(i32, i32)>,
    body: String,
}

impl Text {
    fn of(project: &Project, id: Id, entity: &Entity) -> Self {
        let mut body = String::new();
        collect_strings(&entity.to_json(), &mut body);
        let (names, years) = match entity {
            Entity::Person(p) => {
                let claims = project.claims_about(id).into_iter();
                let other = claims.filter(|(_, c)| c.kind == ClaimKind::Name);
                let words = [&p.name, &p.given, &p.surname]
                    .into_iter()
                    .chain(&p.variants)
                    .chain(other.map(|(_, c)| &c.value))
                    .flat_map(|name| name.split_whitespace())
                    .map(str::to_owned)
                    .collect();
                let born = project.born(id).map(HistoricalDate::year);
                let died = project.died(id).map(HistoricalDate::year);
                (words, born.or(died).zip(died.or(born)))
            }
            _ => (Vec::new(), None),
        };
        Self { names, years, body }
    }
}

fn collect_strings(value: &Value, out: &mut String) {
    match value {
        Value::String(s) => {
            out.push_str(&fold(s));
            out.push('\n');
        }
        Value::Array(items) => items.iter().for_each(|v| collect_strings(v, out)),
        Value::Object(fields) => fields.values().for_each(|v| collect_strings(v, out)),
        _ => {}
    }
}
