//! What ends up in the folder of a website, read back from disk.

#![allow(clippy::unwrap_used)]

use std::fs;

use pramen_core::{Actor, ActorKind, Id, Op};
use pramen_engine::Engine;
use pramen_media::Media;
use pramen_site::{Entries, FORMAT, SiteError, Template, Written, create, update};
use serde_json::{Value, json};
use tempfile::TempDir;

fn id(s: &str) -> Id {
    s.parse().unwrap()
}

fn owner() -> Actor {
    Actor {
        kind: ActorKind::Human,
        name: "Eva".to_owned(),
    }
}

fn open(project: &TempDir) -> Engine {
    Engine::open(project.path(), owner()).unwrap()
}

fn apply(project: &TempDir, ops: Value) {
    let ops: Vec<Op> = serde_json::from_value(ops).unwrap();
    open(project).apply(&ops, "test", false).unwrap();
}

fn allow(project: &TempDir, entity: &str, groups: &Value) {
    apply(
        project,
        json!([{"op": "update", "id": entity, "set": {"visible_to": groups}}]),
    );
}

fn photo(project: &TempDir, shade: u8, title: &str, person: &str, groups: &Value) -> Value {
    let path = project.path().join("new.jpg");
    image::GrayImage::from_pixel(1200, 40, image::Luma([shade]))
        .save(&path)
        .unwrap();
    let stored = Media::of_project(project.path()).add(&path).unwrap();
    json!({"op": "create", "kind": "file", "data": {
        "title": title, "hash": stored.hash, "extension": stored.extension,
        "people": [{"person": person}], "visible_to": groups,
    }})
}

/// Karel Tajný is alive, his father Josef Novák is not. Whatever must not get out says `tajn`.
fn family() -> TempDir {
    let project = tempfile::tempdir().unwrap();
    Engine::create(project.path(), "Family of Karel Tajný", owner()).unwrap();
    apply(
        &project,
        json!([
            {"op": "create", "kind": "person", "ref": "$karel", "data": {"name": "Karel Tajný", "sex": "male", "note": "tajné"}},
            {"op": "create", "kind": "person", "ref": "$josef", "data": {"name": "Josef Novák", "sex": "male", "note": "Father of Karel Tajný."}},
            {"op": "create", "kind": "source", "ref": "$book", "data": {"title": "Deaths, Lhota", "url": "javascript:alert(1)"}},
            {"op": "create", "kind": "record", "ref": "$death", "data": {"source": "$book", "kind": "death", "title": "Death of Josef Novák", "date": "1970", "parts": [{"scan": 1}], "url": "https://archive.example/1"}},
            {"op": "create", "kind": "record", "ref": "$birth", "data": {"source": "$book", "kind": "birth", "title": "tajné", "people": [{"name": "Karel", "person": "$karel"}], "parts": [{"scan": 1}], "visible_to": ["public"]}},
            {"op": "create", "kind": "claim", "data": {"person": "$josef", "kind": "death", "date": "1970", "certainty": "certain", "records": ["$death"]}},
            {"op": "create", "kind": "claim", "data": {"person": "$karel", "kind": "birth", "date": "1961-07-08", "certainty": "certain", "records": ["$birth"], "value": "tajné"}},
            {"op": "create", "kind": "claim", "data": {"person": "$karel", "kind": "parent", "other": "$josef", "certainty": "certain", "records": ["$birth"], "note": "tajné"}},
            {"op": "create", "kind": "story", "data": {"title": "Josef", "text": "He died in 1970 [$death]."}},
            {"op": "create", "kind": "story", "data": {"title": "tajné", "text": "Only for me.", "visible_to": []}},
            {"op": "create", "kind": "story", "data": {"title": "tajné too", "text": "I met Karel Tajný."}}
        ]),
    );
    let photos = json!([
        photo(&project, 50, "Josef", "P2", &json!(["public"])),
        photo(&project, 100, "tajné: not allowed", "P2", &json!(null)),
        photo(&project, 150, "tajné: Karel", "P1", &json!(["public"])),
    ]);
    apply(&project, photos);
    let scans = project.path().join("media/scans/S1");
    fs::create_dir_all(&scans).unwrap();
    fs::rename(project.path().join("new.jpg"), scans.join("0001.jpg")).unwrap();
    open(&project).set_root(id("P1")).unwrap();
    project
}

#[test]
fn the_owner_is_told_where_the_living_may_be_named() {
    let project = tempfile::tempdir().unwrap();
    Engine::create(project.path(), "Hana's family", owner()).unwrap();
    apply(
        &project,
        json!([
            {"op": "create", "kind": "person", "data": {"name": "Hana Dvořáková"}},
            {"op": "create", "kind": "person", "data": {"name": "Josef Novák", "living": false, "note": "Told by Hana."}},
            {"op": "create", "kind": "person", "data": {"name": "Hana Nováková", "living": false}},
            {"op": "create", "kind": "source", "data": {"title": "Papers of Mrs. Dvořáková"}},
            {"op": "create", "kind": "source", "data": {"title": "Register of Hana Nováková"}},
            {"op": "create", "kind": "story", "data": {"title": "Josef", "text": "I heard it from Hanou."}}
        ]),
    );
    let report = pramen_site::report(&mut open(&project), 2026).unwrap();
    let (_, read) = report.split_once("READ THESE").unwrap();
    let places: Vec<&str> = read.lines().skip(1).take(5).map(str::trim).collect();
    assert_eq!(
        places[..4],
        [
            "the title of the project `Hana`",
            "P2 `Hana`",
            "S1 `Dvořáková`",
            "T1 `Hanou`"
        ],
        "{report}"
    );
}

fn website(project: &TempDir) -> (TempDir, Written) {
    let site = tempfile::tempdir().unwrap();
    let template = Template::find("default").unwrap();
    let written = create(open(project), site.path(), &template, Entries::Permitted).unwrap();
    (site, written)
}

/// Names of the pictures of a website.
fn media(site: &TempDir) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(site.path().join("public/media"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// All data of a website as one text.
fn data(site: &TempDir) -> String {
    let mut files: Vec<_> = fs::read_dir(site.path().join("data"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    files
        .iter()
        .map(|f| fs::read_to_string(f).unwrap())
        .collect()
}

#[test]
fn nothing_about_the_living_or_the_hidden_is_written() {
    let (site, written) = website(&family());
    assert!(written.missing.is_empty(), "{:?}", written.missing);
    assert_eq!(
        (written.people, written.records, written.stories),
        (1, 1, 1)
    );

    let text = data(&site);
    for hidden in ["ajn", "Karel", "1961", "\"P1", "R2", "T2", "T3", "F2", "F3"] {
        assert!(!text.contains(hidden), "`{hidden}` got out: {text}");
    }
    // Nor is an address that would run as a script.
    assert!(!text.contains("javascript") && text.contains("https://archive.example/1"));
    let people = fs::read_to_string(site.path().join("data/people.json")).unwrap();
    let people: Vec<Value> = serde_json::from_str(&people).unwrap();
    assert_eq!(
        people[0],
        json!({"id": "living-1", "living": true, "parents": [{"person": "P2"}]})
    );
    // The scan of a visible record needs permission too.
    assert_eq!(media(&site), ["f1-small.jpg", "f1.jpg"]);
}

#[test]
fn proof_that_the_family_keeps_is_only_said_to_be_there() {
    let project = family();
    let letter = photo(&project, 200, "tajné letter", "P2", &json!(["family"]));
    let undecided = photo(&project, 220, "tajné: not decided", "P2", &json!(null));
    apply(&project, json!([letter, undecided]));
    apply(
        &project,
        json!([
            {"op": "create", "kind": "source", "ref": "$chest", "data": {"title": "tajné papers", "repository": "tajné attic"}},
            {"op": "create", "kind": "record", "ref": "$letter", "data": {"source": "$chest", "kind": "letter", "title": "tajné", "date": "1850", "transcription": "tajné", "parts": [{"file": "F4", "region": "0,0,1,0.5"}]}},
            {"op": "create", "kind": "record", "ref": "$page", "data": {"source": "S1", "kind": "death", "title": "Another page", "date": "1970", "parts": [{"file": "F5"}]}},
            {"op": "create", "kind": "claim", "data": {"person": "P2", "kind": "occupation", "value": "smith", "certainty": "certain", "records": ["$letter"], "note": "He says so [$letter]."}},
            {"op": "create", "kind": "claim", "data": {"person": "P2", "kind": "residence", "house": "7", "certainty": "certain", "records": ["$letter", "$page"]}},
            {"op": "create", "kind": "claim", "data": {"person": "P1", "kind": "occupation", "value": "tajné", "certainty": "certain", "records": ["$letter"]}}
        ]),
    );
    // Also when the images of all old records are shown.
    let site = tempfile::tempdir().unwrap();
    let template = Template::find("default").unwrap();
    create(open(&project), site.path(), &template, Entries::AllOld).unwrap();
    let text = data(&site);
    for hidden in ["ajn", "R3", "F4", "F5", "S2", "1850"] {
        assert!(!text.contains(hidden), "`{hidden}` got out: {text}");
    }
    assert_eq!(media(&site), ["f1-small.jpg", "f1.jpg"]);
    let claims = fs::read_to_string(site.path().join("data/claims.json")).unwrap();
    let claims: Vec<Value> = serde_json::from_str(&claims).unwrap();
    let kept = |claim: &&Value| claim["kept"] == json!(true);
    let kept: Vec<&Value> = claims.iter().filter(kept).collect();
    assert_eq!(kept.len(), 1, "{claims:?}");
    assert_eq!(
        (&kept[0]["value"], kept[0].get("records")),
        (&json!("smith"), None)
    );
}

#[test]
fn the_map_does_not_tell_where_the_living_were() {
    let project = family();
    apply(
        &project,
        json!([
            {"op": "create", "kind": "place", "ref": "$lhota", "data": {"name": "Lhota", "at": [50.1, 15.9]}},
            {"op": "create", "kind": "place", "ref": "$far", "data": {"name": "Daleko", "at": [40.7, -74.0]}},
            {"op": "update", "id": "C1", "set": {"place": "$lhota"}},
            {"op": "update", "id": "C2", "set": {"place": "$far"}}
        ]),
    );
    let sheet = |image: &str, x: f64, width: f64| json!({"image": image, "x": x, "y": -1e5, "width": width, "height": 2e5});
    let folder = project.path().join("map");
    fs::create_dir(&folder).unwrap();
    let [x, y] = pramen_core::geo::project([50.1, 15.9]);
    let sheets = [
        sheet("sheet-0.jpg", -1e5, 2e5),
        sheet("sheet-1.jpg", -10.0, 20.0),
        sheet("sheet-2.jpg", -7e4, 1e4),
    ];
    let land = json!({"format": 1, "origin": [x, y], "sheets": sheets, "rivers": [], "towns": [{"name": "New York", "x": -65500, "y": 0, "rank": 0}]});
    fs::write(folder.join("map.json"), land.to_string()).unwrap();
    for n in 0..3 {
        fs::write(folder.join(format!("sheet-{n}.jpg")), "").unwrap();
    }

    let (site, _) = website(&project);
    let read = |name: &str| fs::read_to_string(site.path().join("data").join(name)).unwrap();
    // The father was where Karel was born, but that would tell where Karel was born.
    let journey: Value = serde_json::from_str(&read("journey.json")).unwrap();
    assert_eq!(
        journey["stays"],
        json!([{"person": "P2", "place": "G1", "from": 1970, "to": 1970}])
    );
    let land = read("land.json");
    assert!(
        land.contains("sheet-1.jpg") && !land.contains("York"),
        "{land}"
    );
    let drawings = fs::read_dir(site.path().join("public/media/map")).unwrap();
    assert_eq!(drawings.count(), 1);
}

#[test]
fn an_update_takes_back_pictures_and_leaves_the_template_alone() {
    let project = family();
    allow(&project, "R1", &json!(["public"]));
    let (site, _) = website(&project);
    assert_eq!(
        media(&site),
        ["f1-small.jpg", "f1.jpg", "r1-1-small.jpg", "r1-1.jpg"]
    );

    let style = site.path().join("src/styles/base.css");
    let removed = site.path().join("src/pages/about.astro");
    fs::write(&style, "body { color: red }").unwrap();
    fs::remove_file(&removed).unwrap();
    allow(&project, "F1", &json!(null));
    allow(&project, "R1", &json!(null));
    update(open(&project), site.path(), Entries::Permitted).unwrap();
    assert!(media(&site).is_empty());
    assert_eq!(fs::read_to_string(&style).unwrap(), "body { color: red }");
    assert!(!removed.exists());
}

#[test]
fn a_template_that_cannot_read_the_data_is_refused() {
    let project = family();
    let (site, _) = website(&project);
    let before = data(&site);
    let manifest = json!({"name": "old", "formats": [FORMAT + 1]}).to_string();
    fs::write(site.path().join("template.json"), manifest).unwrap();
    apply(
        &project,
        json!([{"op": "update", "id": "T1", "set": {"title": "Another"}}]),
    );

    let refused = update(open(&project), site.path(), Entries::Permitted).unwrap_err();
    assert!(matches!(refused, SiteError::Format { .. }), "{refused}");
    assert_eq!(data(&site), before);

    let new = project.path().join("site");
    let old = Template::find(site.path().to_str().unwrap()).unwrap();
    assert!(create(open(&project), &new, &old, Entries::Permitted).is_err());
    assert!(!new.exists());
}

#[test]
fn cut_outs_are_shown_together_only_if_they_are_older_than_anybody_living() {
    let project = family();
    apply(
        &project,
        json!([photo(
            &project,
            200,
            "Cut from the register",
            "P2",
            &json!(null)
        )]),
    );
    fs::remove_file(project.path().join("new.jpg")).unwrap();
    let old = |title: &str, part: Value| json!({"op": "create", "kind": "record", "data": {"source": "S1", "kind": "birth", "title": title, "date": "1801", "parts": [part]}});
    apply(
        &project,
        json!([
            old("Entry", json!({"scan": 1, "region": "0,0,0.5,1"})),
            old("Whole page", json!({"scan": 1})),
            old("File", json!({"file": "F4"})),
            {"op": "create", "kind": "record", "data": {"source": "S1", "kind": "death", "title": "Too new", "date": "1950", "parts": [{"scan": 1, "region": "0,0,0.5,1"}]}},
        ]),
    );
    let (site, _) = website(&project);
    assert_eq!(media(&site), ["f1-small.jpg", "f1.jpg"]);
    update(open(&project), site.path(), Entries::AllOld).unwrap();
    // Neither the photograph nobody allowed (F2) nor the file by itself.
    assert_eq!(
        media(&site),
        [
            "f1-small.jpg",
            "f1.jpg",
            "r3-1-small.jpg",
            "r3-1.jpg",
            "r5-1-small.jpg",
            "r5-1.jpg"
        ]
    );
}
