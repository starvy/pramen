//! A session of an agent, over the real protocol.

#![allow(clippy::unwrap_used)]

use pramen_core::{Actor, ActorKind};
use pramen_engine::{Engine, guide};
use pramen_mcp::PramenServer;
use rmcp::{
    RoleClient, ServiceExt as _,
    model::{CallToolRequestParams, CallToolResult},
    service::RunningService,
};
use serde_json::{Value, json};
use tempfile::TempDir;

type Client = RunningService<RoleClient, ()>;

async fn session() -> (TempDir, Client) {
    let dir = tempfile::tempdir().unwrap();
    let actor = Actor {
        kind: ActorKind::Agent,
        name: "unset".to_owned(),
    };
    let engine = Engine::create(dir.path(), "Novák family", actor).unwrap();
    let (ours, theirs) = tokio::io::duplex(1 << 16);
    let server = PramenServer::new(engine, Some("Claude".to_owned()));
    tokio::spawn(async move { server.serve(ours).await.unwrap().waiting().await });
    (dir, ().serve(theirs).await.unwrap())
}

async fn call(client: &Client, tool: &'static str, args: Value) -> CallToolResult {
    let Value::Object(args) = args else {
        panic!("arguments are an object")
    };
    client
        .call_tool(CallToolRequestParams::new(tool).with_arguments(args))
        .await
        .unwrap()
}

/// Text of the answer and whether it is an error.
async fn ask(client: &Client, tool: &'static str, args: Value) -> (String, bool) {
    let result = call(client, tool, args).await;
    let text = result
        .content
        .iter()
        .filter_map(|c| c.as_text())
        .map(|t| t.text.clone())
        .collect();
    (text, result.is_error.unwrap_or(false))
}

async fn apply_example(client: &Client) {
    let ops: Value = serde_json::from_str(guide::example()).unwrap();
    let (text, failed) = ask(client, "apply", json!({"reason": "Example", "ops": ops})).await;
    assert!(!failed && text.contains("$jan=P1"), "{text}");
}

#[tokio::test]
async fn an_agent_can_do_research() {
    let (_dir, client) = session().await;
    apply_example(&client).await;
    for (tool, args, expected) in [
        ("brief", json!({}), "Example"),
        (
            "find",
            json!({"query": "Nowak", "kind": "person"}),
            "P1 Jan Novák",
        ),
        ("show", json!({"ids": ["P1"]}), "parent P2 Václav Novák"),
        (
            "locate",
            json!({"source": "S1", "page": "100"}),
            "scan 52 ±1",
        ),
        (
            "locate",
            json!({"source": "S1", "page": "94"}),
            "scan 49 (seen)",
        ),
        ("check", json!({}), "no findings"),
        ("history", json!({"id": "P1"}), "Claude: Example"),
        ("undo", json!({"number": 1}), "undid #1 as #2"),
        ("find", json!({"query": "Novák"}), "nothing found"),
    ] {
        let (text, failed) = ask(&client, tool, args).await;
        assert!(!failed && text.contains(expected), "{tool}: {text}");
    }
}

#[tokio::test]
async fn mistakes_come_back_with_the_way_out() {
    let (_dir, client) = session().await;
    for (tool, args, expected) in [
        ("show", json!({"ids": ["X1"]}), "ids look like P12"),
        ("show", json!({"ids": ["P1"]}), "P1 does not exist"),
        (
            "find",
            json!({"query": "x", "kind": "people"}),
            "use one of person, source",
        ),
        (
            "view",
            json!({"source": "S1"}),
            "`source` with `scan` or `scans`",
        ),
        (
            "view",
            json!({"source": "S1", "scan": 3}),
            "scan 3 of S1 is not downloaded",
        ),
        (
            "apply",
            json!({"reason": "x", "ops": [{"op": "make"}]}),
            "operation 0: unknown variant `make`",
        ),
        (
            "apply",
            json!({"reason": "x", "ops": [{"op": "create", "kind": "person", "data": {"nme": "x"}}]}),
            "expected one of `name`",
        ),
        ("undo", json!({"number": 5}), "#5 does not exist"),
    ] {
        let (text, failed) = ask(&client, tool, args).await;
        assert!(failed && text.contains(expected), "{tool}: {text}");
    }
}

#[tokio::test]
async fn view_returns_an_image() {
    let (dir, client) = session().await;
    apply_example(&client).await;
    let folder = dir.path().join("media/scans/S1");
    std::fs::create_dir_all(&folder).unwrap();
    image::RgbImage::from_pixel(400, 300, image::Rgb([200, 180, 150]))
        .save(folder.join("0049.jpg"))
        .unwrap();
    // The entry of R1 is the strip from 30 % to 40 % of the page.
    for (args, region) in [
        (
            json!({"source": "S1", "scan": 49, "region": "0,0,0.5,0.5", "grid": true}),
            "0,0,0.5,0.5",
        ),
        (
            json!({"record": "R1", "region": "0,0.5,1,0.5"}),
            "0,0.35,1,0.05",
        ),
    ] {
        let result = call(&client, "view", args).await;
        let caption = &result.content[0].as_text().unwrap().text;
        assert!(caption.starts_with("S1 scan 49, "), "{caption}");
        assert!(caption.ends_with(region), "{caption}");
        assert!(result.content[1].as_image().is_some());
    }

    // An entry that runs over to a scan that is not there yet.
    let parts =
        json!([{"op": "update", "id": "R1", "set": {"parts": [{"scan": 49}, {"scan": 50}]}}]);
    let args = json!({"ops": parts, "reason": "Runs over the edge"});
    let (text, failed) = ask(&client, "apply", args).await;
    assert!(!failed, "{text}");
    let result = call(&client, "view", json!({"record": "R1"})).await;
    assert_ne!(result.is_error, Some(true));
    assert!(result.content[1].as_image().is_some());
    let missing = &result.content[2].as_text().unwrap().text;
    assert!(missing.contains("scan 50 of S1"), "{missing}");
}

#[tokio::test]
async fn several_scans_come_on_one_sheet() {
    let (dir, client) = session().await;
    apply_example(&client).await;
    let folder = dir.path().join("media/scans/S1");
    std::fs::create_dir_all(&folder).unwrap();
    for scan in [3, 4, 6] {
        let path = folder.join(format!("{scan:04}.jpg"));
        image::RgbImage::new(100, 80).save(path).unwrap();
    }
    let args = json!({"source": "S1", "scans": "3-6", "region": "0,0,0.5,1 0.5,0,0.5,1"});
    let result = call(&client, "view", args).await;
    assert!(result.content[1].as_image().is_some());
    let missing = &result.content[2].as_text().unwrap().text;
    assert!(missing.contains("scans 5 of S1"), "{missing}");

    for (scans, expected) in [("3-2", "names no scans"), ("3-4000", "2 to 40 scans")] {
        let args = json!({"source": "S1", "scans": scans});
        let (text, failed) = ask(&client, "view", args).await;
        assert!(failed && text.contains(expected), "{text}");
    }
}

/// Tool descriptions are paid for in every session of every agent.
#[tokio::test]
async fn the_tools_stay_cheap() {
    let (_dir, client) = session().await;
    let tools = client.list_all_tools().await.unwrap();
    let size = serde_json::to_string(&tools).unwrap().len() + guide::INSTRUCTIONS.len();
    assert!(size < 15_000, "{size} bytes");
}

#[tokio::test]
async fn agents_that_share_a_connection_have_names_of_their_own() {
    let (_dir, client) = session().await;
    let ops = json!([{"op": "create", "kind": "question", "data": {"title": "Parents of Jan?"}}]);
    let sent = json!({"reason": "Asked", "ops": ops, "worker": "scout"});
    let (text, failed) = ask(&client, "apply", sent).await;
    assert!(!failed, "{text}");
    let take = |worker: &str| json!({"question": "Q1", "worker": worker});
    let (text, _) = ask(&client, "reserve", take("reader-1")).await;
    assert!(text.contains("Q1 is yours"), "{text}");
    let (text, _) = ask(&client, "reserve", take("reader-2")).await;
    assert!(text.contains("Claude/reader-1 works on Q1"), "{text}");
    let (text, _) = ask(&client, "history", json!({})).await;
    assert!(text.contains("Claude/scout: Asked"), "{text}");
    let (_, failed) = ask(&client, "reserve", take(&"x".repeat(41))).await;
    assert!(failed);
}
