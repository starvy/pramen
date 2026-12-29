//! The binary as a script uses it.

#![allow(clippy::unwrap_used)]

use std::{
    io::{BufRead as _, BufReader, Write as _},
    path::Path,
    process::{Command, Stdio},
};

use pramen_engine::guide;

/// Runs `pramen` and returns success, standard output and standard error.
fn pramen(dir: &Path, args: &[&str], input: &str) -> (bool, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pramen"))
        .args(args)
        .env_clear()
        .env("PRAMEN_PROJECT", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (out.status.success(), text(out.stdout), text(out.stderr))
}

#[test]
fn from_init_to_undo() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let photo = dir.join("mill.jpg");
    std::fs::write(&photo, "picture").unwrap();
    let photo = photo.to_str().unwrap();
    for (args, input, expected) in [
        (&["init", "--title", "Novák"][..], "", "created project"),
        (
            &["--agent", "apply", "-", "--reason", "Example"],
            guide::example(),
            "applied as #1",
        ),
        (&["root", "P1"], "", "starts from P1"),
        (&["brief"], "", "1 unreviewed change sets by agents"),
        (&["find", "Nowak", "Jan"], "", "P1 Jan Novák"),
        (&["locate", "S1", "94"], "", "scan 49 (seen)"),
        (&["review", "1"], "", "reviewed 1"),
        (&["export"], "", "\"root\": \"P1\""),
        (&["add", photo, "--title", "The mill"], "", "created: F1"),
        (
            &["add", photo, "--title", "Again"],
            "",
            "already there as F1",
        ),
        (&["undo", "2"], "", "undid #2 as #3"),
        (&["title", "Millers"], "", "called `Millers`"),
        (&["restore"], "", "up to #1"),
    ] {
        let (ok, out, err) = pramen(dir, args, input);
        assert!(ok && out.contains(expected), "{args:?}: {out}{err}");
    }
}

#[test]
fn errors_go_to_stderr_with_advice() {
    let dir = tempfile::tempdir().unwrap();
    let (ok, out, err) = pramen(dir.path(), &["brief"], "");
    assert!(
        !ok && out.is_empty() && err.contains("pramen init"),
        "{err}"
    );
    pramen(dir.path(), &["init", "--title", "x"], "");
    let (ok, _, err) = pramen(dir.path(), &["apply", "-", "--reason", "x"], "[{}]");
    assert!(!ok && err.contains("pramen guide"), "{err}");
}

#[test]
fn going_back_to_a_copy_is_up_to_a_person() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    pramen(dir, &["init", "--title", "x"], "");
    let apply = ["apply", "-", "--reason", "Example"];
    pramen(dir, &apply, guide::example());
    let person = r#"[{"op": "create", "kind": "person", "data": {"name": "Eva"}}]"#;
    pramen(dir, &apply, person);
    let (_, copies, _) = pramen(dir, &["restore"], "");
    let copy = copies.split_whitespace().next().unwrap();

    let (ok, _, err) = pramen(dir, &["--agent", "restore", copy], "");
    assert!(!ok && err.contains("by a person"), "{err}");
    let (ok, out, err) = pramen(dir, &["restore", copy], "");
    assert!(ok && out.contains("kept as replaced-"), "{out}{err}");
    let (_, history, _) = pramen(dir, &["history"], "");
    assert!(
        history.contains("#1") && !history.contains("#2"),
        "{history}"
    );
}

/// From another program, into a project, and out again with the picture.
#[test]
fn gedcom_in_and_out() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    let file = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
    std::fs::write(file("secret.txt"), "x").unwrap();
    std::fs::create_dir(file("tree")).unwrap();
    // A photograph as a camera writes it, with a comment behind the first marker.
    let mut photo = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(20, 10)
        .write_to(&mut photo, image::ImageFormat::Jpeg)
        .unwrap();
    let mut photo = photo.into_inner();
    photo.splice(2..2, *b"\xff\xfe\x00\x0ctaken here");
    std::fs::write(file("tree/mill.jpg"), &photo).unwrap();
    let text = "0 HEAD\n1 SOUR Trees\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Jan /Novák/\n1 DEAT\n2 DATE 1850\n\
                1 OBJE\n2 FILE C:\\Trees\\mill.jpg\n1 OBJE\n2 FILE ../secret.txt\n\
                0 @I2@ INDI\n1 NAME Karel /Novák/\n1 BIRT\n2 DATE 1990\n0 TRLR\n";
    std::fs::write(file("tree/novak.ged"), text).unwrap();
    let (tree, archive) = (file("tree/novak.ged"), file("out.gdz"));

    let run = |args: &[&str]| pramen(&project, args, "");
    assert!(run(&["init", "--title", "Novák"]).0);
    let (_, out, _) = run(&["import", &tree, "--dry-run"]);
    assert!(
        out.contains("2 people") && out.contains("nothing stored"),
        "{out}"
    );
    assert!(!project.join("media").exists());
    let (ok, out, error) = run(&["import", &tree]);
    assert!(
        ok && out.contains("applied as #1") && out.contains("../secret.txt"),
        "{out}{error}"
    );
    let (ok, _, error) = run(&["import", &tree]);
    assert!(
        !ok && error.contains("imported before, as source S1"),
        "{error}"
    );
    let (_, out, _) = run(&["history"]);
    assert!(out.contains("import"), "{out}");

    let publish = r#"[{"op": "update", "id": "F1", "set": {"visible_to": ["public"]}}]"#;
    let (ok, _, error) = pramen(
        &project,
        &["apply", "-", "--reason", "Our own photo"],
        publish,
    );
    assert!(ok, "{error}");
    let (ok, out, error) = run(&["export", "--gedcom", &archive]);
    assert!(
        ok && out.contains("1 people who may be living")
            && out.contains("reason: 1 person, 1 claim\n")
            && out.contains("1 file"),
        "{out}{error}"
    );
    let told = |archive: &str| {
        let bytes = std::fs::read(archive).unwrap();
        bytes.windows(10).any(|part| part == b"taken here")
    };
    assert!(!told(&archive));
    let full = file("all.gdz");
    assert!(run(&["export", "--gedcom", &full, "--everything"]).0 && told(&full));
    let (ok, _, error) = run(&["export", "--gedcom", &archive]);
    assert!(!ok && error.contains("exists"), "{error}");
    let copy = dir.path().join("copy");
    pramen(&copy, &["init", "--title", "Copy"], "");
    let (ok, out, error) = pramen(&copy, &["import", &archive], "");
    assert!(ok && out.contains("1 file"), "{out}{error}");
    let (_, out, _) = pramen(&copy, &["export"], "");
    assert!(out.contains("Jan Novák") && !out.contains("Karel"), "{out}");

    let everything = file("all.ged");
    let (_, out, _) = run(&[
        "export",
        "--gedcom",
        &everything,
        "--version",
        "5.5.1",
        "--everything",
    ]);
    assert!(out.contains("WARNING"), "{out}");
    let text = std::fs::read_to_string(&everything).unwrap();
    assert!(
        text.contains("Karel") && text.contains("2 VERS 5.5.1"),
        "{text}"
    );
}

/// With the link an agent could act as the person whose edits it must not touch.
#[test]
fn an_agent_does_not_get_the_link_that_signs_in_the_owner() {
    let dir = tempfile::tempdir().unwrap();
    assert!(pramen(dir.path(), &["init", "--title", "Novák"], "").0);
    let told = |agent: &[&str]| {
        let mut server = Command::new(env!("CARGO_BIN_EXE_pramen"))
            .args(agent)
            .args(["serve", "--port", "0"])
            .env_clear()
            .env("PRAMEN_PROJECT", dir.path())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(server.stdout.take().unwrap()).lines();
        let told: Vec<String> = lines
            .map(Result::unwrap)
            .take_while(|line| !line.contains("Ctrl+C"))
            .collect();
        server.kill().unwrap();
        server.wait().unwrap();
        told.join("\n")
    };
    assert!(told(&[]).contains("?key="));
    let agent = told(&["--agent"]);
    assert!(
        agent.contains("http://") && !agent.contains("key="),
        "{agent}"
    );
}
