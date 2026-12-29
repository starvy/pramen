//! What a change did, in words: one entry per entity, with every field before and after. The same for what
//! an agent did and for what it would like to do.

use leptos::prelude::*;
use pramen_core::{
    Change, HistoricalDate, Id, Kind, Op, Project,
    change::{Suggestion, apply},
    model::{Certainty, ClaimKind, NameType, Outcome, Parentage, Quality, RecordKind, Sex, Status},
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{
    model::{self, Prose, Span, mention},
    record::prose,
    route::href,
    text, word,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Happened {
    New,
    Changed,
    Removed,
}

/// One entity and what happened to it.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub id: Id,
    pub what: Happened,
    pub title: String,
    /// Where to look at it, if it is still there.
    pub link: Option<Id>,
    pub fields: Vec<Field>,
}

/// Empty text where there was or is nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub label: &'static str,
    pub before: Prose,
    pub after: Prose,
}

pub fn tell(project: &Project, changes: &[Change]) -> Vec<Told> {
    changes.iter().map(|change| one(project, change)).collect()
}

fn one(project: &Project, change: &Change) -> Told {
    let id = change.id;
    let what = match (&change.before, &change.after) {
        (None, _) => Happened::New,
        (_, None) => Happened::Removed,
        _ => Happened::Changed,
    };
    let body = change.after.as_ref().or(change.before.as_ref());
    let link = mention(project, id);
    let title = link.as_ref().map(|l| l.label.clone());
    let fields = text::FIELDS
        .iter()
        // The title says these already.
        .filter(|field| what == Happened::Changed || !named_by(id.kind).contains(field))
        .filter_map(|field| {
            let of = |body: &Option<Value>| body.as_ref().and_then(|b| b.get(field)).cloned();
            let (before, after) = (of(&change.before), of(&change.after));
            if before == after {
                return None;
            }
            let (before, after) = match (before, after) {
                (Some(Value::String(a)), Some(Value::String(b))) if a.len().min(b.len()) > LONG => {
                    let (a, b) = differing(&a, &b);
                    (Some(Value::String(a)), Some(Value::String(b)))
                }
                both => both,
            };
            let show = |v: Option<Value>| v.map(|v| value(project, id.kind, field, &v));
            Some(Field {
                label: text::field(field),
                before: show(before).unwrap_or_default(),
                after: show(after).unwrap_or_default(),
            })
        })
        .collect();
    Told {
        id,
        what,
        title: title.unwrap_or_else(|| title_of(project, id, body)),
        link: link.map(|l| l.to),
        fields,
    }
}

const fn named_by(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Claim => &["person", "kind"],
        Kind::Person | Kind::Place => &["name"],
        Kind::Lookup => &["sought"],
        _ => &["title"],
    }
}

/// How to call something that is not in the project, from what it was.
fn title_of(project: &Project, id: Id, body: Option<&Value>) -> String {
    let word = |field: &str| Some(body?.get(field)?.as_str()?.to_owned());
    let title = match id.kind {
        Kind::Claim => word("person")
            .and_then(|person| Some(mention(project, person.parse().ok()?)?.label))
            .zip(body.and_then(|b| typed::<ClaimKind>(b.get("kind")?)))
            .map(|(name, kind)| text::claim_of(&name, kind)),
        kind => word(named_by(kind)[0]),
    };
    title.unwrap_or_else(|| text::removed(id))
}

fn typed<T: DeserializeOwned>(value: &Value) -> Option<T> {
    T::deserialize(value).ok()
}

/// A value the way the rest of the interface shows it.
fn value(project: &Project, kind: Kind, field: &str, v: &Value) -> Prose {
    let plain = |text: String| vec![Span::Text(text)];
    let word = match (field, kind) {
        ("certainty", _) => typed::<Certainty>(v).map(text::certainty),
        ("sex", _) => typed::<Sex>(v).map(text::sex),
        ("parentage", _) => typed::<Parentage>(v).map(text::parentage_option),
        ("name_type", _) => typed::<NameType>(v).map(text::name_type),
        ("quality", _) => typed::<Quality>(v).map(text::quality),
        ("outcome", _) => typed::<Outcome>(v).map(text::outcome),
        ("status", Kind::Question) => typed::<Status>(v).map(text::status),
        ("kind", Kind::Claim) => typed::<ClaimKind>(v).map(text::claim),
        ("kind", Kind::Record) => typed::<RecordKind>(v).map(text::record),
        ("living", _) => v.as_bool().map(|living| text::living(Some(living))),
        _ => None,
    };
    if let Some(word) = word {
        return plain(word.to_owned());
    }
    match v {
        Value::Array(items) => {
            let mut all = Prose::new();
            for item in items {
                if !all.is_empty() {
                    all.push(Span::Text(", ".to_owned()));
                }
                all.extend(value(project, kind, field, item));
            }
            all
        }
        Value::Object(fields) => {
            // A person on a picture, somebody a record names, a page of a source.
            let parts = [
                "name", "person", "role", "page", "label", "scan", "file", "text",
            ];
            let parts = parts.iter().filter_map(|part| fields.get(*part));
            let mut all = Prose::new();
            for part in parts {
                if !all.is_empty() {
                    all.push(Span::Text(" ".to_owned()));
                }
                all.extend(value(project, kind, "", part));
            }
            all
        }
        Value::String(s) if matches!(field, "date" | "sent" | "answered") => {
            let date = s.parse::<HistoricalDate>();
            plain(date.map_or_else(|_| s.clone(), text::date))
        }
        Value::String(s) => match s.parse::<Id>() {
            Ok(id) if mention(project, id).is_none() => plain(text::removed(id)),
            _ => model::prose(project, s),
        },
        other => plain(other.to_string()),
    }
}

/// Texts longer than this are cut down to where they differ.
const LONG: usize = 200;
/// Words around the difference.
const CONTEXT: usize = 8;

fn differing(before: &str, after: &str) -> (String, String) {
    let (a, b): (Vec<&str>, Vec<&str>) = (
        before.split_whitespace().collect(),
        after.split_whitespace().collect(),
    );
    let same =
        |pairs: &mut dyn Iterator<Item = (&&str, &&str)>| pairs.take_while(|(a, b)| a == b).count();
    let start = same(&mut a.iter().zip(&b));
    let end = same(&mut a[start..].iter().rev().zip(b[start..].iter().rev()));
    let cut = |words: &[&str]| {
        let (from, to) = (
            start.saturating_sub(CONTEXT),
            (words.len() - end + CONTEXT).min(words.len()),
        );
        let (open, close) = (
            if from > 0 { "… " } else { "" },
            if to < words.len() { " …" } else { "" },
        );
        format!("{open}{}{close}", words[from..to].join(" "))
    };
    (cut(&a), cut(&b))
}

/// What accepting a suggestion would do now; `None` if it does not fit the project any more.
pub fn suggested(project: &Project, suggestion: &Suggestion) -> Option<Vec<Told>> {
    // The person decides about the entry as it is now, not as it was for the agent.
    let ops: Vec<Op> = suggestion
        .ops
        .iter()
        .cloned()
        .map(|mut op| {
            if let Op::Update { rev, .. } | Op::Delete { rev, .. } | Op::Merge { rev, .. } = &mut op
            {
                *rev = None;
            }
            op
        })
        .collect();
    let mut last = u32::MAX / 2;
    let applied = apply(&mut project.clone(), &ops, |_| {
        last += 1;
        last
    });
    Some(tell(project, &applied.ok()?.changes))
}

/// One entity before and after.
pub fn entity(told: Told) -> impl IntoView {
    let mark = match told.what {
        Happened::New => word::new(),
        Happened::Changed => "",
        Happened::Removed => word::removed(),
    };
    let title = match told.link {
        Some(id) => view! { <a href=href(id)>{told.title}</a> }.into_any(),
        None => told.title.into_any(),
    };
    let changed = told.what == Happened::Changed;
    let side = move |field: Field| {
        let Field {
            label,
            before,
            after,
        } = field;
        let (was, is) = (!before.is_empty(), !after.is_empty());
        view! {
            <dt>{label}</dt>
            <dd>
                {was.then(|| view! { <del>{prose(before)}</del> })}
                {(was && is).then_some(" ")}
                {if is {
                    view! { <ins>{prose(after)}</ins> }.into_any()
                } else if changed {
                    view! { <span class="soft">{word::nothing()}</span> }.into_any()
                } else {
                    ().into_any()
                }}
            </dd>
        }
    };
    view! {
        <div class="entity" class:compared=changed>
            <p>{(!mark.is_empty()).then(|| view! { <span class="mark">{mark}</span>" " })}{title}</p>
            <dl>{told.fields.into_iter().map(side).collect_view()}</dl>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use pramen_core::{Actor, ActorKind, change::SuggestionState};
    use serde_json::json;

    use super::*;
    use crate::fixture::{id, project};

    fn words(prose: &Prose) -> String {
        prose
            .iter()
            .map(|span| match span {
                Span::Text(text) => text.as_str(),
                Span::Link(link) => link.label.as_str(),
            })
            .collect()
    }

    #[test]
    fn a_suggestion_reads_as_before_and_after() {
        let project = project();
        let suggestion = |ops: Value| Suggestion {
            number: 1,
            at: String::new(),
            actor: Actor {
                kind: ActorKind::Agent,
                name: "x".to_owned(),
            },
            reason: String::new(),
            ops: serde_json::from_value(ops).unwrap(),
            state: SuggestionState::Waiting,
        };
        let birth = project.best(id("P1"), ClaimKind::Birth).unwrap().0;
        let told = suggested(
            &project,
            &suggestion(json!([{"op": "update", "id": birth, "rev": 9, "set": {
                "date": "1801-05-03", "certainty": "probable", "house": null
            }}])),
        )
        .unwrap();
        assert_eq!(told[0].title, "Jan Novák: born");
        let fields: Vec<_> = told[0]
            .fields
            .iter()
            .map(|f| (f.label, words(&f.before), words(&f.after)))
            .collect();
        let row = |label, before: &str, after: &str| (label, before.to_owned(), after.to_owned());
        assert_eq!(
            fields,
            [
                row("Date", "2\u{a0}May\u{a0}1801", "3\u{a0}May\u{a0}1801"),
                row("House", "7", ""),
                row("How sure", "certain", "probable"),
            ]
        );
        let gone = suggestion(json!([{"op": "delete", "id": "C99"}]));
        assert_eq!(suggested(&project, &gone), None);
    }

    #[test]
    fn what_is_gone_still_has_a_name() {
        let told = tell(
            &project(),
            &[Change {
                id: id("C90"),
                before: Some(json!({"person": "P5", "kind": "parent", "other": "P77"})),
                after: None,
                merged_into: None,
            }],
        );
        assert_eq!(told[0].what, Happened::Removed);
        assert_eq!(told[0].title, "Anna Nováková: parent");
        assert_eq!(words(&told[0].fields[0].before), "removed person");
    }

    #[test]
    fn long_texts_are_cut_to_the_difference() {
        let words = |n: usize, word: &str| {
            let mut all: Vec<String> = (0..60).map(|n| format!("w{n}")).collect();
            all[n] = word.to_owned();
            all.join(" ")
        };
        let (before, after) = differing(&words(30, "old"), &words(30, "new"));
        assert!(
            before.starts_with("… w22 ") && before.ends_with(" w38 …"),
            "{before}"
        );
        assert!(before.contains(" old ") && after.contains(" new "));
        assert_eq!(
            differing("a b", "a b"),
            ("a b".to_owned(), "a b".to_owned())
        );
    }
}
