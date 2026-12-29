//! The engine on a real project file, driven the way an agent drives it.

#![allow(clippy::unwrap_used)]

use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use pramen_core::{Actor, ActorKind, Entity, Id, Kind, Op, Viewer};
use pramen_engine::{Act, Engine, EngineError, Look, Scope, guide};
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
    assert!(brief.contains("lines end at: P2 Václav Novák"), "{brief}");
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
    // Only the birth is known, so they may have lived until about 1878.
    assert!(find("Novák 1830", Some(Kind::Person)).starts_with("P1 "));
    assert!(find("Novák 1880", Some(Kind::Person)).starts_with("nothing found"));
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
    // The agent can know it before it writes.
    let shown = engine.show_text(&[id("P1")]).unwrap();
    assert!(
        shown.contains("(rev 2; written by a person: name)"),
        "{shown}"
    );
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
fn a_suggestion_is_about_the_project_as_the_agent_saw_it() {
    let (_dir, mut engine) = example();
    let mut by = |kind, batch: Value, dry_run| {
        engine.set_actor(actor(kind, "x"));
        engine.apply(&ops(batch), "x", dry_run)
    };
    let person = json!({"op": "create", "kind": "person", "data": {"name": "Eva"}});
    by(ActorKind::Human, json!([person, person]), false).unwrap();
    let suggestions = json!([
        {"op": "create", "kind": "person", "ref": "$eva", "data": {"name": "Eva Nováková"}},
        {"op": "merge", "id": "P3", "into": "$eva"},
        {"op": "delete", "id": "P4"}
    ]);
    let text = by(ActorKind::Agent, suggestions.clone(), true)
        .unwrap()
        .text(true);
    assert!(text.starts_with("dry run"), "{text}");
    let applied = by(ActorKind::Agent, suggestions, false).unwrap();
    assert_eq!(applied.suggested, Some((1, 2)));

    // Positions are those in the batch, not in the parts it was split into.
    for (last, expected) in [("P99", "operation 2"), ("P4", "operation 1")] {
        let batch = json!([
            {"op": "delete", "id": "P3"},
            {"op": "update", "id": if last == "P4" { "P98" } else { "P2" }, "set": {"note": "x"}},
            {"op": "delete", "id": last}
        ]);
        let error = by(ActorKind::Agent, batch, false).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }

    let note = json!([{"op": "update", "id": "P4", "set": {"note": "A day of work."}}]);
    by(ActorKind::Human, note, false).unwrap();
    let error = engine.accept(1, None).unwrap_err().to_string();
    assert!(error.contains("P4 is at revision 2, not 1"), "{error}");
}

#[test]
fn an_agent_cannot_undo_what_a_person_decided() {
    let (_dir, mut engine) = example();
    let mut by = |kind, batch: Value| {
        engine.set_actor(actor(kind, "x"));
        engine.apply(&ops(batch), "x", false).unwrap()
    };
    let note = |text| json!([{"op": "update", "id": "P1", "set": {"note": text}}]);
    // A person tries something else and returns to what the agent wrote.
    by(ActorKind::Agent, note("miller"));
    by(ActorKind::Human, note("smith"));
    by(ActorKind::Human, note("miller"));
    // A person approves of a change to what they wrote, and of a deletion.
    assert!(by(ActorKind::Agent, note("cooper")).suggested.is_some());
    by(
        ActorKind::Human,
        json!([{"op": "create", "kind": "place", "data": {"name": "Kunov"}}]),
    );
    by(ActorKind::Agent, json!([{"op": "delete", "id": "G2"}]));
    engine.set_actor(actor(ActorKind::Human, "me"));
    let suggested = [1, 2].map(|n| engine.accept(n, None).unwrap().number.unwrap());

    engine.set_actor(actor(ActorKind::Agent, "bot"));
    for number in [2, suggested[0], suggested[1]] {
        let refused = engine.undo(number);
        assert!(
            matches!(refused, Err(EngineError::UndoPerson(_))),
            "#{number}: {refused:?}"
        );
    }
    let other_root = engine.set_root(id("P2"));
    assert!(matches!(other_root, Err(EngineError::PersonOnly(_))));
}

#[test]
fn the_title_belongs_to_whoever_chose_it() {
    let (_dir, mut engine) = example();
    engine.set_title(" Millers of Lhota ").unwrap();
    assert_eq!(engine.project().unwrap().title, "Millers of Lhota");
    assert!(matches!(engine.set_title(" "), Err(EngineError::NoTitle)));
    engine.set_actor(actor(ActorKind::Human, "Eva"));
    engine.set_title("Our millers").unwrap();
    engine.set_actor(actor(ActorKind::Agent, "bot"));
    let refused = engine.set_title("Millers");
    assert!(matches!(refused, Err(EngineError::PersonOnly(_))));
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
        engine.erase(id("P3"), false),
        Err(EngineError::PersonOnly(_))
    ));
    engine.set_actor(actor(ActorKind::Human, "me"));
    let erased = engine.erase(id("P3"), false).unwrap();
    assert!(erased.ids.len() == 2 && erased.mentioned_in.is_empty());
    drop(engine);

    for secret in ["Tajná", "tajemství"] {
        assert_eq!(files_with(dir.path(), secret), [""; 0]);
    }
}

/// Files of the project that have the text in them.
fn files_with(folder: &Path, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            if bytes.windows(text.len()).any(|w| w == text.as_bytes()) {
                found.push(path.display().to_string());
            }
        }
    }
    found
}

#[test]
fn whoever_was_deleted_or_merged_can_be_erased_too() {
    let (dir, mut engine) = example();
    engine.set_actor(actor(ActorKind::Human, "me"));
    let person = |name| json!({"op": "create", "kind": "person", "data": {"name": name}});
    let hash = "a".repeat(64);
    for batch in [
        json!([
            person("Eva Tajná"),
            person("Eva Skrytá"),
            person("Ivan Smazaný")
        ]),
        json!([{"op": "merge", "id": "P4", "into": "P3"}]),
        json!([{"op": "create", "kind": "file", "data":
            {"title": "x", "hash": hash, "extension": "jpg", "people": [{"person": "P5"}]}}]),
        json!([{"op": "delete", "id": "F1"}, {"op": "delete", "id": "P5"}]),
    ] {
        engine.apply(&ops(batch), "x", false).unwrap();
    }
    // A merge that was undone and done again is still one.
    let undone = engine.undo(3).unwrap();
    engine.undo(undone).unwrap();
    assert_eq!(
        engine.erase(id("P3"), false).unwrap().ids,
        [id("P3"), id("P4")].into()
    );
    let ivan = engine.erase(id("P5"), false).unwrap();
    assert_eq!(ivan.files, [(hash, "jpg".to_owned())].into());
    assert!(matches!(
        engine.erase(id("P5"), false),
        Err(EngineError::Missing(_))
    ));
    drop(engine);
    for secret in ["Tajná", "Skrytá", "Smazaný"] {
        assert_eq!(files_with(dir.path(), secret), [""; 0]);
    }
}

#[test]
fn erasing_a_file_leaves_the_content_another_one_shows() {
    let (_dir, mut engine) = example();
    engine.set_actor(actor(ActorKind::Human, "me"));
    let file = json!({"op": "create", "kind": "file", "data":
        {"title": "x", "hash": "a".repeat(64), "extension": "jpg"}});
    engine.apply(&ops(json!([file, file])), "x", false).unwrap();
    assert_eq!(engine.erase(id("F1"), false).unwrap().files, [].into());
    assert_eq!(engine.erase(id("F2"), false).unwrap().files.len(), 1);
}

#[test]
fn a_name_in_other_texts_is_kept_only_on_purpose() {
    let (_dir, mut engine) = example();
    engine.set_actor(actor(ActorKind::Human, "me"));
    // P3 and P4 have the same name.
    let people = (3..=30).map(|n| {
        let name = if n < 5 {
            "Eva Tajná".to_owned()
        } else {
            format!("Eva Nová {n}")
        };
        json!({"op": "create", "kind": "person", "data": {"name": name}})
    });
    engine.apply(&ops(people.collect()), "x", false).unwrap();
    // R1 calls P4 what they are called. The others are about P3, C1 in another case.
    let notes = json!([
        {"op": "update", "id": "P2", "set": {"note": "Son of eva tajna."}},
        {"op": "update", "id": "C1", "set": {"note": "Podle Evy Tajné."}},
        {"op": "update", "id": "R1", "add": {"people": [{"name": "Eva Tajná", "person": "P4"}]}}
    ]);
    engine
        .apply(&ops(notes), "Found the son of Eva Tajná", false)
        .unwrap();
    engine.set_actor(actor(ActorKind::Agent, "bot"));
    let suggest = json!([{"op": "update", "id": "P30", "set": {"name": "Eva"}}]);
    engine.apply(&ops(suggest), "x", false).unwrap();

    engine.set_actor(actor(ActorKind::Human, "me"));
    let before = engine.project().unwrap().export();
    let refused = engine.erase(id("P3"), false).unwrap_err();
    assert!(
        matches!(&refused, EngineError::Mentioned { in_text, .. } if *in_text == [id("P2"), id("C1")])
    );
    assert_eq!(engine.project().unwrap().export(), before);

    let erased = engine.erase(id("P3"), true).unwrap();
    assert_eq!(erased.mentioned_in, [id("P2"), id("C1")]);
    assert!(erased.cut.contains(&3) && erased.suggestions == 0);
    assert!(!engine.history_text(None, 10).unwrap().contains("Tajná"));
}

#[test]
fn erasing_is_complete_while_somebody_else_writes() {
    let (dir, mut engine) = example();
    engine.set_actor(actor(ActorKind::Human, "me"));
    let people = (3..=7).map(
        |n| json!({"op": "create", "kind": "person", "data": {"name": format!("Eva {n}. Tajná")}}),
    );
    engine.apply(&ops(people.collect()), "x", false).unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut other = Engine::open(dir.path(), actor(ActorKind::Agent, "busy")).unwrap();
            for n in 0.. {
                if done.load(Ordering::Relaxed) {
                    break;
                }
                let note = json!([{"op": "update", "id": "P2", "set": {"note": n.to_string()}}]);
                other.apply(&ops(note), "x", false).unwrap();
                // Not even a busy agent writes without a pause.
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let erased: Vec<_> = (3..=7)
            .map(|n| engine.erase(Id::new(Kind::Person, n), false))
            .collect();
        done.store(true, Ordering::Relaxed);
        for erased in erased {
            assert_eq!(erased.unwrap().unfinished, None);
        }
    });
    assert_eq!(files_with(dir.path(), "Tajná"), [""; 0]);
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
    assert_eq!(engine.history(Some(id("P2")), None, 10).unwrap(), []);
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

#[test]
fn a_program_can_do_as_much_as_its_token_says() {
    let (_dir, mut engine) = example();
    let rename = ops(json!([{"op": "update", "id": "P2", "set": {"name": "Václav Nowak"}}]));
    let new = ops(json!([{"op": "create", "kind": "person", "data": {"name": "Eva"}}]));
    assert!(matches!(
        engine.add_token("scraper", Scope::Write, None),
        Err(EngineError::PersonOnly(_))
    ));
    engine.set_actor(actor(ActorKind::Human, "me"));
    let mut secrets = Scope::ALL.map(|scope| engine.add_token("human", scope, Some(1)).unwrap().1);
    let sessions = secrets.each_ref().map(|s| engine.session(s).unwrap());

    let [read, suggest, write] = sessions;
    engine.act_as(read);
    assert!(engine.project().is_ok());
    assert!(matches!(
        engine.apply(&rename, "x", true),
        Err(EngineError::Limited("read"))
    ));

    engine.act_as(suggest);
    let applied = engine.apply(&new, "x", false).unwrap();
    assert!(applied.number.is_none() && applied.created.is_empty());
    assert_eq!(applied.suggested, Some((1, 1)));
    assert!(matches!(
        engine.undo(1),
        Err(EngineError::Limited("suggest"))
    ));

    // Its name does not make it a person.
    engine.act_as(write);
    assert!(engine.apply(&rename, "x", false).unwrap().number.is_some());
    assert_eq!(engine.actor().kind, ActorKind::Agent);
    for refused in [
        engine.accept(1, None).map(|_| ()),
        engine.revoke_token(1),
        engine.erase(id("P1"), false).map(|_| ()),
    ] {
        assert!(matches!(refused, Err(EngineError::PersonOnly(_))));
    }

    engine.set_actor(actor(ActorKind::Human, "me"));
    engine.revoke_token(3).unwrap();
    secrets[0].push('0');
    let expired = engine.add_token("old", Scope::Read, Some(0)).unwrap().1;
    for secret in [&secrets[0], &secrets[2], &expired] {
        assert!(matches!(
            engine.session(secret),
            Err(EngineError::UnknownToken)
        ));
    }
}

#[test]
fn agents_at_work_are_seen_and_people_are_not() {
    let (dir, mut engine) = example();
    engine.set_actor(actor(ActorKind::Agent, "../scout"));
    let part: pramen_core::Region = "0,0.5,1,0.1".parse().unwrap();
    let look = Look {
        scans: Some((12, 14)),
        regions: &[part],
    };
    engine.note(Act::Reading, &[id("S1")], look);
    engine.set_actor(actor(ActorKind::Human, "human"));
    engine.show_text(&[id("P1")]).unwrap();

    let working = engine.working();
    let names: Vec<_> = working.iter().map(|w| w.agent.as_str()).collect();
    assert_eq!(names, ["../scout", "tester"]);
    assert_eq!(working[0].ids, [id("S1")]);
    assert_eq!((working[0].scan, working[0].last), (Some(12), Some(14)));
    assert_eq!(working[0].regions, [part]);
    assert_eq!(working[1].act, Act::Writing);
    // Whatever an agent calls itself, it writes nowhere else.
    assert!(dir.path().join("working/---scout.json").is_file());

    let old = std::time::SystemTime::now() - std::time::Duration::from_mins(10);
    let file = std::fs::File::options()
        .write(true)
        .open(dir.path().join("working/tester.json"))
        .unwrap();
    file.set_modified(old).unwrap();
    assert_eq!(engine.working().len(), 1);

    engine.set_viewer(Viewer::Member {
        groups: std::collections::BTreeSet::new(),
    });
    assert_eq!(engine.working(), []);
}

#[test]
fn readers_do_not_get_in_each_others_way() {
    let (dir, mut engine) = example();
    let mut other = Engine::open(dir.path(), actor(ActorKind::Agent, "scout")).unwrap();
    assert_eq!(
        engine.reserve(id("S1"), 40..=60, 3).unwrap().scans,
        [40, 41, 42]
    );
    let theirs = other.reserve(id("S1"), 41..=60, 2).unwrap();
    assert_eq!(theirs.scans, [43, 44]);
    assert_eq!((theirs.busy[0].scan, &*theirs.busy[0].by), (41, "tester"));
    // The example was read for something else already, which is worth knowing but no reason to skip it.
    let text = other.reserve_text(id("S1"), 45..=45, 1).unwrap();
    assert!(
        text.contains("read before: 45-52 for other children"),
        "{text}"
    );

    let lookup = json!([{"op": "create", "kind": "lookup", "data": {
        "sought": "x", "outcome": "not_found", "source": "S1", "scans": [[40, 41]]
    }}]);
    engine.apply(&ops(lookup.clone()), "x", true).unwrap();
    assert!(
        other
            .reserve(id("S1"), 40..=42, 9)
            .unwrap()
            .scans
            .is_empty()
    );
    engine.apply(&ops(lookup), "x", false).unwrap();
    assert_eq!(other.reserve(id("S1"), 40..=42, 9).unwrap().scans, [40, 41]);
}

#[test]
fn agents_side_by_side_share_the_questions_and_see_what_is_there_twice() {
    let (dir, mut engine) = example();
    let mut other = Engine::open(dir.path(), actor(ActorKind::Agent, "scout")).unwrap();
    let asked = json!([{"op": "create", "kind": "question", "data": {"title": "Parents of Jan?"}}]);
    let first = engine.apply(&ops(asked.clone()), "x", false).unwrap();
    assert_eq!(first.alike, []);
    assert_eq!(engine.reserve_question(id("Q1")).unwrap(), None);
    assert_eq!(engine.reserve_question(id("Q1")).unwrap(), None);
    let taken = other.reserve_question(id("Q1")).unwrap().unwrap();
    assert_eq!(taken.by, "tester");
    let brief = other.brief_text().unwrap();
    assert!(brief.contains("[tester works on it]"), "{brief}");
    assert!(other.reserve_question(id("Q9")).is_err());
    assert!(other.reserve_question(id("P1")).is_err());

    let twice = json!([
        {"op": "create", "kind": "person", "data": {"name": "Johann", "variants": ["jan novak"]}},
        {"op": "create", "kind": "person", "data": {"name": "Jan Dvořák"}},
        {"op": "create", "kind": "source", "data": {"title": "x", "call_number": "12-3"}},
    ]);
    let applied = other.apply(&ops(twice), "x", true).unwrap();
    assert_eq!(applied.alike, [(id("P3"), id("P1")), (id("S2"), id("S1"))]);
    let applied = other.apply(&ops(asked), "x", false).unwrap();
    assert!(applied.text(false).contains("Q2 like Q1"));

    let done = json!([{"op": "update", "id": "Q1", "set": {"status": "abandoned"}}]);
    engine.apply(&ops(done), "x", false).unwrap();
    assert!(other.reserve_question(id("Q1")).is_err());
    let again = json!([{"op": "update", "id": "Q1", "set": {"status": "open"}}]);
    engine.apply(&ops(again), "x", false).unwrap();
    assert_eq!(other.reserve_question(id("Q1")).unwrap(), None);
}

#[test]
fn a_second_reading_does_not_know_the_first() {
    let (_dir, mut engine) = example();
    let task = engine.reserve_entries_text(3).unwrap();
    assert!(task.contains("R1 · birth"), "{task}");
    assert!(!task.contains("Novák") && !task.contains("Nowak"), "{task}");
    assert_eq!(engine.reserve_entries(3).unwrap(), []);

    let text = "Joannes, pater Wenceslaus Nowatny, patrinus Petrus Dworzak";
    let told = engine.compare_text(id("R1"), text).unwrap();
    assert!(
        told.contains("`Nowak` / `Nowatny` after `Wenceslaus`"),
        "{told}"
    );
    let findings = engine.check_text().unwrap();
    assert!(findings.contains("two readings differ"), "{findings}");
    // What is in dispute helps nobody with another word.
    let similar = engine.hints_text(id("S1"), None, "Nowag").unwrap();
    assert!(!similar.contains("Nowak"), "{similar}");
    let settle = json!([{"op": "update", "id": "R1", "set": {"readings": [
        {"by": "scout", "text": text, "settled": true}
    ]}}]);
    engine
        .apply(&ops(settle), "Looked again: Nowak", false)
        .unwrap();
    assert!(!engine.check_text().unwrap().contains("two readings"));

    let names = engine.hints_text(id("S1"), None, "").unwrap();
    assert!(names.contains("Dworzak 1×"), "{names}");
    let similar = engine.hints_text(id("S1"), Some(50), "Dworzack").unwrap();
    assert!(similar.contains("Dworzak 1× · R1 scan 49"), "{similar}");
    assert!(!similar.contains("Petrus"), "{similar}");
}
