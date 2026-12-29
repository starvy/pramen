//! The engine on a real project file, driven the way an agent drives it.

#![allow(clippy::unwrap_used)]

use pramen_core::{Actor, ActorKind, Entity, Id, Kind, Op};
use pramen_engine::{Engine, EngineError, guide};
use serde_json::{Value, json};
use tempfile::TempDir;

fn actor(kind: ActorKind, name: &str) -> Actor {
    Actor {
        kind,
        name: name.to_owned(),
    }
}

fn ops(value: Value) -> Vec<Op> {
    serde_json::from_value(value).unwrap()
}

fn id(s: &str) -> Id {
    s.parse().unwrap()
}

/// A project holding the example from the guide.
fn example() -> (TempDir, Engine) {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::create(
        dir.path(),
        "Novák family",
        actor(ActorKind::Agent, "tester"),
    )
    .unwrap();
    let batch: Vec<Op> = serde_json::from_str(guide::example()).unwrap();
    engine.apply(&batch, "Read baptisms 1773", false).unwrap();
    engine.set_root(id("P1")).unwrap();
    (dir, engine)
}

#[test]
fn the_guide_names_every_field() {
    let full = [
        (Kind::Person, json!({"name": "x"})),
        (Kind::Source, json!({"title": "x"})),
        (
            Kind::Record,
            json!({"source": "S1", "kind": "birth", "title": "x"}),
        ),
        (
            Kind::Claim,
            json!({"person": "P1", "kind": "birth", "certainty": "certain"}),
        ),
        (Kind::Lookup, json!({"sought": "x", "outcome": "found"})),
        (Kind::Question, json!({"title": "x"})),
        (Kind::Place, json!({"name": "x"})),
        (Kind::File, json!({"title": "x"})),
        (Kind::Story, json!({"title": "x"})),
        (Kind::Request, json!({"title": "x", "to": "y"})),
    ];
    for (kind, mut body) in full {
        Entity::from_json(kind, body.clone()).unwrap();
        // The refusal of an unknown field lists all fields there are.
        body["bogus"] = json!(1);
        let error = Entity::from_json(kind, body).unwrap_err().to_string();
        let fields: Vec<&str> = error.split('`').skip(3).step_by(2).collect();
        let entry = guide::APPLY
            .lines()
            .find(|l| l.starts_with(kind.as_str()) && l.contains('*'))
            .unwrap();
        assert!(fields.len() > 3, "{error}");
        for field in fields {
            assert!(
                entry.contains(field),
                "the guide does not mention {kind}.{field}"
            );
        }
    }
}

#[test]
fn changes_survive_reopening() {
    let (dir, engine) = example();
    drop(engine);
    let mut engine = Engine::open(dir.path(), actor(ActorKind::Human, "me")).unwrap();
    let project = engine.project().unwrap();
    assert_eq!(
        (project.title.as_str(), project.root),
        ("Novák family", Some(id("P1")))
    );
    assert_eq!(project.parents(id("P1"))[0].0, id("P2"));
    assert!(matches!(
        Engine::create(dir.path(), "again", actor(ActorKind::Human, "me")),
        Err(EngineError::Store(pramen_store::StoreError::Exists(_)))
    ));
}

#[test]
fn a_failed_or_dry_batch_leaves_no_trace() {
    let (_dir, mut engine) = example();
    let before = engine.project().unwrap().export().entities;
    let good = json!({"op": "create", "kind": "person", "data": {"name": "Eva"}});
    let bad = json!({"op": "delete", "id": "P2"});
    engine
        .apply(&ops(json!([good, bad])), "x", false)
        .unwrap_err();
    let dry = engine.apply(&ops(json!([good])), "x", true).unwrap();
    assert_eq!((dry.number, dry.created[0].1), (None, id("P3")));
    assert_eq!(engine.project().unwrap().export().entities, before);
    assert_eq!(engine.last_change().unwrap(), 1);
    assert!(matches!(
        engine.apply(&ops(json!([good])), " ", false),
        Err(EngineError::NoReason)
    ));
}

#[test]
fn undo_restores_and_can_be_undone() {
    let (_dir, mut engine) = example();
    let before = engine.project().unwrap().export().entities;
    engine
        .apply(&ops(json!([
            {"op": "update", "id": "C2", "set": {"certainty": "refuted", "note": "Another Václav."}},
            {"op": "delete", "id": "L1"}
        ])), "Second thoughts", false)
        .unwrap();
    let after = engine.project().unwrap().export().entities;
    assert_eq!(engine.undo(2).unwrap(), 3);
    assert_eq!(engine.project().unwrap().export().entities, before);
    assert_eq!(engine.undo(3).unwrap(), 4);
    assert_eq!(engine.project().unwrap().export().entities, after);
}

#[test]
fn undo_refuses_to_destroy_later_work() {
    let (_dir, mut engine) = example();
    for name in ["Jan N.", "Johann"] {
        let set = json!([{"op": "update", "id": "P1", "set": {"name": name}}]);
        engine.apply(&ops(set), "Rename", false).unwrap();
    }
    let error = engine.undo(2).unwrap_err().to_string();
    assert!(error.contains("P1 was changed again by #3"), "{error}");
}

#[test]
fn numbers_are_never_reused() {
    let (_dir, mut engine) = example();
    let eva = json!([{"op": "create", "kind": "person", "data": {"name": "Eva"}}]);
    assert_eq!(
        engine.apply(&ops(eva.clone()), "x", false).unwrap().created[0].1,
        id("P3")
    );
    engine
        .apply(&ops(json!([{"op": "delete", "id": "P3"}])), "x", false)
        .unwrap();
    assert_eq!(
        engine.apply(&ops(eva), "x", false).unwrap().created[0].1,
        id("P4")
    );
}

#[test]
fn two_writers_do_not_lose_each_others_work() {
    let (dir, _engine) = example();
    let threads: Vec<_> = (0..4)
        .map(|n| {
            let path = dir.path().to_owned();
            std::thread::spawn(move || {
                let mut engine = Engine::open(&path, actor(ActorKind::Agent, "parallel")).unwrap();
                for i in 0..10 {
                    let set = json!([{"op": "create", "kind": "person", "data": {"name": format!("{n}-{i}")}}]);
                    engine.apply(&ops(set), "Parallel", false).unwrap();
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    let mut engine = Engine::open(dir.path(), actor(ActorKind::Human, "me")).unwrap();
    assert_eq!(engine.project().unwrap().count(Kind::Person), 42);
    assert_eq!(engine.last_change().unwrap(), 41);
}

#[test]
fn new_contradictions_are_reported_once() {
    let (_dir, mut engine) = example();
    let applied = engine
        .apply(&ops(json!([{"op": "create", "kind": "claim", "data":
            {"person": "P2", "kind": "birth", "date": "1765", "certainty": "probable", "records": ["R1"]}}])), "x", false)
        .unwrap();
    assert_eq!(applied.new_findings.len(), 1);
    assert!(applied.text(false).contains("at most 8 years old"));
    let unrelated = json!([{"op": "update", "id": "P1", "set": {"note": "x"}}]);
    assert!(
        engine
            .apply(&ops(unrelated), "x", false)
            .unwrap()
            .new_findings
            .is_empty()
    );
}

#[test]
fn text_output_is_compact_and_complete() {
    let (_dir, mut engine) = example();
    let person = engine.show_text(&[id("P1"), id("P1")]).unwrap();
    assert_eq!(
        person,
        "P1 Jan Novák 1773–? (rev 1)\n  \
           male · also: Nowak\n  \
           C1 baptism 1773-01-27, Lhota (G1) [certain] R1\n  \
           C2 parent P2 Václav Novák [certain] R1\n"
    );
    let source = engine.show_text(&[id("S1")]).unwrap();
    assert!(
        source.contains("page=scan: 94=49") && source.contains("scans read: 45-52"),
        "{source}"
    );
    let brief = engine.brief_text().unwrap();
    assert!(
        brief.contains("lines end at: P2 Václav Novák") && brief.contains("(unreviewed)"),
        "{brief}"
    );
    engine.review(1).unwrap();
    assert!(!engine.brief_text().unwrap().contains("review"));
}

#[test]
fn volumes_without_page_numbers_have_marks() {
    let (_dir, mut engine) = example();
    let marks = json!({"marks": [{"label": "W", "scan": 45}, {"label": "1772-06", "scan": 116}]});
    engine
        .apply(
            &ops(json!([{"op": "update", "id": "S1", "add": marks}])),
            "Leafed through",
            false,
        )
        .unwrap();
    assert_eq!(
        engine.locate_text(id("S1"), "", "w").unwrap(),
        "scan 45 (seen)\n"
    );
    assert!(
        engine
            .locate_text(id("S1"), "", "K")
            .unwrap()
            .contains("Known scans of S1: W=45")
    );
    assert!(
        engine
            .show_text(&[id("S1")])
            .unwrap()
            .contains("marks: W=45; 1772-06=116")
    );
}

#[test]
fn find_understands_spelling_years_and_text() {
    let (_dir, mut engine) = example();
    let mut find = |query: &str, kind| engine.find_text(query, kind, 10).unwrap();
    assert!(find("nowaková 1773", Some(Kind::Person)).starts_with("P1 "));
    assert!(find("lhota", Some(Kind::Source)).starts_with("S1 "));
    assert!(find("wenceslaus", None).starts_with("R1 "));
    assert!(find("Dvořák", None).starts_with("nothing found"));
}

#[test]
fn an_agent_only_suggests_to_change_what_a_person_wrote() {
    let (dir, mut engine) = example();
    let mut me = Engine::open(dir.path(), actor(ActorKind::Human, "me")).unwrap();
    me.apply(
        &ops(json!([{"op": "update", "id": "P1", "set": {"name": "Johann Novák"}}])),
        "He was German",
        false,
    )
    .unwrap();
    let batch = ops(json!([
        {"op": "update", "id": "P1", "set": {"name": "Jan"}},
        {"op": "update", "id": "P2", "set": {"note": "Miller."}}
    ]));
    let applied = engine.apply(&batch, "One spelling", false).unwrap();
    assert_eq!((applied.number, applied.suggested), (Some(3), Some((1, 1))));
    let name = |e: &mut Engine| e.project().unwrap().person(id("P1")).unwrap().name.clone();
    assert_eq!(name(&mut engine), "Johann Novák");
    assert!(matches!(
        engine.accept(1, None),
        Err(EngineError::PersonOnly(_))
    ));
    assert!(matches!(engine.undo(2), Err(EngineError::UndoPerson(2))));

    assert!(me.suggestions_text().unwrap().contains("name = \"Jan\""));
    me.accept(1, None).unwrap();
    assert_eq!(name(&mut engine), "Jan");
    assert!(me.suggestions().unwrap().is_empty());
}

#[test]
fn erased_people_are_nowhere_in_the_folder() {
    let (dir, mut engine) = example();
    let eva = json!([
        {"op": "create", "kind": "person", "ref": "$eva", "data": {"name": "Eva Tajná"}},
        {"op": "create", "kind": "claim", "data": {"person": "$eva", "kind": "residence", "value": "tajemství", "certainty": "possible", "note": "x"}},
        {"op": "update", "id": "R1", "set": {"people": [{"name": "Eva Tajná", "person": "$eva"}]}}
    ]);
    engine.apply(&ops(eva), "Found Eva Tajná", false).unwrap();
    engine
        .apply(
            &ops(json!([{"op": "update", "id": "P3", "set": {"note": "tajemství"}}])),
            "Eva Tajná again",
            false,
        )
        .unwrap();
    assert!(matches!(
        engine.erase(id("P3")),
        Err(EngineError::PersonOnly(_))
    ));
    engine.set_actor(actor(ActorKind::Human, "me"));
    let erased = engine.erase(id("P3")).unwrap();
    assert!(erased.ids.len() == 2 && erased.mentioned_in.is_empty());
    drop(engine);

    let mut folders = vec![dir.path().to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            for secret in ["Tajná", "tajemství"] {
                let found = bytes.windows(secret.len()).any(|w| w == secret.as_bytes());
                assert!(!found, "{secret} is still in {}", path.display());
            }
        }
    }
}

#[test]
fn a_member_sees_no_more_than_allowed() {
    let (_dir, mut engine) = example();
    engine
        .apply(
            &ops(json!([{"op": "update", "id": "P2", "set": {"visible_to": []}}])),
            "Hide Václav",
            false,
        )
        .unwrap();
    engine.set_viewer(pramen_core::Viewer::Member { groups: [].into() });
    let text = [
        engine.brief_text().unwrap(),
        engine.show_text(&[id("P1"), id("R1")]).unwrap(),
        engine.history_text(None, 10).unwrap(),
        engine.find_text("Novák", None, 10).unwrap(),
    ]
    .concat();
    assert!(text.contains("P1") && !text.contains("Václav"), "{text}");
    assert!(matches!(engine.undo(1), Err(EngineError::ReadOnly)));
}

#[test]
fn only_a_person_publishes() {
    let (_dir, mut engine) = example();
    let everybody = json!({"name": "Eva", "visible_to": ["public"]});
    let create = json!([{"op": "create", "kind": "person", "data": everybody}]);
    let error = engine.apply(&ops(create), "x", false).unwrap_err();
    assert!(error.to_string().contains("only a person"), "{error}");
    let update = json!([{"op": "update", "id": "P1", "set": {"visible_to": ["public"]}}]);
    let applied = engine.apply(&ops(update), "x", false).unwrap();
    assert_eq!((applied.number, applied.suggested), (None, Some((1, 1))));
}
