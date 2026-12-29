//! The HTTP interface as a browser sees it.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use futures::StreamExt as _;
use pramen_core::{Actor, ActorKind, Op};
use pramen_engine::{Engine, guide};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::watch;
use tower::ServiceExt as _;

fn agent() -> Actor {
    Actor {
        kind: ActorKind::Agent,
        name: "tester".to_owned(),
    }
}

struct Site {
    dir: TempDir,
    router: Router,
    _stop: watch::Sender<bool>,
}

fn site() -> Site {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::create(dir.path(), "Novák", agent()).unwrap();
    let ops: Vec<Op> = serde_json::from_str(guide::example()).unwrap();
    engine.apply(&ops, "Example", false).unwrap();
    let scans = dir.path().join("media/scans/S1");
    std::fs::create_dir_all(&scans).unwrap();
    image::RgbImage::new(200, 100)
        .save(scans.join("0049.jpg"))
        .unwrap();
    serve(dir, engine)
}

fn serve(dir: TempDir, engine: Engine) -> Site {
    let (stop, stopped) = watch::channel(false);
    Site {
        router: pramen_server::router(engine, stopped).unwrap(),
        dir,
        _stop: stop,
    }
}

async fn send(
    site: &Site,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, String) {
    send_body(site, method, uri, headers, Body::empty()).await
}

async fn send_body(
    site: &Site,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: Body,
) -> (StatusCode, String) {
    let mut request = Request::builder().method(method).uri(uri);
    if !headers.iter().any(|(name, _)| *name == "host") {
        request = request.header("host", "localhost:4777");
    }
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = site
        .router
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    (status, String::from_utf8_lossy(&body).into_owned())
}

#[tokio::test]
async fn serves_project_changes_and_media() {
    let site = site();
    let (status, body) = send(&site, "GET", "/api/project", &[]).await;
    let project: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(project["entities"]["P1"]["name"], "Jan Novák");
    let (_, body) = send(&site, "GET", "/api/changes?limit=5", &[]).await;
    let changes: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(changes[0]["actor"]["kind"], "agent");
    assert_eq!(changes[0]["ids"][0], "S1");
    for uri in ["/media/scans/S1/49", "/media/records/R1/0?side=100"] {
        assert_eq!(
            send(&site, "GET", uri, &[]).await.0,
            StatusCode::OK,
            "{uri}"
        );
    }
    for uri in [
        "/media/scans/S1/50",
        "/media/records/R1/1",
        "/media/files/F1",
    ] {
        assert_eq!(
            send(&site, "GET", uri, &[]).await.0,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
}

#[tokio::test]
async fn never_serves_files_outside_media() {
    let site = site();
    for uri in [
        "/media/../pramen.db",
        "/media/%2e%2e/pramen.db",
        "/media/..%2fpramen.db",
        "/pramen.db",
    ] {
        assert_ne!(
            send(&site, "GET", uri, &[]).await.0,
            StatusCode::OK,
            "{uri}"
        );
    }
}

/// Sends JSON the way the web app does.
async fn post(site: &Site, uri: &str, body: Value) -> (StatusCode, Value) {
    let ours = [("x-pramen", "1"), ("content-type", "application/json")];
    let (status, text) = send_body(site, "POST", uri, &ours, body.to_string().into()).await;
    (status, serde_json::from_str(&text).unwrap_or_default())
}

async fn name_of_jan(site: &Site) -> String {
    let (_, body) = send(site, "GET", "/api/project", &[]).await;
    let project: Value = serde_json::from_str(&body).unwrap();
    project["entities"]["P1"]["name"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn no_other_website_can_write() {
    let site = site();
    let json = ("content-type", "application/json");
    let ours = ("x-pramen", "1");
    let body = json!({
        "ops": [{"op": "update", "id": "P1", "set": {"name": "Evil"}}],
        "reason": "x", "seen": {"P1": 1}
    });
    let attacks: [(&str, &[(&str, &str)]); 6] = [
        ("a form", &[("content-type", "text/plain")]),
        ("a script without our header", &[json]),
        (
            "a rebound name",
            &[json, ours, ("host", "evil.example:4777")],
        ),
        (
            "another origin",
            &[json, ours, ("origin", "https://evil.example")],
        ),
        (
            "a look-alike",
            &[json, ours, ("origin", "http://localhost.evil.example")],
        ),
        ("a sandboxed frame", &[json, ours, ("origin", "null")]),
    ];
    for (what, headers) in attacks {
        for uri in ["/api/apply", "/api/files?title=x", "/api/changes/1/undo"] {
            let body = body.to_string().into();
            let (status, _) = send_body(&site, "POST", uri, headers, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{what}: {uri}");
        }
    }
    // The question a browser asks first gets no permission either.
    let asks = [
        ("origin", "https://evil.example"),
        ("access-control-request-method", "POST"),
        ("access-control-request-headers", "x-pramen"),
    ];
    let status = send(&site, "OPTIONS", "/api/apply", &asks).await.0;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(name_of_jan(&site).await, "Jan Novák");
    let own = [json, ours, ("origin", "http://localhost:4777")];
    let status = send_body(&site, "POST", "/api/apply", &own, body.to_string().into())
        .await
        .0;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn an_edit_made_on_an_old_copy_is_refused() {
    let site = site();
    let rename = |name: &str, seen: Value| {
        json!({
            "ops": [{"op": "update", "id": "P1", "set": {"name": name}}],
            "reason": "Correct the name", "seen": seen
        })
    };
    let first = post(&site, "/api/apply", rename("Jan Nowak", json!({"P1": 1}))).await;
    assert_eq!((first.0, &first.1["number"]), (StatusCode::OK, &json!(2)));
    let second = post(&site, "/api/apply", rename("Johann", json!({"P1": 1}))).await;
    assert_eq!(second.0, StatusCode::CONFLICT);
    assert_eq!(second.1["conflict"], json!({"id": "P1", "by": 2}));
    // Not saying what was seen is no way around it, and neither is deleting.
    let blind = post(&site, "/api/apply", rename("Johann", json!({}))).await;
    assert_eq!(blind.0, StatusCode::CONFLICT);
    let delete = json!({"ops": [{"op": "delete", "id": "C1"}], "reason": "x", "seen": {"C1": 9}});
    assert_eq!(
        post(&site, "/api/apply", delete).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(name_of_jan(&site).await, "Jan Nowak");

    assert_eq!(
        post(&site, "/api/changes/2/undo", json!(null)).await.0,
        StatusCode::OK
    );
    assert_eq!(name_of_jan(&site).await, "Jan Novák");
    let again = post(&site, "/api/changes/2/undo", json!(null)).await;
    assert_eq!(
        (again.0, &again.1["conflict"]["by"]),
        (StatusCode::CONFLICT, &json!(3))
    );
}

#[tokio::test]
async fn a_person_decides_about_suggestions() {
    let site = site();
    let edit = json!({
        "ops": [{"op": "update", "id": "P1", "set": {"name": "Jan Novák", "note": "The miller"}}],
        "reason": "x", "seen": {"P1": 1}
    });
    post(&site, "/api/apply", edit).await;
    let mut other = Engine::open(site.dir.path(), agent()).unwrap();
    for note in ["A baker", "A smith"] {
        let ops = json!([{"op": "update", "id": "P1", "set": {"note": note}}]);
        let ops: Vec<Op> = serde_json::from_value(ops).unwrap();
        other.apply(&ops, "Read the tax list", false).unwrap();
    }
    let (_, body) = send(&site, "GET", "/api/suggestions", &[]).await;
    let waiting: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(waiting.as_array().unwrap().len(), 2);
    let old = post(&site, "/api/suggestions/1/accept", json!({"P1": 1})).await;
    assert_eq!(old.0, StatusCode::CONFLICT);
    // Accepting one does not stand in the way of the next.
    let accept = post(&site, "/api/suggestions/1/accept", json!({"P1": 2})).await;
    assert_eq!(accept.0, StatusCode::OK);
    let accept = post(&site, "/api/suggestions/2/accept", json!({"P1": 3})).await;
    assert_eq!(accept.0, StatusCode::OK);
    let gone = post(&site, "/api/suggestions/2/decline", json!(null)).await;
    assert_eq!(gone.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn takes_pictures_by_their_content_and_once() {
    let site = site();
    let ours = [("x-pramen", "1")];
    let upload =
        |uri: &'static str, content: Vec<u8>| send_body(&site, "POST", uri, &ours, content.into());
    let page = b"<html><script>alert(1)</script>".to_vec();
    let (status, _) = upload("/api/files?title=photo.jpg", page).await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let large = vec![0xff; 64 * 1024 * 1024 + 1];
    let (status, _) = upload("/api/files?title=x", large).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);

    let mut photo = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(20, 10)
        .write_to(&mut photo, image::ImageFormat::Jpeg)
        .unwrap();
    let photo = photo.into_inner();
    let (status, body) = upload("/api/files?title=The%20mill&person=P1", photo.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, r#"{"number":2,"id":"F1"}"#);
    let (_, body) = upload("/api/files?title=Again&person=P1", photo).await;
    assert_eq!(body, r#"{"number":null,"id":"F1"}"#);
    let picture = send(&site, "GET", "/media/files/F1", &[]).await.0;
    assert_eq!(picture, StatusCode::OK);
    let left: Vec<_> = std::fs::read_dir(site.dir.path().join("media"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|name| name.to_string_lossy().starts_with('.'))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[tokio::test]
async fn the_first_entry_can_be_taken_back() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::create(dir.path(), "Novák", agent()).unwrap();
    let site = serve(dir, engine);
    let create = json!({
        "ops": [{"op": "create", "kind": "person", "data": {"name": "Eva Nováková"}}],
        "reason": "First entry"
    });
    let created = post(&site, "/api/apply", create).await.1;
    assert_eq!(created["created"], json!([[null, "P1"]]));
    assert_eq!(
        post(&site, "/api/root/P1", json!(null)).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        post(&site, "/api/changes/1/undo", json!(null)).await.0,
        StatusCode::OK
    );
    let (_, body) = send(&site, "GET", "/api/project", &[]).await;
    assert_eq!(body, r#"{"title":"Novák","entities":{}}"#);
}

#[tokio::test]
async fn refuses_other_websites() {
    let site = site();
    let evil = [("host", "evil.example")];
    assert_eq!(
        send(&site, "GET", "/api/project", &evil).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(&site, "POST", "/api/review", &[]).await.0,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn reviews_a_change() {
    let site = site();
    let review = async |number: u32| post(&site, "/api/review", json!([number])).await.0;
    assert_eq!(review(1).await, StatusCode::NO_CONTENT);
    assert_eq!(review(9).await, StatusCode::NOT_FOUND);
    assert!(
        send(&site, "GET", "/api/changes", &[])
            .await
            .1
            .contains("reviewed_at")
    );
}

#[tokio::test]
async fn announces_changes_made_by_another_process() {
    let site = site();
    let request = Request::builder()
        .uri("/api/events")
        .header("host", "127.0.0.1")
        .body(Body::empty());
    let response = site.router.clone().oneshot(request.unwrap()).await.unwrap();
    let mut events = response.into_body().into_data_stream();
    let mut other = Engine::open(site.dir.path(), agent()).unwrap();
    let ops: Vec<Op> =
        serde_json::from_str(r#"[{"op":"update","id":"P1","set":{"note":"x"}}]"#).unwrap();
    other.apply(&ops, "From elsewhere", false).unwrap();
    let event = tokio::time::timeout(Duration::from_secs(5), events.next())
        .await
        .unwrap();
    let text = String::from_utf8(event.unwrap().unwrap().to_vec()).unwrap();
    assert!(
        text.contains("event: change") && text.contains("data: 2"),
        "{text}"
    );
}
