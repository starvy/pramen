//! Behaviour of a whole project, using an invented family.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use pramen_core::{
    Change, ChangeError, HistoricalDate, Id, Kind, Op, Project, Severity, Viewer,
    change::{apply, split},
    check::check,
    model::{Certainty, Claim, ClaimKind},
};
use serde_json::{Value, json};

#[derive(Default)]
struct Fixture {
    project: Project,
    used: BTreeMap<Kind, u32>,
    number: u32,
    by_person: bool,
}

impl Fixture {
    /// Three generations, two of them in registers.
    fn family() -> Self {
        let mut f = Self::default();
        f.apply(json!([
            {"op": "create", "kind": "source", "ref": "$book", "data": {"title": "Births 1700-1760"}},
            {"op": "create", "kind": "record", "ref": "$r", "data": {"source": "$book", "kind": "birth", "title": "Baptism of Karel"}},
            {"op": "create", "kind": "person", "ref": "$karel", "data": {"name": "Karel Novák", "sex": "male"}},
            {"op": "create", "kind": "person", "ref": "$petr", "data": {"name": "Petr Novák", "sex": "male"}},
            {"op": "create", "kind": "person", "ref": "$eva", "data": {"name": "Eva", "sex": "female"}},
            {"op": "create", "kind": "person", "ref": "$old", "data": {"name": "Matěj Novák", "sex": "male"}},
            {"op": "create", "kind": "claim", "data": {"person": "$karel", "kind": "birth", "date": "1740-03-01", "certainty": "certain", "records": ["$r"]}},
            {"op": "create", "kind": "claim", "data": {"person": "$karel", "kind": "parent", "other": "$petr", "certainty": "certain", "records": ["$r"]}},
            {"op": "create", "kind": "claim", "data": {"person": "$karel", "kind": "parent", "other": "$eva", "certainty": "certain", "records": ["$r"]}},
            {"op": "create", "kind": "claim", "data": {"person": "$petr", "kind": "parent", "other": "$old", "certainty": "possible", "note": "Same house."}}
        ]))
        .unwrap();
        f
    }

    fn apply(&mut self, ops: Value) -> Result<Vec<Change>, ChangeError> {
        let ops: Vec<Op> = serde_json::from_value(ops).unwrap();
        let applied = apply(&mut self.project, &ops, |kind| {
            let n = self.used.entry(kind).or_default();
            *n += 1;
            *n
        })?;
        self.number += 1;
        applied.settle(&mut self.project, self.number, self.by_person);
        Ok(applied.changes)
    }

    fn error(&mut self, ops: Value) -> String {
        self.apply(ops).unwrap_err().to_string()
    }
}

fn id(s: &str) -> Id {
    s.parse().unwrap()
}

#[test]
fn a_batch_may_refer_to_entities_it_creates() {
    let f = Fixture::family();
    let parents: Vec<Id> = f.project.parents(id("P1")).iter().map(|p| p.0).collect();
    assert_eq!(parents, [id("P2"), id("P3")]);
    assert_eq!(f.project.partners(id("P2")), [id("P3")].into());
    assert_eq!(
        f.project.ancestors(id("P1")),
        [(id("P2"), 1), (id("P3"), 1), (id("P4"), 2)].into()
    );
    assert_eq!(f.project.lifespan(id("P1")), "1740–?");
}

#[test]
fn update_replaces_clears_and_appends() {
    let mut f = Fixture::family();
    f.apply(json!([
        {"op": "create", "kind": "place", "ref": "$lhota", "data": {"name": "Lhota"}},
        {"op": "create", "kind": "record", "ref": "$r2", "data": {"source": "S1", "kind": "index", "title": "Index N"}},
        {"op": "update", "id": "C1", "set": {"place": "$lhota"}, "add": {"records": ["$r2", "R1"]}}
    ]))
    .unwrap();
    let claim = f.project.claim(id("C1")).unwrap();
    assert_eq!((claim.place, claim.records.len()), (Some(id("G1")), 2));
    f.apply(json!([{"op": "update", "id": "C1", "set": {"place": null}}]))
        .unwrap();
    assert_eq!(f.project.claim(id("C1")).unwrap().place, None);
    assert_eq!(f.project.revision(id("C1")), 3);
}

#[test]
fn an_edit_without_effect_is_no_change() {
    let mut f = Fixture::family();
    let changes = f
        .apply(json!([{"op": "update", "id": "P1", "set": {"sex": "male"}}]))
        .unwrap();
    assert!(changes.is_empty());
}

#[test]
fn broken_input_is_refused_with_a_usable_message() {
    let mut f = Fixture::family();
    for (ops, expected) in [
        (json!([{"op": "delete", "id": "P2"}]), "refers to P2"),
        (
            json!([{"op": "update", "id": "P1", "set": {"nme": "x"}}]),
            "unknown field `nme`",
        ),
        (
            json!([{"op": "update", "id": "P99", "set": {}}]),
            "P99 does not exist",
        ),
        (
            json!([{"op": "update", "id": "P1", "rev": 7, "set": {"name": "x"}}]),
            "revision 1, not 7",
        ),
        (
            json!([{"op": "create", "kind": "claim", "data": {"person": "$who", "kind": "birth", "certainty": "certain"}}]),
            "unknown ref `$who`",
        ),
        (
            json!([{"op": "create", "kind": "claim", "data": {"person": "R1", "kind": "birth", "certainty": "possible", "note": "x"}}]),
            "must be a person",
        ),
        (
            json!([{"op": "create", "kind": "claim", "data": {"person": "P1", "kind": "birth", "certainty": "certain"}}]),
            "must cite `records`",
        ),
        (
            json!([{"op": "create", "kind": "claim", "data": {"person": "P1", "kind": "death", "certainty": "possible"}}]),
            "a `note` with the reasoning",
        ),
        (
            json!([{"op": "create", "kind": "claim", "data": {"person": "P1", "kind": "parent", "certainty": "certain", "records": ["R1"]}}]),
            "needs `other`",
        ),
        (
            json!([{"op": "update", "id": "R1", "set": {"parts": [{"region": "0,0,1,1"}]}}]),
            "either `scan` or `file`",
        ),
        (
            json!([{"op": "create", "kind": "claim", "data": {"person": "P4", "kind": "parent", "other": "P1", "certainty": "possible", "note": "x"}}]),
            "their own ancestor",
        ),
        (
            json!([
                {"op": "create", "kind": "person", "ref": "$a", "data": {"name": "Jan"}},
                {"op": "create", "kind": "person", "ref": "$b", "data": {"name": "Josef"}},
                {"op": "create", "kind": "claim", "data": {"person": "P1", "kind": "parent", "other": "$a", "certainty": "possible", "note": "x"}},
                {"op": "create", "kind": "claim", "data": {"person": "$a", "kind": "parent", "other": "$b", "certainty": "possible", "note": "x"}},
                {"op": "create", "kind": "claim", "data": {"person": "$b", "kind": "parent", "other": "$a", "certainty": "possible", "note": "x"}}
            ]),
            "their own ancestor",
        ),
    ] {
        let error = f.error(ops);
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn checks_find_what_a_genealogist_would() {
    let mut f = Fixture::family();
    assert!(check(&f.project).is_empty());
    f.apply(json!([
        {"op": "create", "kind": "claim", "data": {"person": "P1", "kind": "birth", "date": "1742", "certainty": "probable", "records": ["R1"]}},
        {"op": "create", "kind": "claim", "data": {"person": "P3", "kind": "death", "date": "1739-12", "certainty": "probable", "records": ["R1"]}},
        {"op": "create", "kind": "claim", "data": {"person": "P2", "kind": "birth", "date": "1730", "certainty": "probable", "records": ["R1"]}},
        {"op": "update", "id": "S1", "set": {"quality": "secondary"}}
    ]))
    .unwrap();
    let findings = check(&f.project);
    for expected in [
        "two dates of birth",
        "after the parent's death",
        "at most 10 years old",
        "without an original record",
    ] {
        assert!(
            findings.iter().any(|x| x.message.contains(expected)),
            "{expected}: {findings:#?}"
        );
    }
    assert_eq!(findings[0].severity, Severity::Contradiction);
}

#[test]
fn checks_know_the_order_of_a_life() {
    let claim = |person: &str, kind: &str, date: &str| {
        json!({"op": "create", "kind": "claim", "data":
        {"person": person, "kind": kind, "date": date, "certainty": "probable", "records": ["R1"]}})
    };
    let mut f = Fixture::family();
    let mut wedding = claim("P2", "marriage", "1739");
    wedding["data"]["other"] = json!("P3");
    f.apply(json!([
        claim("P1", "baptism", "1740-03-02"),
        claim("P2", "death", "1739-06"),
        claim("P2", "burial", "1739-06"),
        wedding,
        // Died in childbed. Only the baptism of the child is known.
        {"op": "create", "kind": "person", "data": {"name": "Anna"}},
        {"op": "create", "kind": "claim", "data": {"person": "P5", "kind": "parent", "other": "P3", "certainty": "probable", "records": ["R1"]}},
        claim("P5", "baptism", "1742-12-28"),
        claim("P3", "death", "1742-12-27")
    ]))
    .unwrap();
    assert_eq!(check(&f.project), []);
    f.apply(json!([
        {"op": "update", "id": "C5", "set": {"date": "1730"}},
        {"op": "update", "id": "C7", "set": {"date": "1738"}},
        {"op": "update", "id": "C8", "set": {"date": "1741"}},
        {"op": "update", "id": "C10", "set": {"date": "1743-02"}}
    ]))
    .unwrap();
    let findings = check(&f.project);
    for expected in [
        "baptised before birth",
        "buried before death",
        "after death",
        "after the parent's death",
    ] {
        assert!(
            findings.iter().any(|x| x.message.contains(expected)),
            "{expected}: {findings:#?}"
        );
    }
}

#[test]
fn refuted_claims_are_kept_but_not_believed() {
    let mut f = Fixture::family();
    f.apply(json!([
        {"op": "create", "kind": "claim", "data": {"person": "P1", "kind": "birth", "date": "1735", "certainty": "refuted", "records": ["R1"]}},
        {"op": "update", "id": "C4", "set": {"certainty": "refuted"}},
        {"op": "create", "kind": "claim", "data": {"person": "P2", "kind": "parent", "other": "P1", "certainty": "refuted", "note": "Mixed up."}}
    ]))
    .unwrap();
    assert!(check(&f.project).is_empty());
    assert!(f.project.parents(id("P2")).is_empty());
    let births = f.project.claims_about(id("P1"));
    assert_eq!(
        births
            .iter()
            .filter(|c| c.1.kind == ClaimKind::Birth)
            .count(),
        2
    );
    assert_eq!(
        f.project
            .best(id("P1"), ClaimKind::Birth)
            .unwrap()
            .1
            .certainty,
        Certainty::Certain
    );
}

#[test]
fn a_birth_without_a_date_does_not_hide_a_dated_one() {
    let mut f = Fixture::family();
    f.apply(json!([
        {"op": "create", "kind": "claim", "data": {"person": "P2", "kind": "birth", "value": "in the mill", "certainty": "certain", "records": ["R1"]}},
        {"op": "create", "kind": "claim", "data": {"person": "P2", "kind": "birth", "date": "1712", "certainty": "probable", "records": ["R1"]}}
    ]))
    .unwrap();
    assert_eq!(f.project.lifespan(id("P2")), "1712–?");
}

#[test]
fn export_round_trips() {
    let f = Fixture::family();
    let text = serde_json::to_string(&f.project.export()).unwrap();
    let export: pramen_core::project::Export = serde_json::from_str(&text).unwrap();
    assert_eq!(
        Project::try_from(export).unwrap().export(),
        f.project.export()
    );
}

#[test]
fn a_bare_leaf_number_finds_the_leaf() {
    let mut f = Fixture::family();
    let anchors = json!({"anchors": [{"page": "214r", "scan": 300}]});
    f.apply(json!([{"op": "update", "id": "S1", "add": anchors}]))
        .unwrap();
    let found = f
        .project
        .source(id("S1"))
        .unwrap()
        .locate("", "214")
        .unwrap();
    assert_eq!((found.scan, found.margin), (300, 1));
}

#[test]
fn a_failed_batch_leaves_the_project_alone() {
    let mut f = Fixture::family();
    let before = f.project.clone();
    f.error(json!([
        {"op": "update", "id": "P1", "set": {"name": "x"}},
        {"op": "delete", "id": "C1"},
        {"op": "delete", "id": "P2"}
    ]));
    assert_eq!(f.project, before);
}

#[test]
fn merging_moves_everything_and_can_be_undone() {
    let mut f = Fixture::family();
    f.apply(json!([
        {"op": "create", "kind": "person", "ref": "$again", "data": {"name": "Peter Nowak", "note": "Miller."}},
        {"op": "create", "kind": "claim", "data": {"person": "$again", "kind": "occupation", "value": "miller", "certainty": "certain", "records": ["R1"]}},
        {"op": "update", "id": "R1", "set": {"people": [{"name": "Petrus", "role": "godfather", "person": "$again"}]}},
        {"op": "create", "kind": "story", "data": {"title": "The mill", "text": "Petr [$again] had a mill [R1]."}}
    ]))
    .unwrap();
    let before = f.project.export().entities;
    let changes = f
        .apply(json!([{"op": "merge", "id": "P5", "into": "P2"}]))
        .unwrap();
    assert!(f.project.person(id("P5")).is_none());
    assert_eq!(
        f.project.person(id("P2")).unwrap().variants,
        ["Peter Nowak"]
    );
    assert_eq!(
        f.project.record(id("R1")).unwrap().people[0].person,
        Some(id("P2"))
    );
    assert_eq!(
        f.project.story(id("T1")).unwrap().text,
        "Petr [P2] had a mill [R1]."
    );
    assert_eq!(f.project.claims_about(id("P2")).len(), 3);
    pramen_core::change::undo(&mut f.project, &changes).unwrap();
    assert_eq!(f.project.export().entities, before);
}

#[test]
fn what_a_person_wrote_can_only_be_suggested() {
    let mut f = Fixture::family();
    f.by_person = true;
    f.apply(json!([{"op": "update", "id": "P1", "set": {"name": "Karl"}}]))
        .unwrap();
    let ops = serde_json::from_value(json!([
        {"op": "update", "id": "P1", "set": {"name": "Karel"}},
        {"op": "update", "id": "P1", "set": {"note": "x"}, "add": {"variants": ["Carolus"]}},
        {"op": "delete", "id": "P1"},
        {"op": "update", "id": "P2", "set": {"name": "Peter"}}
    ]))
    .unwrap();
    let [(_, direct), (_, suggested)] = split(&f.project, ops);
    assert_eq!((direct.len(), suggested.len()), (2, 2));
}

#[test]
fn neither_a_merge_nor_an_addition_changes_what_a_person_wrote() {
    let mut f = Fixture::family();
    f.apply(json!([
        {"op": "create", "kind": "person", "data": {"name": "Peter"}},
        {"op": "create", "kind": "person", "data": {"name": "Pavel"}}
    ]))
    .unwrap();
    f.by_person = true;
    f.apply(json!([
        {"op": "update", "id": "P2", "set": {"note": "Miller.", "visible_to": []}},
        {"op": "create", "kind": "claim", "data": {"person": "P5", "kind": "occupation", "value": "miller", "certainty": "possible", "note": "x"}}
    ]))
    .unwrap();
    let ops = serde_json::from_value(json!([
        {"op": "merge", "id": "P6", "into": "P4"},
        {"op": "merge", "id": "P6", "into": "P2"},
        {"op": "merge", "id": "P5", "into": "P4"},
        {"op": "update", "id": "P2", "add": {"visible_to": ["cousins"]}}
    ]))
    .unwrap();
    let [(direct, _), (suggested, _)] = split(&f.project, ops);
    assert_eq!((direct, suggested), (vec![0], vec![1, 2, 3]));
}

#[test]
fn hidden_things_leave_no_trace() {
    let mut f = Fixture::family();
    f.apply(json!([
        {"op": "create", "kind": "record", "ref": "$r", "data": {"source": "S1", "kind": "letter", "title": "Private letter", "visible_to": []}},
        {"op": "update", "id": "C2", "add": {"records": ["$r"]}},
        {"op": "create", "kind": "story", "data": {"title": "Eva", "text": "About [P3]."}},
        {"op": "create", "kind": "question", "data": {"title": "Who was Eva?", "persons": ["P3"]}},
        {"op": "update", "id": "P3", "set": {"visible_to": ["close family"]}}
    ]))
    .unwrap();
    let seen = f.project.seen_by(&Viewer::Member {
        groups: ["cousins".to_owned()].into(),
    });
    let text = serde_json::to_string(&seen.export()).unwrap();
    for hidden in ["P3", "Eva", "R2", "Private"] {
        assert!(!text.contains(hidden), "{hidden} in {text}");
    }
    assert_eq!(seen.partners(id("P2")), [].into());
    assert!(seen.claim(id("C2")).is_some());
    let family = f.project.seen_by(&Viewer::Member {
        groups: ["close family".to_owned()].into(),
    });
    assert!(family.story(id("T1")).is_some() && family.record(id("R2")).is_none());
}

#[test]
fn a_story_is_outdated_when_its_ground_moves() {
    let mut f = Fixture::family();
    f.apply(json!([{"op": "create", "kind": "story", "data": {"title": "x", "text": "Born in 1740 [R1]."}}]))
        .unwrap();
    assert!(f.project.outdated(id("T1")).is_empty());
    f.apply(json!([{"op": "update", "id": "C1", "set": {"certainty": "refuted"}}]))
        .unwrap();
    assert_eq!(f.project.outdated(id("T1")), [id("R1")]);
    f.apply(json!([{"op": "update", "id": "T1", "set": {"checked": 3}}]))
        .unwrap();
    assert!(f.project.outdated(id("T1")).is_empty());
}

#[test]
fn stories_cite_what_the_same_batch_creates() {
    let mut f = Fixture::family();
    f.apply(json!([
        {"op": "create", "kind": "person", "ref": "$anna", "data": {"name": "Anna"}},
        {"op": "create", "kind": "story", "ref": "$story", "data": {
            "title": "Anna",
            "text": "[$anna, R1] and [her](  $anna ), not [$nobody] or [sic]"
        }},
    ]))
    .unwrap();
    let (anna, _) = f.project.persons().last().unwrap();
    let (_, story) = f.project.stories().last().unwrap();
    assert_eq!(
        story.text,
        format!("[{anna}, R1] and [her]({anna}), not [$nobody] or [sic]")
    );
}

/// Karel is alive, as are his mother Jana and his son Tomáš; his father Petr died in 2001 and Petr's parents
/// are only known through an old marriage. Every piece of text that names the living says `tajné`.
fn modern_family() -> Fixture {
    let mut f = Fixture::default();
    let person = |handle: &str, name: &str, sex: &str| json!({"op": "create", "kind": "person", "ref": handle, "data": {"name": name, "sex": sex}});
    let parent = |child: &str, parent: &str| json!({"op": "create", "kind": "claim", "data": {"person": child, "kind": "parent", "other": parent, "certainty": "probable", "note": "tajné: Karel Novák said so"}});
    f.apply(json!([
        person("$karel", "Karel Novák", "male"),
        person("$jana", "Jana Malá", "female"),
        person("$petr", "Petr Novák", "male"),
        person("$tomas", "Tomáš Novák", "male"),
        person("$josef", "Josef Novák", "male"),
        person("$eva", "Eva Černá", "female"),
        parent("$karel", "$petr"),
        parent("$karel", "$jana"),
        parent("$tomas", "$karel"),
        parent("$petr", "$josef"),
        parent("$petr", "$eva"),
        {"op": "create", "kind": "place", "ref": "$lhota", "data": {"name": "Lhota", "note": "tajné: Jana Malá has a cottage"}},
        {"op": "create", "kind": "place", "ref": "$home", "data": {"name": "Tajnéves"}},
        {"op": "create", "kind": "source", "ref": "$book", "data": {"title": "Marriages, Lhota"}},
        {"op": "create", "kind": "source", "ref": "$papers", "data": {"title": "tajné papers"}},
        {"op": "create", "kind": "record", "ref": "$wedding", "data": {"source": "$book", "kind": "marriage", "title": "Wedding of Josef Novák", "date": "1890"}},
        {"op": "create", "kind": "record", "ref": "$census", "data": {"source": "$papers", "kind": "census", "title": "tajné", "people": [{"name": "Petr", "person": "$petr"}, {"name": "Karel", "person": "$karel"}]}},
        {"op": "create", "kind": "record", "ref": "$notice", "data": {"source": "$papers", "kind": "newspaper", "title": "tajné", "transcription": "Zarmoucení synové s Karlem Novákem v čele"}},
        {"op": "create", "kind": "claim", "data": {"person": "$josef", "kind": "marriage", "other": "$eva", "date": "1890", "certainty": "certain", "records": ["$wedding"]}},
        {"op": "create", "kind": "claim", "data": {"person": "$petr", "kind": "birth", "date": "1931", "place": "$lhota", "certainty": "certain", "records": ["$census"], "note": "See [$census] and P1."}},
        {"op": "create", "kind": "claim", "data": {"person": "$petr", "kind": "death", "date": "2001", "certainty": "certain", "records": ["$notice", "$census"], "note": "In hospital [$notice]."}},
        {"op": "create", "kind": "claim", "data": {"person": "$petr", "kind": "marriage", "other": "$jana", "date": "1955", "certainty": "certain", "records": ["$census"], "value": "tajné"}},
        {"op": "create", "kind": "claim", "data": {"person": "$karel", "kind": "birth", "date": "1960", "certainty": "certain", "records": ["$census"], "value": "tajné"}},
        {"op": "create", "kind": "claim", "data": {"person": "$karel", "kind": "residence", "place": "$home", "certainty": "certain", "records": ["$census"]}},
        {"op": "create", "kind": "claim", "data": {"person": "$jana", "kind": "name", "value": "Jana Svobodová", "certainty": "certain", "records": ["$census"]}},
        {"op": "create", "kind": "file", "data": {"title": "tajné photo", "hash": "a".repeat(64), "extension": "jpg", "visible_to": ["public"], "people": [{"person": "$petr"}, {"person": "$karel"}]}},
        {"op": "create", "kind": "file", "data": {"title": "tajné, not allowed", "hash": "b".repeat(64), "extension": "jpg", "people": [{"person": "$petr"}]}},
        {"op": "create", "kind": "story", "data": {"title": "tajné", "text": "Later Mrs Svobodová, Jana, moved away."}},
        {"op": "create", "kind": "story", "data": {"title": "Josef", "text": "Married in 1890 [$wedding]."}},
        {"op": "create", "kind": "question", "data": {"title": "tajné", "persons": ["$tomas"]}},
        {"op": "create", "kind": "lookup", "data": {"sought": "tajné", "outcome": "found", "source": "$book"}},
        {"op": "create", "kind": "request", "data": {"title": "tajné", "to": "Archive"}}
    ]))
    .unwrap();
    f.project.title = "Ancestors of Karel Novák".into();
    f.project.root = Some(id("P1"));
    f
}

/// What a family keeps for itself, and what only waits for a decision. The secret things say `tajné`.
fn with_documents() -> Fixture {
    let mut f = Fixture::family();
    let file = |handle: &str, letter: &str, title: &str, groups: Value| {
        json!({"op": "create", "kind": "file", "ref": handle, "data": {
            "title": title, "hash": letter.repeat(64), "extension": "jpg", "visible_to": groups,
        }})
    };
    let read = |handle: &str, file: &str, title: &str| {
        json!({"op": "create", "kind": "record", "ref": handle, "data": {
            "source": "$chest", "kind": "letter", "title": title, "date": "1770", "transcription": title,
            "summary": title, "translations": {"en": title}, "parts": [{"file": file}],
        }})
    };
    f.apply(json!([
        {"op": "create", "kind": "source", "ref": "$chest", "data": {"title": "Family papers"}},
        file("$kept", "a", "tajné letter", json!(["family"])),
        file("$waiting", "b", "Undecided", json!(null)),
        read("$letter", "$kept", "tajné words"),
        read("$page", "$waiting", "Read from a page"),
        {"op": "create", "kind": "claim", "data": {"person": "P2", "kind": "occupation", "value": "miller", "certainty": "certain", "records": ["$letter"]}},
        {"op": "create", "kind": "claim", "data": {"person": "P2", "kind": "residence", "house": "12", "certainty": "certain", "records": ["$letter", "$page"]}},
        {"op": "create", "kind": "story", "data": {"title": "tajné", "text": "He wrote home [$letter]."}},
        {"op": "create", "kind": "story", "data": {"title": "The page", "text": "It is written [$page]."}},
    ]))
    .unwrap();
    f
}

#[test]
fn a_document_the_family_keeps_takes_its_words_along() {
    let f = with_documents();
    let text = |project: &Project| serde_json::to_string(&project.export()).unwrap();
    let public = f.project.seen_by(&PUBLIC_2026);
    let shown = text(&public);
    assert!(!shown.contains("ajn"), "{shown}");
    // Whoever has not decided about a picture still shows what was read from it.
    assert!(shown.contains("Read from a page") && !shown.contains("Undecided"));

    // What rests on the letter stands, and the family may say that it has the proof.
    let work = |c: &Claim| c.value == "miller";
    let (miller, claim) = public.claims().find(|(_, c)| work(c)).unwrap();
    assert!(claim.records.is_empty());
    assert_eq!(f.project.kept_by_family(&PUBLIC_2026), [miller].into());

    let member = |group: &str| Viewer::Member {
        groups: [group.to_owned()].into(),
    };
    assert!(text(&f.project.seen_by(&member("family"))).contains("tajné words"));
    assert!(!text(&f.project.seen_by(&member("guests"))).contains("ajn"));
}

#[test]
fn nothing_is_said_about_proof_that_is_hidden_for_somebody() {
    let mut f = with_documents();
    let mut records = f.project.records();
    let (letter, _) = records.find(|(_, r)| r.title.contains("ajn")).unwrap();
    drop(records);
    // Only the owner knows about it, so nobody else is told that there is something.
    f.apply(json!([{"op": "update", "id": letter, "set": {"visible_to": []}}]))
        .unwrap();
    assert!(f.project.kept_by_family(&PUBLIC_2026).is_empty());
    // Nor is anybody told about a record that is left out because of who is in it.
    let modern = modern_family().project;
    assert!(modern.kept_by_family(&PUBLIC_2026).is_empty());
}

const PUBLIC_2026: Viewer = Viewer::Public { year: 2026 };

#[test]
fn the_public_learns_nothing_about_the_living() {
    let mut f = modern_family();
    let public = f.project.seen_by(&PUBLIC_2026);
    let text = serde_json::to_string(&public.export()).unwrap();
    for hidden in [
        "ajné",
        "Karel",
        "Jana",
        "Malá",
        "Svobodová",
        "Tomáš",
        "1960",
        "1955",
        "P4",
        "R2",
        "R3",
        "S2",
    ] {
        assert!(!text.contains(hidden), "{hidden} in {text}");
    }
    // The tree holds together: from the root through two nameless parents' places to the great-grandparents.
    assert_eq!(public.root, Some(id("P1")));
    assert_eq!(public.parents(id("P1")).len(), 2);
    assert_eq!(public.parents(id("P3")).len(), 2);
    let nobody = public.person(id("P2")).unwrap();
    assert!(nobody.name.is_empty() && nobody.sex == pramen_core::model::Sex::Unknown);
    assert!(
        public
            .claims_about(id("P1"))
            .iter()
            .all(|(_, c)| c.kind == ClaimKind::Parent)
    );
    // Nobody visible descends from the son, so not even his existence shows.
    assert!(public.person(id("P4")).is_none());
    // What concerns only the dead stays.
    assert_eq!(public.died(id("P3")).map(HistoricalDate::year), Some(2001));
    assert!(public.story(id("T2")).is_some() && public.record(id("R1")).is_some());

    // Allowing one person allows nobody else.
    f.apply(json!([{"op": "update", "id": "P1", "set": {"visible_to": ["public"]}}]))
        .unwrap();
    let public = f.project.seen_by(&PUBLIC_2026);
    assert_eq!(public.born(id("P1")).map(HistoricalDate::year), Some(1960));
    assert!(public.file(id("F1")).is_some() && public.file(id("F2")).is_none());
    assert!(
        !serde_json::to_string(&public.export())
            .unwrap()
            .contains("Jana")
    );

    // What is limited to a group is not even a gap in the tree.
    f.apply(json!([
        {"op": "update", "id": "P2", "set": {"visible_to": ["family"]}},
        {"op": "update", "id": "C4", "set": {"visible_to": ["family"]}}
    ]))
    .unwrap();
    let public = f.project.seen_by(&PUBLIC_2026);
    assert!(public.person(id("P2")).is_none());
    assert_eq!(public.parents(id("P3")).len(), 1);
}

#[test]
fn a_namesake_among_the_dead_can_be_shown() {
    let mut f = modern_family();
    f.apply(json!([
        {"op": "create", "kind": "person", "ref": "$old", "data": {"name": "Karel Novák", "living": false, "note": "Karel Novák, called the elder"}},
        {"op": "create", "kind": "record", "data": {"source": "S1", "kind": "death", "title": "Death of Karel Novák", "date": "1998", "people": [{"name": "Karel Novák", "person": "$old"}]}},
        {"op": "create", "kind": "record", "data": {"source": "S1", "kind": "marriage", "title": "Two of them", "date": "1985", "people": [{"name": "Karel Novák", "person": "$old"}, {"name": "Karel Novák", "role": "groom"}]}},
        {"op": "create", "kind": "record", "data": {"source": "S1", "kind": "marriage", "title": "Witness Karel Novák", "date": "1888"}},
        {"op": "create", "kind": "record", "data": {"source": "S1", "kind": "marriage", "title": "Witness Karel Novák", "date": "1980"}}
    ]))
    .unwrap();
    let public = f.project.seen_by(&PUBLIC_2026);
    let shown = |record: &str| public.record(id(record)).is_some();
    assert_eq!(
        ["R4", "R5", "R6", "R7"].map(shown),
        [true, false, true, false]
    );
    assert!(!public.person(id("P7")).unwrap().note.is_empty());
}

#[test]
fn only_those_clearly_dead_count_as_dead() {
    let mut f = modern_family();
    let living = |f: &Fixture| {
        f.project
            .living(2026)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    };
    // Josef and Eva have no dates but those of their wedding.
    assert_eq!(living(&f), ["P1", "P2", "P4"]);
    f.apply(json!([
        {"op": "create", "kind": "person", "ref": "$a", "data": {"name": "Born 1917"}},
        {"op": "create", "kind": "person", "ref": "$b", "data": {"name": "Born 1916"}},
        {"op": "create", "kind": "person", "ref": "$c", "data": {"name": "Perhaps dead"}},
        {"op": "create", "kind": "person", "ref": "$d", "data": {"name": "Known to live", "living": true}},
        {"op": "create", "kind": "person", "ref": "$e", "data": {"name": "Known to be dead", "living": false}},
        {"op": "create", "kind": "person", "ref": "$f", "data": {"name": "Two births"}},
        {"op": "create", "kind": "person", "ref": "$g", "data": {"name": "Mother of Josef"}},
        {"op": "create", "kind": "claim", "data": {"person": "$a", "kind": "birth", "date": "1917", "certainty": "probable", "note": "x"}},
        {"op": "create", "kind": "claim", "data": {"person": "$b", "kind": "birth", "date": "1916", "certainty": "probable", "note": "x"}},
        {"op": "create", "kind": "claim", "data": {"person": "$c", "kind": "death", "certainty": "possible", "note": "x"}},
        {"op": "create", "kind": "claim", "data": {"person": "$d", "kind": "birth", "date": "1800", "certainty": "probable", "note": "x"}},
        {"op": "create", "kind": "claim", "data": {"person": "$f", "kind": "birth", "date": "1900", "certainty": "probable", "note": "x"}},
        {"op": "create", "kind": "claim", "data": {"person": "$f", "kind": "birth", "date": "1980", "certainty": "possible", "note": "x"}},
        {"op": "create", "kind": "claim", "data": {"person": "P5", "kind": "parent", "other": "$g", "certainty": "possible", "note": "x"}},
        {"op": "create", "kind": "person", "ref": "$h", "data": {"name": "Perhaps born 1900"}},
        {"op": "create", "kind": "claim", "data": {"person": "$h", "kind": "birth", "date": "1900", "certainty": "possible", "note": "x"}},
        {"op": "create", "kind": "person", "ref": "$i", "data": {"name": "Perhaps born 1890"}},
        {"op": "create", "kind": "claim", "data": {"person": "$i", "kind": "birth", "date": "1890", "certainty": "possible", "note": "x"}}
    ]))
    .unwrap();
    assert_eq!(
        living(&f),
        ["P1", "P2", "P4", "P7", "P9", "P10", "P12", "P14"]
    );
}

#[test]
fn an_agent_can_only_suggest_to_publish() {
    let f = modern_family();
    let ops: Vec<Op> = serde_json::from_value(json!([
        {"op": "update", "id": "P1", "set": {"visible_to": ["public"]}},
        {"op": "update", "id": "P1", "add": {"visible_to": ["public"]}},
        {"op": "update", "id": "P1", "set": {"visible_to": ["family"]}}
    ]))
    .unwrap();
    let [(_, direct), (_, suggested)] = split(&f.project, ops);
    assert_eq!((direct.len(), suggested.len()), (1, 2));
}

#[test]
fn the_way_of_a_family_is_worked_out_from_its_claims() {
    let mut f = Fixture::family();
    f.apply(json!([
        {"op": "create", "kind": "place", "ref": "$lhota", "data": {"name": "Lhota", "at": [50.1, 15.9]}},
        {"op": "create", "kind": "place", "ref": "$mill", "data": {"name": "The mill", "within": "$lhota"}},
        {"op": "create", "kind": "place", "ref": "$kunov", "data": {"name": "Kunov", "at": [50.3, 16.1]}},
        {"op": "create", "kind": "place", "ref": "$far", "data": {"name": "Nobody knows where"}},
        {"op": "update", "id": "C1", "set": {"place": "$mill"}},
        {"op": "create", "kind": "claim", "data": {"person": "P1", "kind": "residence", "date": "1760", "place": "$kunov", "certainty": "certain", "records": ["R1"]}},
        {"op": "create", "kind": "claim", "data": {"person": "P1", "kind": "residence", "date": "1750", "place": "$far", "certainty": "certain", "records": ["R1"]}},
        {"op": "create", "kind": "claim", "data": {"person": "P1", "kind": "death", "date": "about 1790", "place": "$kunov", "certainty": "probable", "note": "Told."}},
        {"op": "create", "kind": "claim", "data": {"person": "P1", "kind": "residence", "date": "1770", "place": "$lhota", "certainty": "refuted", "records": ["R1"]}},
        {"op": "create", "kind": "claim", "data": {"person": "P2", "kind": "residence", "date": "1755", "place": "$kunov", "certainty": "certain", "records": ["R1"]}}
    ]))
    .unwrap();
    let journey = f.project.journey();
    let way = |person: &str| {
        let own = journey.stays.iter().filter(|s| s.person == id(person));
        own.map(|s| (s.place.to_string(), s.from, s.to))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        way("P1"),
        [("G1".into(), 1740, 1760), ("G3".into(), 1760, 1790)]
    );
    // The father lived where his child was born.
    assert_eq!(
        way("P2"),
        [("G1".into(), 1740, 1755), ("G3".into(), 1755, 1755)]
    );
    // They went together.
    let [moved] = &journey.moves[..] else {
        panic!("{:?}", journey.moves)
    };
    assert_eq!((moved.people.len(), moved.after, moved.by), (2, 1740, 1755));
    // Only what is exact is an event.
    assert_eq!(journey.events.len(), 1);
    assert_eq!(journey.years(), Some((1740, 1790)));
    assert_eq!(journey.place(id("P1"), 1750), Some(id("G1")));
    assert_eq!(journey.place(id("P1"), 1796), None);
}
