//! The HTTP interface as a browser sees it.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    response::Response,
};
use futures::StreamExt as _;
use pramen_core::{Actor, ActorKind, Op};
use pramen_engine::{Engine, Scope, guide};
use pramen_server::Key;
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
    /// Of the owner's browser.
    cookie: String,
    _stop: watch::Sender<bool>,
}

async fn site() -> Site {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::create(dir.path(), "Novák", agent()).unwrap();
    let ops: Vec<Op> = serde_json::from_str(guide::example()).unwrap();
    engine.apply(&ops, "Example", false).unwrap();
    let scans = dir.path().join("media/scans/S1");
    std::fs::create_dir_all(&scans).unwrap();
    image::RgbImage::new(200, 100)
        .save(scans.join("0049.jpg"))
        .unwrap();
    serve(dir, engine).await
}

async fn serve(dir: TempDir, engine: Engine) -> Site {
    let (stop, stopped) = watch::channel(false);
    let key = Key::new(Some("the-key".to_owned()), 4777);
    let mut site = Site {
        router: pramen_server::router(engine, key, stopped).unwrap(),
        dir,
        cookie: String::new(),
        _stop: stop,
    };
    let answer = answer(&site, "GET", "/?key=the-key", &[], Body::empty()).await;
    assert_eq!(answer.headers()["location"], "/");
    let cookie = answer.headers()["set-cookie"].to_str().unwrap();
    // Two projects on two ports must not sign each other out.
    assert!(cookie.starts_with("pramen-4777="));
    assert!(cookie.contains("; HttpOnly; SameSite=Strict"));
    site.cookie.clear();
    site.cookie.push_str(cookie.split(';').next().unwrap());
    site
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
    let response = answer(site, method, uri, headers, body).await;
    let status = response.status();
    let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    (status, String::from_utf8_lossy(&body).into_owned())
}

/// Comes from the owner's browser, unless the headers say otherwise.
async fn answer(
    site: &Site,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: Body,
) -> Response {
    let mut request = Request::builder().method(method).uri(uri);
    let known = |name: &str| headers.iter().any(|(n, _)| *n == name);
    if !known("cookie") && !known("authorization") {
        request = request.header("cookie", &site.cookie);
    }
    if !headers.iter().any(|(name, _)| *name == "host") {
        request = request.header("host", "localhost:4777");
    }
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let request = request.body(body).unwrap();
    site.router.clone().oneshot(request).await.unwrap()
}

#[tokio::test]
async fn serves_project_changes_and_media() {
    let site = site().await;
    let (status, body) = send(&site, "GET", "/api/v1/project", &[]).await;
    let project: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(project["entities"]["P1"]["name"], "Jan Novák");
    let (_, body) = send(&site, "GET", "/api/v1/changes?limit=5", &[]).await;
    let changes: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(changes[0]["actor"]["kind"], "agent");
    assert_eq!(changes[0]["ids"][0], "S1");
    let (_, scans) = send(&site, "GET", "/api/v1/scans", &[]).await;
    assert_eq!(scans, r#"{"S1":[49]}"#);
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
async fn a_picture_is_drawn_again_only_when_it_changed() {
    let site = site().await;
    let uri = "/media/scans/S1/49?side=100";
    let first = answer(&site, "GET", uri, &[], Body::empty()).await;
    assert!(
        first.headers()["cache-control"]
            .to_str()
            .unwrap()
            .starts_with("private")
    );
    let tag = first.headers()["etag"].to_str().unwrap().to_owned();
    let same = [("if-none-match", tag.as_str())];
    let again = async |uri| {
        answer(&site, "GET", uri, &same, Body::empty())
            .await
            .status()
    };
    assert_eq!(again(uri).await, StatusCode::NOT_MODIFIED);
    assert_eq!(again("/media/scans/S1/49?side=90").await, StatusCode::OK);
    // Knowing the tag does not let anybody in.
    let stranger = [same[0], ("cookie", "")];
    let answer = answer(&site, "GET", uri, &stranger, Body::empty()).await;
    assert_eq!(answer.status(), StatusCode::UNAUTHORIZED);
    image::RgbImage::new(300, 100)
        .save(site.dir.path().join("media/scans/S1/0049.jpg"))
        .unwrap();
    assert_eq!(again(uri).await, StatusCode::OK);
}

#[tokio::test]
async fn never_serves_files_outside_media() {
    let site = site().await;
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
    let (_, body) = send(site, "GET", "/api/v1/project", &[]).await;
    let project: Value = serde_json::from_str(&body).unwrap();
    project["entities"]["P1"]["name"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn no_other_website_can_write() {
    let site = site().await;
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
        for uri in [
            "/api/v1/changes",
            "/api/v1/files?title=x",
            "/api/v1/changes/1/undo",
        ] {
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
    let status = send(&site, "OPTIONS", "/api/v1/changes", &asks).await.0;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(name_of_jan(&site).await, "Jan Novák");
    let own = [json, ours, ("origin", "http://localhost:4777")];
    let status = send_body(
        &site,
        "POST",
        "/api/v1/changes",
        &own,
        body.to_string().into(),
    )
    .await
    .0;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn an_edit_made_on_an_old_copy_is_refused() {
    let site = site().await;
    let rename = |name: &str, seen: Value| {
        json!({
            "ops": [{"op": "update", "id": "P1", "set": {"name": name}}],
            "reason": "Correct the name", "seen": seen
        })
    };
    let first = post(
        &site,
        "/api/v1/changes",
        rename("Jan Nowak", json!({"P1": 1})),
    )
    .await;
    assert_eq!((first.0, &first.1["number"]), (StatusCode::OK, &json!(2)));
    let second = post(&site, "/api/v1/changes", rename("Johann", json!({"P1": 1}))).await;
    assert_eq!(second.0, StatusCode::CONFLICT);
    assert_eq!(second.1["conflict"], json!({"id": "P1", "by": 2}));
    // Not saying what was seen is no way around it, and neither is deleting.
    let blind = post(&site, "/api/v1/changes", rename("Johann", json!({}))).await;
    assert_eq!(blind.0, StatusCode::CONFLICT);
    let delete = json!({"ops": [{"op": "delete", "id": "C1"}], "reason": "x", "seen": {"C1": 9}});
    assert_eq!(
        post(&site, "/api/v1/changes", delete).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(name_of_jan(&site).await, "Jan Nowak");

    assert_eq!(
        post(&site, "/api/v1/changes/2/undo", json!(null)).await.0,
        StatusCode::OK
    );
    assert_eq!(name_of_jan(&site).await, "Jan Novák");
    let again = post(&site, "/api/v1/changes/2/undo", json!(null)).await;
    assert_eq!(
        (again.0, &again.1["conflict"]["by"]),
        (StatusCode::CONFLICT, &json!(3))
    );
}

#[tokio::test]
async fn a_person_decides_about_suggestions() {
    let site = site().await;
    let edit = json!({
        "ops": [{"op": "update", "id": "P1", "set": {"name": "Jan Novák", "note": "The miller"}}],
        "reason": "x", "seen": {"P1": 1}
    });
    post(&site, "/api/v1/changes", edit).await;
    let mut other = Engine::open(site.dir.path(), agent()).unwrap();
    for note in ["A baker", "A smith"] {
        let ops = json!([{"op": "update", "id": "P1", "set": {"note": note}}]);
        let ops: Vec<Op> = serde_json::from_value(ops).unwrap();
        other.apply(&ops, "Read the tax list", false).unwrap();
    }
    let (_, body) = send(&site, "GET", "/api/v1/suggestions", &[]).await;
    let waiting: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(waiting.as_array().unwrap().len(), 2);
    let old = post(&site, "/api/v1/suggestions/1/accept", json!({"P1": 1})).await;
    assert_eq!(old.0, StatusCode::CONFLICT);
    // Accepting one does not stand in the way of the next.
    let accept = post(&site, "/api/v1/suggestions/1/accept", json!({"P1": 2})).await;
    assert_eq!(accept.0, StatusCode::OK);
    let accept = post(&site, "/api/v1/suggestions/2/accept", json!({"P1": 3})).await;
    assert_eq!(accept.0, StatusCode::OK);
    let gone = post(&site, "/api/v1/suggestions/2/decline", json!(null)).await;
    assert_eq!(gone.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn takes_pictures_by_their_content_and_once() {
    let site = site().await;
    let ours = [("x-pramen", "1")];
    let upload =
        |uri: &'static str, content: Vec<u8>| send_body(&site, "POST", uri, &ours, content.into());
    let page = b"<html><script>alert(1)</script>".to_vec();
    let (status, _) = upload("/api/v1/files?title=photo.jpg", page).await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let large = vec![0xff; 64 * 1024 * 1024 + 1];
    let (status, _) = upload("/api/v1/files?title=x", large).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);

    let mut photo = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(20, 10)
        .write_to(&mut photo, image::ImageFormat::Jpeg)
        .unwrap();
    let photo = photo.into_inner();
    let (status, body) = upload("/api/v1/files?title=The%20mill&person=P1", photo.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, r#"{"number":2,"id":"F1"}"#);
    let (_, body) = upload("/api/v1/files?title=Again&person=P1", photo).await;
    assert_eq!(body, r#"{"number":null,"id":"F1"}"#);
    let mut letter = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(10, 20)
        .write_to(&mut letter, image::ImageFormat::Jpeg)
        .unwrap();
    let kept = "/api/v1/files?title=Letter&visible_to=family";
    assert_eq!(upload(kept, letter.into_inner()).await.0, StatusCode::OK);
    let (_, file) = send(&site, "GET", "/api/v1/entities/F2", &[]).await;
    assert!(file.contains(r#""visible_to":["family"]"#), "{file}");
    for (uri, status) in [
        ("/media/files/F1", StatusCode::OK),
        ("/media/faces/F1/P1?side=100", StatusCode::OK),
        // Somebody who is not on the picture.
        ("/media/faces/F1/P2", StatusCode::NOT_FOUND),
    ] {
        assert_eq!(send(&site, "GET", uri, &[]).await.0, status, "{uri}");
    }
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
    let site = serve(dir, engine).await;
    let create = json!({
        "ops": [{"op": "create", "kind": "person", "data": {"name": "Eva Nováková"}}],
        "reason": "First entry"
    });
    let created = post(&site, "/api/v1/changes", create).await.1;
    assert_eq!(created["created"], json!([[null, "P1"]]));
    let json = [("x-pramen", "1"), ("content-type", "application/json")];
    let body = r#"{"person": "P1"}"#.into();
    let root = send_body(&site, "PUT", "/api/v1/root", &json, body).await;
    assert_eq!(root.0, StatusCode::NO_CONTENT);
    assert_eq!(
        post(&site, "/api/v1/changes/1/undo", json!(null)).await.0,
        StatusCode::OK
    );
    let (_, body) = send(&site, "GET", "/api/v1/project", &[]).await;
    assert_eq!(body, r#"{"title":"Novák","entities":{}}"#);
}

#[tokio::test]
async fn refuses_other_websites() {
    let site = site().await;
    let evil = [("host", "evil.example")];
    assert_eq!(
        send(&site, "GET", "/api/v1/project", &evil).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(&site, "POST", "/api/v1/changes", &[]).await.0,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn announces_changes_and_agents_of_another_process() {
    let site = site().await;
    let response = answer(&site, "GET", "/api/v1/events", &[], Body::empty()).await;
    let mut events = response.into_body().into_data_stream();
    let mut other = Engine::open(site.dir.path(), agent()).unwrap();
    let ops: Vec<Op> =
        serde_json::from_str(r#"[{"op":"update","id":"P1","set":{"note":"x"}}]"#).unwrap();
    other.apply(&ops, "From elsewhere", false).unwrap();
    let mut text = String::new();
    let both = async {
        while !(text.contains("event: change\ndata: 2")
            && text.contains(r#""act":"writing","ids":["P1"]"#))
        {
            let event = events.next().await.unwrap().unwrap();
            text.push_str(std::str::from_utf8(&event).unwrap());
        }
    };
    let in_time = tokio::time::timeout(Duration::from_secs(5), both).await;
    assert!(in_time.is_ok(), "{text}");
}

#[tokio::test]
async fn an_unlocked_door_opens_for_visits_only() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::create(dir.path(), "Novák", agent()).unwrap();
    let (_stop, stopped) = watch::channel(false);
    let router = pramen_server::router(engine, Key::new(None, 4777), stopped).unwrap();
    let ask = async |method: &str, uri: &str, headers: &[(&str, &str)]| {
        let mut request = Request::builder().method(method).uri(uri);
        if !headers.iter().any(|(name, _)| *name == "host") {
            request = request.header("host", "localhost:4777");
        }
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request.body(Body::empty()).unwrap();
        router.clone().oneshot(request).await.unwrap()
    };
    let visit = ask("GET", "/", &[("sec-fetch-mode", "navigate")]).await;
    assert_eq!(visit.headers()["location"], "/");
    let cookie = visit.headers()["set-cookie"].to_str().unwrap();
    let cookie = cookie.split(';').next().unwrap();
    let project = ask("GET", "/api/v1/project", &[("cookie", cookie)]).await;
    assert_eq!(project.status(), StatusCode::OK);
    // Who is in already does not get another cookie.
    let again = ask("GET", "/", &[("cookie", cookie)]).await;
    assert!(!again.headers().contains_key("set-cookie"));

    for headers in [
        // A picture or script in a page from elsewhere.
        [("sec-fetch-mode", "no-cors")],
        [("sec-fetch-mode", "cors")],
        // Somebody for whom a proxy asks.
        [("x-forwarded-for", "203.0.113.7")],
        [("forwarded", "for=203.0.113.7")],
        [("via", "1.1 proxy")],
        [("host", "tree.example")],
    ] {
        let answer = ask("GET", "/", &headers).await;
        assert!(answer.status().is_client_error(), "{headers:?}");
        assert!(!answer.headers().contains_key("set-cookie"), "{headers:?}");
    }
    // The key of another start does not matter, and nothing else opens by itself.
    let bare = ask("GET", "/api/v1/project", &[]).await;
    assert_eq!(bare.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn nobody_gets_in_without_a_key_or_token() {
    let site = site().await;
    let mut owner = Engine::open(site.dir.path(), agent()).unwrap();
    owner.set_actor(Actor {
        kind: ActorKind::Human,
        name: "me".to_owned(),
    });
    let mut bearer = |scope| {
        let (_, secret) = owner.add_token("scraper", scope, None).unwrap();
        format!("Bearer {secret}")
    };
    let strangers = [
        ("cookie", "pramen="),
        ("cookie", "pramen=pramen_00"),
        ("authorization", "Bearer pramen_00"),
        ("authorization", "Basic YTpi"),
        // A wrong token is not made good by a cookie that is right.
        ("authorization", ""),
    ];
    for stranger in strangers {
        for (method, uri) in [
            ("GET", "/api/v1/project"),
            ("GET", "/media/scans/S1/49"),
            ("POST", "/api/v1/changes/1/undo"),
            ("POST", "/mcp"),
            ("GET", "/"),
            ("GET", "/?key=the-ke"),
        ] {
            let status = send(&site, method, uri, &[stranger]).await.0;
            // A cookie without our header is refused before anybody looks whose it is.
            let refused = [StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN];
            assert!(refused.contains(&status), "{stranger:?} {uri}: {status}");
        }
    }

    // A program can do what its token allows, and is an agent in the history.
    let rename = |name: &str| {
        let ops = json!([{"op": "update", "id": "P1", "set": {"name": name}}]);
        json!({"ops": ops, "reason": "x"}).to_string()
    };
    let write = async |token: &str, body: String| {
        let headers = [
            ("authorization", token),
            ("content-type", "application/json"),
        ];
        send_body(&site, "POST", "/api/v1/changes", &headers, body.into()).await
    };
    let read = bearer(Scope::Read);
    assert_eq!(write(&read, rename("A")).await.0, StatusCode::FORBIDDEN);
    let (_, applied) = write(&bearer(Scope::Suggest), rename("B")).await;
    assert!(applied.contains(r#""suggested":[1,1]"#), "{applied}");
    assert_eq!(name_of_jan(&site).await, "Jan Novák");
    let token = bearer(Scope::Write);
    assert_eq!(write(&token, rename("C")).await.0, StatusCode::OK);
    let by = [("authorization", token.as_str())];
    let (_, history) = send(&site, "GET", "/api/v1/changes?limit=1", &by).await;
    assert!(history.contains(r#""actor":{"kind":"agent","name":"scraper"}"#));
    let (status, paths) = send(&site, "GET", "/api/v1/setup", &by).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{paths}");
    let accept = "/api/v1/suggestions/1/decline";
    let refused = send(&site, "POST", accept, &by).await.0;
    assert_eq!(refused, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn agents_can_use_mcp_over_http() {
    let site = site().await;
    let mut owner = Engine::open(site.dir.path(), agent()).unwrap();
    owner.set_actor(Actor {
        kind: ActorKind::Human,
        name: "me".to_owned(),
    });
    let token = owner.add_token("Remote", Scope::Suggest, None).unwrap().1;
    let token = format!("Bearer {token}");
    let headers = [
        ("authorization", token.as_str()),
        ("content-type", "application/json"),
        ("accept", "application/json, text/event-stream"),
        ("mcp-protocol-version", "2025-06-18"),
    ];
    let call = async |tool: &str, arguments: Value| {
        let body = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": tool, "arguments": arguments}
        });
        send_body(&site, "POST", "/mcp", &headers, body.to_string().into()).await
    };
    let (status, brief) = call("brief", json!({})).await;
    assert_eq!(status, StatusCode::OK, "{brief}");
    assert!(brief.contains("2 people"), "{brief}");
    let ops = json!([{"op": "create", "kind": "person", "data": {"name": "Eva"}}]);
    let (_, applied) = call("apply", json!({"reason": "x", "ops": ops})).await;
    assert!(applied.contains("suggestion 1"), "{applied}");
}

#[tokio::test]
async fn readers_help_each_other() {
    let site = site().await;
    let post = async |path: &str, body: Value| {
        let headers = [("content-type", "application/json"), ("x-pramen", "1")];
        let uri = format!("/api/v1{path}");
        let (status, text) =
            send_body(&site, "POST", &uri, &headers, body.to_string().into()).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        serde_json::from_str::<Value>(&text).unwrap()
    };
    let scans = json!({"from": 40, "to": 60, "count": 2});
    let first = post("/sources/S1/reservations", scans.clone()).await;
    assert_eq!(first["scans"], json!([40, 41]));
    let second = post("/sources/S1/reservations", scans).await;
    assert_eq!(second["scans"], json!([42, 43]));
    assert_eq!(second["busy"][0]["scan"], 40);

    let question = json!([{"op": "create", "kind": "question", "data": {"title": "Parents?"}}]);
    post("/changes", json!({"reason": "x", "ops": question})).await;
    let mine = post("/questions/Q1/reservations", json!({})).await;
    assert_eq!(mine["by"], Value::Null);

    let entry = post("/records/reservations", json!({})).await;
    assert_eq!(entry[0]["id"], "R1");
    assert!(!entry.to_string().contains("Now"), "{entry}");
    let text = json!({"text": "Joannes, pater Wenceslaus Nowatny, patrinus Petrus Dworzak"});
    let compared = post("/records/R1/readings", text).await;
    assert_eq!(compared["differences"][0]["second"], "Nowatny");
    let (_, hints) = send(&site, "GET", "/api/v1/sources/S1/hints?like=Dworzack", &[]).await;
    assert!(hints.contains("\"Dworzak\""), "{hints}");
}

/// Every address in the description answers, and in the way it says it is called.
#[tokio::test]
async fn the_description_fits_the_api() {
    let site = site().await;
    let (status, text) = send(&site, "GET", "/api/v1/openapi.json", &[("cookie", "")]).await;
    assert_eq!(status, StatusCode::OK);
    let description: Value = serde_json::from_str(&text).unwrap();
    let source = concat!(
        include_str!("../src/api.rs"),
        include_str!("../src/reading.rs")
    );
    let paths = description["paths"].as_object().unwrap();
    for (path, methods) in paths {
        assert!(
            source.contains(&format!("\"{path}\"")),
            "{path} is no route"
        );
        let uri = path.replace("{id}", "S1").replace("{number}", "1");
        for method in methods.as_object().unwrap().keys() {
            let uri = format!("/api/v1{uri}");
            let method = method.to_uppercase();
            let ours = [("x-pramen", "1")];
            let answer = answer(&site, &method, &uri, &ours, Body::empty()).await;
            let status = answer.status();
            assert_ne!(status, StatusCode::METHOD_NOT_ALLOWED, "{method} {uri}");
        }
    }
    let routes = source
        .lines()
        .filter(|l| l.trim_start().starts_with(".route("));
    assert_eq!(routes.count(), paths.len(), "a route is not described");
}
