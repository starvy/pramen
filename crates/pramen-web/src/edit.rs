//! From what somebody filled in to the operations that store it. Pure, so it is tested without a browser.

use std::ops::Range;

use pramen_core::{
    Entity, HistoricalDate, Id, Kind, Op, Project,
    model::{Certainty, Claim, File, Parentage, Question, Record, Sex, Source, Status},
    name::fold,
    reading::compare,
};
use serde_json::{Map, Value, json};

/// An entity chosen by name, or a new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    Known(Id),
    New(String),
}

/// Why somebody believes what they enter.
#[derive(Debug, Clone, PartialEq)]
pub struct Basis {
    pub certainty: Certainty,
    pub records: Vec<Id>,
    pub note: String,
}

pub fn create(kind: Kind, handle: Option<&str>, data: Value) -> Op {
    let Value::Object(data) = data else {
        unreachable!("entities are objects");
    };
    Op::Create {
        kind,
        handle: handle.map(str::to_owned),
        data,
    }
}

/// Changes exactly the fields in which `after` differs, so that a change of somebody else to another one
/// survives.
pub fn update(id: Id, before: &Value, after: &Value) -> Option<Op> {
    let none = Map::new();
    let (before, after) = (
        before.as_object().unwrap_or(&none),
        after.as_object().unwrap_or(&none),
    );
    let mut set = Map::new();
    for field in before.keys().chain(after.keys()) {
        let new = after.get(field);
        if new != before.get(field) {
            set.insert(field.clone(), new.cloned().unwrap_or(Value::Null));
        }
    }
    (!set.is_empty()).then(|| Op::Update {
        id: id.to_string(),
        set,
        add: Map::new(),
        rev: None,
    })
}

pub fn delete(id: Id) -> Op {
    Op::Delete {
        id: id.to_string(),
        rev: None,
    }
}

/// Every entity that exists and is changed by `ops`.
pub fn touched(ops: &[Op]) -> Vec<Id> {
    ops.iter()
        .flat_map(|op| match op {
            Op::Create { .. } => vec![],
            Op::Update { id, .. } | Op::Delete { id, .. } => vec![id],
            Op::Merge { id, into, .. } => vec![id, into],
        })
        .filter_map(|id| id.parse().ok())
        .collect()
}

/// What stands for `pick` in an operation. Something new is created first, under `handle`.
fn reference(ops: &mut Vec<Op>, pick: &Pick, kind: Kind, handle: &str) -> Value {
    match pick {
        Pick::Known(id) => json!(id),
        Pick::New(name) => {
            ops.push(create(kind, Some(handle), json!({"name": name.trim()})));
            json!(handle)
        }
    }
}

/// Stores a claim, new or as it was `before`, with a place that may be new too.
pub fn claim(before: Option<(Id, &Claim)>, claim: Claim, place: Option<&Pick>) -> Vec<Op> {
    let mut ops = Vec::new();
    let mut after = Entity::Claim(Claim {
        place: None,
        ..claim
    })
    .to_json();
    if let Some(place) = place {
        after["place"] = reference(&mut ops, place, Kind::Place, "$place");
    }
    match before {
        None => ops.push(create(Kind::Claim, None, after)),
        Some((id, before)) => {
            let before = Entity::Claim(before.clone()).to_json();
            ops.extend(update(id, &before, &after));
        }
    }
    ops
}

/// A record as filled in.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    /// Its `source` says nothing; the one below does.
    pub record: Record,
    pub source: Pick,
    /// What is known of the source if it is new.
    pub about: Source,
}

/// Stores a record, new or as it was `before`, together with its source.
pub fn record(before: Option<(Id, &Record)>, written: &Written) -> Vec<Op> {
    let mut ops = Vec::new();
    let mut after = Entity::Record(written.record.clone()).to_json();
    after["source"] = match &written.source {
        Pick::Known(id) => json!(id),
        Pick::New(title) => {
            let source = Source {
                title: title.trim().to_owned(),
                ..written.about.clone()
            };
            let data = Entity::Source(source).to_json();
            ops.push(create(Kind::Source, Some("$source"), data));
            json!("$source")
        }
    };
    match before {
        None => ops.push(create(Kind::Record, Some("$record"), after)),
        Some((id, before)) => {
            let before = Entity::Record(before.clone()).to_json();
            ops.extend(update(id, &before, &after));
        }
    }
    ops
}

/// Lets a fact rest on the new record in the same batch, and be as sure as the record makes it.
pub fn prove(id: Id, claim: &Claim, certainty: Option<Certainty>) -> Op {
    let mut set = Map::new();
    if let Some(certainty) = certainty.filter(|c| *c != claim.certainty) {
        set.insert("certainty".to_owned(), json!(certainty));
    }
    // The form put this there itself, and it is no longer how we know.
    if claim.note.trim() == crate::text::FROM_MEMORY {
        set.insert("note".to_owned(), Value::Null);
    }
    let mut add = Map::new();
    add.insert("records".to_owned(), json!(["$record"]));
    Op::Update {
        id: id.to_string(),
        set,
        add,
        rev: None,
    }
}

/// Where the words of a text are, and how they are compared; the same words [`compare`] sees.
fn words(text: &str) -> Vec<(Range<usize>, String)> {
    let mut at = 0;
    text.split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|word| !word.is_empty())
        .filter_map(|word| {
            let start = at + text[at..].find(word)?;
            at = start + word.len();
            Some((start..at, fold(word)))
        })
        .collect()
}

/// The first of two readings after somebody looked again. For every place where they differ, in order,
/// `theirs` says whether the second one is right.
pub fn decided(first: &str, second: &str, theirs: &[bool]) -> String {
    let (a, b) = (words(first), words(second));
    let (mut i, mut j) = (0, 0);
    let (mut text, mut done) = (String::new(), 0);
    for (place, theirs) in compare(first, second).iter().zip(theirs) {
        while a.get(i).zip(b.get(j)).is_some_and(|(x, y)| x.1 == y.1) {
            (i, j) = (i + 1, j + 1);
        }
        let count = |side: &str| side.split_whitespace().count();
        let (here, there) = (count(&place.first), count(&place.second));
        let span = |words: &[(Range<usize>, String)]| {
            let (from, to) = (words.first()?, words.last()?);
            Some(from.0.start..to.0.end)
        };
        let mine = a.get(i..i + here).and_then(span);
        let other = b
            .get(j..j + there)
            .and_then(span)
            .map_or("", |at| &second[at]);
        if *theirs {
            let (at, new) = match (mine, a.get(i)) {
                // The space before a word goes with it.
                (Some(at), _) if other.is_empty() => {
                    (first[..at.start].trim_end().len()..at.end, String::new())
                }
                (Some(at), _) => (at, other.to_owned()),
                (None, Some((next, _))) => (next.start..next.start, format!("{other} ")),
                (None, None) => {
                    let end = a.last().map_or(first.len(), |(last, _)| last.end);
                    (end..end, format!(" {other}"))
                }
            };
            text.push_str(&first[done..at.start]);
            text.push_str(&new);
            done = at.end;
        }
        (i, j) = (i + here, j + there);
    }
    text.push_str(&first[done..]);
    text.trim().to_owned()
}

/// Settles the reading with this number in a record.
pub fn settle(id: Id, record: &Record, reading: usize, theirs: &[bool]) -> Option<Op> {
    let mut after = record.clone();
    let settled = after.readings.get_mut(reading)?;
    after.transcription = decided(&record.transcription, &settled.text, theirs);
    settled.settled = true;
    update(
        id,
        &Entity::Record(record.clone()).to_json(),
        &Entity::Record(after).to_json(),
    )
}

/// Changes a question, or asks it.
pub fn question(before: Option<(Id, &Question)>, after: Question) -> Option<Op> {
    let after = Entity::Question(after).to_json();
    match before {
        None => Some(create(Kind::Question, None, after)),
        Some((id, before)) => update(id, &Entity::Question(before.clone()).to_json(), &after),
    }
}

/// Gives a question up or opens it again. An answer stays, because it was somebody's work.
pub fn status(id: Id, before: &Question, status: Status) -> Option<Op> {
    let after = Question {
        status,
        ..before.clone()
    };
    question(Some((id, before)), after)
}

/// What happens when somebody who was entered by mistake is deleted.
#[derive(Debug, Clone, PartialEq)]
pub struct Removal {
    pub ops: Vec<Op>,
    /// Facts that are only about them.
    pub facts: usize,
    /// Relatives whose link to them goes.
    pub relatives: Vec<Id>,
    /// Records, pictures and questions that stay and no longer point to them.
    pub kept: usize,
}

/// Deletes a person with everything said about them. Records keep the name as it is written there. `Err`
/// has the stories that name the person: only their author can say how they read without them.
pub fn removal(project: &Project, id: Id) -> Result<Removal, Vec<Id>> {
    let (mut ops, mut stories) = (Vec::new(), Vec::new());
    let (mut facts, mut relatives, mut kept) = (0, Vec::new(), 0);
    for from in project.referrers(id) {
        let Some(before) = project.get(from) else {
            continue;
        };
        let mut after = before.clone();
        match &mut after {
            Entity::Claim(c) => {
                match c.other {
                    Some(other) => relatives.push(if other == id { c.person } else { other }),
                    None => facts += 1,
                }
                ops.push(delete(from));
                continue;
            }
            Entity::Record(r) => {
                let them = r.people.iter_mut().filter(|m| m.person == Some(id));
                them.for_each(|m| m.person = None);
            }
            Entity::File(f) => f.people.retain(|d| d.person != id),
            Entity::Question(q) => q.persons.retain(|p| *p != id),
            Entity::Story(s) => s.people.retain(|p| *p != id),
            _ => {}
        }
        if after.references().iter().any(|r| r.id == id) {
            stories.push(from);
        }
        kept += 1;
        ops.extend(update(from, &before.to_json(), &after.to_json()));
    }
    ops.push(delete(id));
    relatives.sort_unstable();
    relatives.dedup();
    if stories.is_empty() {
        Ok(Removal {
            ops,
            facts,
            relatives,
            kept,
        })
    } else {
        Err(stories)
    }
}

/// Oneself, both parents and all grandparents.
pub const FAMILY: usize = 7;

/// What somebody knows by heart about a relative.
#[derive(Debug, Clone, PartialEq)]
pub struct Known {
    pub name: String,
    pub born: Option<HistoricalDate>,
}

/// The first people of a project: oneself, father and mother, then the parents of each of them. `None` if
/// nobody is there or somebody hangs in the air, because the child between is missing.
pub fn family(known: &[Option<Known>]) -> Option<Vec<Op>> {
    let mut ops = Vec::new();
    let mut claims = Vec::new();
    let claim = |mut data: Value| {
        data["certainty"] = json!(Certainty::Probable);
        data["note"] = json!(crate::text::FROM_MEMORY);
        create(Kind::Claim, None, data)
    };
    for (n, one) in known.iter().enumerate() {
        let Some(Known { name, born }) = one else {
            continue;
        };
        let handle = format!("$p{n}");
        let sex = match n {
            0 => Sex::Unknown,
            n if n % 2 == 1 => Sex::Male,
            _ => Sex::Female,
        };
        ops.push(create(
            Kind::Person,
            Some(&handle),
            json!({"name": name, "sex": sex}),
        ));
        if let Some(born) = born {
            claims.push(claim(
                json!({"person": handle, "kind": "birth", "date": born}),
            ));
        }
        if n > 0 {
            let child = (n - 1) / 2;
            known[child].as_ref()?;
            claims.push(claim(
                json!({"person": format!("$p{child}"), "kind": "parent", "other": handle}),
            ));
        }
    }
    ops.extend(claims);
    (!ops.is_empty()).then_some(ops)
}

/// Stores what is said about a file, with a place that may be new.
pub fn file(id: Id, before: &File, after: File, place: Option<&Pick>) -> Vec<Op> {
    let mut ops = Vec::new();
    let mut after = Entity::File(File {
        place: None,
        ..after
    })
    .to_json();
    if let Some(place) = place {
        after["place"] = reference(&mut ops, place, Kind::Place, "$place");
    }
    ops.extend(update(id, &Entity::File(before.clone()).to_json(), &after));
    ops
}

/// What somebody is to the person they are added to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Father,
    Mother,
    Partner,
    Child,
    Sibling,
}

impl Role {
    pub const ALL: [Self; 5] = [
        Self::Father,
        Self::Mother,
        Self::Partner,
        Self::Child,
        Self::Sibling,
    ];

    pub const fn sex(self) -> Option<Sex> {
        match self {
            Self::Father => Some(Sex::Male),
            Self::Mother => Some(Sex::Female),
            _ => None,
        }
    }
}

/// A relative as filled in.
#[derive(Debug, Clone, PartialEq)]
pub struct Kin {
    pub who: Pick,
    pub sex: Sex,
    pub born: Option<HistoricalDate>,
    pub born_in: Option<Pick>,
    pub died: Option<HistoricalDate>,
    pub parentage: Parentage,
    /// Of a child: the other parent. Of a sibling: the parents they share.
    pub with: Vec<Id>,
    /// Of a partner: whether they were married, and when.
    pub married: bool,
    pub wedding: Option<HistoricalDate>,
    pub basis: Basis,
}

/// Adds a relative of `person`, with the links and the dates that were filled in.
pub fn relative(person: &Value, role: Role, kin: &Kin) -> Vec<Op> {
    let mut ops = Vec::new();
    let who = match &kin.who {
        Pick::Known(id) => json!(id),
        Pick::New(name) => {
            ops.push(create(
                Kind::Person,
                Some("$who"),
                json!({"name": name.trim(), "sex": kin.sex}),
            ));
            json!("$who")
        }
    };
    let add = |mut data: Value| {
        data["certainty"] = json!(kin.basis.certainty);
        data["records"] = json!(kin.basis.records);
        data["note"] = json!(kin.basis.note);
        create(Kind::Claim, None, data)
    };
    if let Pick::New(_) = kin.who {
        let place = kin
            .born_in
            .as_ref()
            .map(|place| reference(&mut ops, place, Kind::Place, "$place"));
        if kin.born.is_some() || place.is_some() {
            ops.push(add(
                json!({"person": who, "kind": "birth", "date": kin.born, "place": place}),
            ));
        }
        if let Some(died) = kin.died {
            ops.push(add(json!({"person": who, "kind": "death", "date": died})));
        }
    }
    let mut parent = |child: &Value, parent: &Value| {
        ops.push(add(json!({
            "person": child, "kind": "parent", "other": parent, "parentage": kin.parentage
        })));
    };
    match role {
        Role::Father | Role::Mother => parent(person, &who),
        Role::Child => {
            parent(&who, person);
            kin.with
                .iter()
                .for_each(|other| parent(&who, &json!(other)));
        }
        Role::Sibling => kin
            .with
            .iter()
            .for_each(|other| parent(&who, &json!(other))),
        Role::Partner if kin.married => ops.push(add(json!({
            "person": person, "kind": "marriage", "other": who, "date": kin.wedding
        }))),
        Role::Partner => ops.push(add(
            json!({"person": person, "kind": "partner", "other": who}),
        )),
    }
    ops
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use pramen_core::{change::apply, model::ClaimKind};

    use super::*;
    use crate::fixture::{id, project};

    fn run(project: &mut Project, first: u32, ops: &[Op]) {
        let mut used = BTreeMap::new();
        apply(project, ops, |kind| {
            let n = used.entry(kind).or_insert(first);
            *n += 1;
            *n
        })
        .unwrap();
    }

    fn memory() -> Basis {
        Basis {
            certainty: Certainty::Probable,
            records: Vec::new(),
            note: "From memory".to_owned(),
        }
    }

    fn kin(who: Pick) -> Kin {
        Kin {
            who,
            sex: Sex::Male,
            born: "1770".parse().ok(),
            born_in: Some(Pick::New("Kunov".to_owned())),
            died: None,
            parentage: Parentage::Birth,
            with: Vec::new(),
            married: true,
            wedding: None,
            basis: memory(),
        }
    }

    #[test]
    fn a_first_family_hangs_together() {
        let one = |name: &str| {
            Some(Known {
                name: name.to_owned(),
                born: "1931".parse().ok(),
            })
        };
        let mut project = Project::default();
        let known = [one("Jan"), None, one("Eva"), None, None, one("Josef"), None];
        run(&mut project, 0, &family(&known).unwrap());
        let parents = |n| project.birth_parents(Id::new(Kind::Person, n));
        assert_eq!(project.persons().count(), 3);
        assert_eq!(parents(1)[0].0, Id::new(Kind::Person, 2));
        assert_eq!(parents(2)[0].0, Id::new(Kind::Person, 3));
        assert_eq!(
            project.person(Id::new(Kind::Person, 3)).unwrap().sex,
            Sex::Male
        );

        assert_eq!(family(&[one("Jan"), None, None, one("Josef")]), None);
        assert_eq!(family(&[None, None]), None);
    }

    #[test]
    fn an_edit_sends_only_what_differs() {
        let project = project();
        let birth = project.best(id("P1"), ClaimKind::Birth).unwrap();
        let mut after = birth.1.clone();
        after.house = String::new();
        after.date = "1802".parse().ok();
        let place = after.place.map(Pick::Known);
        let ops = claim(Some(birth), after, place.as_ref());
        let expected =
            json!([{"op": "update", "id": birth.0, "set": {"date": "1802", "house": null}}]);
        assert_eq!(serde_json::to_value(&ops).unwrap(), expected);
        let same = claim(
            Some(birth),
            birth.1.clone(),
            birth.1.place.map(Pick::Known).as_ref(),
        );
        assert!(same.is_empty());
        assert_eq!(touched(&ops), [birth.0]);
    }

    #[test]
    fn a_record_comes_with_its_source_and_proves_facts() {
        let mut project = project();
        let link = project.birth_parents(id("P3"))[0].1;
        let before = Claim {
            note: crate::text::FROM_MEMORY.to_owned(),
            ..project.claim(link).unwrap().clone()
        };
        let mut record = project.record(id("R1")).unwrap().clone();
        record.title = "Baptism of Eva".to_owned();
        let written = Written {
            record,
            source: Pick::New(" Births of Kunov ".to_owned()),
            about: Source {
                call_number: "12-7".to_owned(),
                ..Source::default()
            },
        };
        let mut ops = super::record(None, &written);
        ops.push(prove(link, &before, Some(Certainty::Certain)));
        run(&mut project, 100, &ops);
        let source = project.source(id("S101")).unwrap();
        assert_eq!(
            (source.title.as_str(), source.call_number.as_str()),
            ("Births of Kunov", "12-7")
        );
        assert_eq!(project.record(id("R101")).unwrap().source, id("S101"));
        let proven = project.claim(link).unwrap();
        assert_eq!(
            (
                proven.certainty,
                proven.records.as_slice(),
                proven.note.as_str()
            ),
            (Certainty::Certain, [id("R101")].as_slice(), "")
        );

        // Another source is a change of the record alone.
        let before = project.record(id("R101")).unwrap().clone();
        let moved = Written {
            record: before.clone(),
            source: Pick::Known(id("S1")),
            about: Source::default(),
        };
        assert_eq!(
            serde_json::to_value(super::record(Some((id("R101"), &before)), &moved)).unwrap(),
            json!([{"op": "update", "id": "R101", "set": {"source": "S1"}}])
        );
    }

    #[test]
    fn a_reading_is_settled_place_by_place() {
        let first = "Joannes, filius Petri Nowak (?), molitoris de Lhota.";
        let second = "joannes filius legitimus Petri Novotny molitoris Lhota Kunov";
        assert_eq!(compare(first, second).len(), 4);
        let all = |theirs| decided(first, second, &[theirs; 4]);
        assert_eq!(all(false), first);
        assert_eq!(
            all(true),
            "Joannes, filius legitimus Petri Novotny (?), molitoris Lhota Kunov."
        );
        assert_eq!(
            decided(first, second, &[false, true, false, false]),
            "Joannes, filius Petri Novotny (?), molitoris de Lhota."
        );
        // The same word again and again, and nothing in common.
        assert_eq!(decided("a b a c a", "a b a d a", &[true]), "a b a d a");
        assert_eq!(decided("", "Petr", &[true]), "Petr");
        assert_eq!(decided("Jan", "", &[true]), "");

        let mut project = project();
        let texts = json!({"transcription": first, "readings": [{"by": "scout", "text": second}]});
        let Value::Object(set) = texts else { panic!() };
        let record = id("R1").to_string();
        let write = Op::Update {
            id: record,
            set,
            add: Map::new(),
            rev: None,
        };
        run(&mut project, 100, &[write]);
        let before = project.record(id("R1")).unwrap().clone();
        let op = settle(id("R1"), &before, 0, &[false, true, false, false]).unwrap();
        run(&mut project, 200, &[op]);
        let after = project.record(id("R1")).unwrap();
        assert!(after.transcription.contains("Novotny") && after.unsettled().is_empty());
        assert_eq!(after.readings[0].text, second);
        assert_eq!(settle(id("R1"), &before, 1, &[]), None);
    }

    #[test]
    fn a_question_is_asked_answered_and_opened_again() {
        let mut project = project();
        let asked = Question {
            title: "Who was the father of Eva?".to_owned(),
            persons: vec![id("P3")],
            supporting: vec![id("R1")],
            ..Question::default()
        };
        let mut change = |op: Option<Op>| {
            run(&mut project, 0, &[op.unwrap()]);
            project.question(id("Q1")).unwrap().clone()
        };
        let q = change(question(None, asked.clone()));
        assert_eq!(q, asked);
        let answered = Question {
            status: Status::Resolved,
            answer: "Václav, by the census.".to_owned(),
            ..q.clone()
        };
        let q = change(question(Some((id("Q1"), &q)), answered));
        let q = change(status(id("Q1"), &q, Status::Open));
        assert!(q.status == Status::Open && q.answer.starts_with("Václav"));
        assert_eq!(status(id("Q1"), &q, Status::Open), None);
    }

    #[test]
    fn deleting_somebody_takes_only_what_is_about_them() {
        let mut project = project();
        let ops: Vec<Op> = serde_json::from_value(json!([
            {"op": "update", "id": "R1", "set": {"people": [{"name": "Joannes", "person": "P1"}, {"name": "Petrus", "person": "P2"}]}},
            {"op": "create", "kind": "question", "data": {"title": "Where?", "persons": ["P1", "P2"]}},
            {"op": "create", "kind": "story", "data": {"title": "The mill", "text": "[Jan](P1) had a mill.", "people": ["P1"]}}
        ]))
        .unwrap();
        run(&mut project, 0, &ops);
        assert_eq!(removal(&project, id("P1")), Err(vec![id("T1")]));
        run(&mut project, 0, &[delete(id("T1"))]);

        let claims = project.claims().count();
        let gone = removal(&project, id("P1")).unwrap();
        assert_eq!((gone.facts, gone.kept), (2, 2));
        assert_eq!(gone.relatives, [id("P2"), id("P3"), id("P10"), id("P11")]);
        project.root = None;
        run(&mut project, 0, &gone.ops);
        assert!(project.person(id("P1")).is_none());
        assert_eq!(project.claims().count(), claims - 6);
        let people = &project.record(id("R1")).unwrap().people;
        assert_eq!(
            (people[0].name.as_str(), people[0].person),
            ("Joannes", None)
        );
        assert_eq!(people[1].person, Some(id("P2")));
        assert_eq!(project.question(id("Q1")).unwrap().persons, [id("P2")]);
    }

    #[test]
    fn relatives_come_with_their_links_and_dates() {
        let mut project = project();
        let old = json!(id("P4"));
        run(
            &mut project,
            100,
            &relative(
                &old,
                Role::Father,
                &kin(Pick::New("Karel Dvořák".to_owned())),
            ),
        );
        let karel = id("P101");
        assert_eq!(project.birth_parents(id("P4"))[0].0, karel);
        assert_eq!(project.lifespan(karel), "1770–?");
        // Somebody who is there already gets a link and nothing else.
        let before = project.claims().count();
        run(
            &mut project,
            200,
            &relative(&json!(karel), Role::Partner, &kin(Pick::Known(id("P8")))),
        );
        assert_eq!(project.claims().count(), before + 1);
        assert!(project.partners(karel).contains(&id("P8")));
    }

    #[test]
    fn siblings_share_the_chosen_parents() {
        let mut project = project();
        let kin = Kin {
            with: vec![id("P2"), id("P3")],
            ..kin(Pick::New("Vít Novák".to_owned()))
        };
        run(
            &mut project,
            100,
            &relative(&json!(id("P1")), Role::Sibling, &kin),
        );
        let parents: Vec<Id> = project
            .birth_parents(id("P101"))
            .iter()
            .map(|p| p.0)
            .collect();
        assert_eq!(parents, [id("P2"), id("P3")]);
    }
}
