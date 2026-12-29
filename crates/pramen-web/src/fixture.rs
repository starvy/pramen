//! An invented family for the tests of the other modules.

use std::collections::BTreeMap;

use pramen_core::{Id, Op, Project, change::apply};
use serde_json::{Value, json};

pub fn id(s: &str) -> Id {
    s.parse().unwrap()
}

/// P1 Jan, his parents P2 Petr and P3 Eva, her possible father P4 Václav, his sister P5 Anna with husband P6
/// and son P9, his half-brother P7 by P8 Dorota, his wife P10 and the adopted P11.
pub fn project() -> Project {
    let person = |handle: &str, name: &str, sex: &str| json!({"op": "create", "kind": "person", "ref": handle, "data": {"name": name, "sex": sex}});
    let parent = |child: &str, parent: &str| json!({"op": "create", "kind": "claim", "data": {"person": child, "kind": "parent", "other": parent, "certainty": "certain", "records": ["$r"]}});
    let ops = json!([
        {"op": "create", "kind": "source", "ref": "$s", "data": {"title": "Births"}},
        {"op": "create", "kind": "place", "ref": "$g", "data": {"name": "Lhota"}},
        {"op": "create", "kind": "record", "ref": "$r", "data": {"source": "$s", "kind": "birth", "title": "Baptism of Jan"}},
        person("$jan", "Jan Novák", "male"),
        person("$petr", "Petr Novák", "male"),
        person("$eva", "Eva Dvořáková", "female"),
        person("$old", "Václav Dvořák", "male"),
        person("$anna", "Anna Nováková", "female"),
        person("$josef", "Josef Malý", "male"),
        person("$matej", "Matěj Novák", "male"),
        person("$dorota", "Dorota Černá", "female"),
        person("$karel", "Karel Malý", "male"),
        person("$marie", "Marie Bílá", "female"),
        person("$tomas", "Tomáš Bílý", "male"),
        parent("$jan", "$petr"),
        parent("$jan", "$eva"),
        parent("$anna", "$petr"),
        parent("$anna", "$eva"),
        parent("$matej", "$petr"),
        parent("$matej", "$dorota"),
        parent("$karel", "$anna"),
        parent("$karel", "$josef"),
        {"op": "create", "kind": "claim", "data": {"person": "$eva", "kind": "parent", "other": "$old", "certainty": "possible", "note": "Same house."}},
        {"op": "create", "kind": "claim", "data": {"person": "$jan", "kind": "marriage", "other": "$marie", "certainty": "certain", "records": ["$r"]}},
        {"op": "create", "kind": "claim", "data": {"person": "$tomas", "kind": "parent", "other": "$jan", "parentage": "adoptive", "certainty": "certain", "records": ["$r"]}},
        {"op": "create", "kind": "claim", "data": {"person": "$jan", "kind": "birth", "date": "1801-05-02", "place": "$g", "house": "7", "certainty": "certain", "records": ["$r"]}},
        {"op": "create", "kind": "claim", "data": {"person": "$jan", "kind": "birth", "date": "1799", "certainty": "refuted", "records": ["$r"]}},
        {"op": "create", "kind": "claim", "data": {"person": "$anna", "kind": "name", "value": "Anna Malá", "name_type": "married", "certainty": "certain", "records": ["$r"]}}
    ]);
    let mut project = Project::default();
    change(&mut project, ops);
    project.root = Some(id("P1"));
    project
}

/// Applies a batch; new entities are numbered on from those that are there.
pub fn change(project: &mut Project, ops: Value) {
    let ops: Vec<Op> = serde_json::from_value(ops).unwrap();
    let mut used = BTreeMap::new();
    for (id, _) in project.iter() {
        let last = used.entry(id.kind).or_insert(0);
        *last = id.number.max(*last);
    }
    apply(project, &ops, |kind| {
        let n = used.entry(kind).or_insert(0);
        *n += 1;
        *n
    })
    .unwrap();
}
