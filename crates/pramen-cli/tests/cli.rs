//! The binary as a script uses it.

#![allow(clippy::unwrap_used)]

use std::{
    io::Write as _,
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
