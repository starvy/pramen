//! From what somebody filled in to the operations that store it. Pure, so it is tested without a browser.

use pramen_core::{
    Entity, HistoricalDate, Id, Kind, Op,
    model::{Certainty, Claim, File, Parentage, Sex},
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

    use pramen_core::{Project, change::apply, model::ClaimKind};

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
