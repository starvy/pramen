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
use serde_json::Value;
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
        .oneshot(request.body(Body::empty()).unwrap())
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

#[tokio::test]
async fn refuses_other_websites() {
    let site = site();
    let evil = [("host", "evil.example")];
    assert_eq!(
        send(&site, "GET", "/api/project", &evil).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(&site, "POST", "/api/changes/1/review", &[]).await.0,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn reviews_a_change() {
    let site = site();
    let ours = [("x-pramen", "1")];
    assert_eq!(
        send(&site, "POST", "/api/changes/1/review", &ours).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send(&site, "POST", "/api/changes/9/review", &ours).await.0,
        StatusCode::NOT_FOUND
    );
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
