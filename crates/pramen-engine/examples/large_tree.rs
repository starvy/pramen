//! How fast is a large tree? Builds an invented one in a temporary folder and times what people wait for.
//!
//! `cargo run --release -p pramen-engine --example large_tree -- 50000`

use std::{error::Error, time::Instant};

use pramen_core::{Actor, ActorKind, Id, Kind, Op, Viewer};
use pramen_engine::Engine;
use serde_json::json;

const NAMES: [&str; 6] = ["Jan", "Eva", "Karel", "Anna", "Petr", "Marie"];
const SURNAMES: [&str; 8] = [
    "Novák", "Dvořák", "Černý", "Smith", "Müller", "Rossi", "Kowalski", "Ito",
];

fn main() -> Result<(), Box<dyn Error>> {
    let people: u32 = std::env::args().nth(1).map_or(Ok(50_000), |n| n.parse())?;
    let dir = tempfile::tempdir()?;
    let actor = Actor {
        kind: ActorKind::Import,
        name: "large_tree".to_owned(),
    };
    let mut engine = Engine::create(dir.path(), "Large tree", actor.clone())?;
    let ops = tree(people)?;
    timed("import", || engine.apply(&ops, "Invented", false))?;
    engine.set_root(Id::new(Kind::Person, 1))?;
    drop(engine);

    let mut engine = Engine::open(dir.path(), actor)?;
    timed("brief, file not in memory yet", || engine.brief_text())?;
    timed("brief", || engine.brief_text())?;
    let middle = Id::new(Kind::Person, people / 2);
    timed("show a person", || engine.show_text(&[middle]))?;
    timed("find", || engine.find_text("Nowak 1700", None, 20))?;
    let ops: Vec<Op> = serde_json::from_value(json!([
        {"op": "update", "id": middle, "set": {"note": "x"}}
    ]))?;
    timed("first change, with the daily backup", || {
        engine.apply(&ops, "Note", false)
    })?;
    let ops: Vec<Op> = serde_json::from_value(json!([
        {"op": "update", "id": middle, "set": {"note": "y"}}
    ]))?;
    timed("another change", || engine.apply(&ops, "Note", false))?;
    let project = engine.project()?;
    timed("export for the browser", || {
        serde_json::to_vec(&project.export())
    })?;
    drop(project);
    engine.set_viewer(Viewer::Member { groups: [].into() });
    timed("show a person to a member", || engine.show_text(&[middle]))?;
    let size = std::fs::metadata(dir.path().join("pramen.db"))?.len();
    println!("file: {} MB", size / 1_000_000);
    Ok(())
}

fn timed<T, E>(what: &str, work: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    let start = Instant::now();
    let result = work();
    println!("{what}: {:.0?}", start.elapsed());
    result
}

/// Everybody has two parents until the people run out, so person n has the parents 2n and 2n + 1.
fn tree(people: u32) -> Result<Vec<Op>, serde_json::Error> {
    let mut ops = vec![json!({"op": "create", "kind": "source", "data": {"title": "Register"}})];
    for n in 1..=people {
        let i = n as usize;
        let born = 2000_u32.saturating_sub(28 * n.ilog2()).max(1200);
        let name = format!("{} {}", NAMES[i % 6], SURNAMES[i % 8]);
        let record = format!("R{n}");
        let sex = if n % 2 == 0 { "male" } else { "female" };
        ops.push(json!({"op": "create", "kind": "record", "data": {"source": "S1", "kind": "birth",
            "title": format!("Baptism of {name}"), "transcription": "Infans baptizatus est, patrini ex eadem villa"}}));
        ops.push(json!({"op": "create", "kind": "person", "data": {"name": name, "sex": sex}}));
        ops.push(json!({"op": "create", "kind": "claim", "data": {"person": format!("P{n}"), "kind": "birth",
            "date": born.to_string(), "certainty": "certain", "records": [record]}}));
        for parent in [2 * n, 2 * n + 1] {
            if parent <= people {
                ops.push(json!({"op": "create", "kind": "claim", "data": {"person": format!("P{n}"),
                    "kind": "parent", "other": format!("P{parent}"), "certainty": "certain", "records": [record]}}));
            }
        }
    }
    serde_json::from_value(serde_json::Value::Array(ops))
}
