//! The few calls to the server.

use std::{collections::BTreeMap, fmt};

use gloo_net::http::{Request, RequestBuilder, Response};
use pramen_core::{
    Actor, Finding, Id, Op, Project, Region,
    change::{ChangeSet, Suggestion},
    geo::Landscape,
    project::Export,
};
use serde::{Deserialize, Serialize};
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{EventSource, MessageEvent};

use crate::word;

/// A change set as listed by the server, without the changed content.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ChangeEntry {
    pub number: u32,
    pub at: String,
    pub actor: Actor,
    pub reason: String,
    #[serde(default)]
    pub undoes: Option<u32>,
    #[serde(default)]
    pub ids: Vec<Id>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    Reading,
    Searching,
    Fetching,
    Writing,
}

/// An agent at work, and what it did last.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Presence {
    pub agent: String,
    pub act: Act,
    pub ids: Vec<Id>,
    /// Which scan of the source in `ids`.
    pub scan: Option<u32>,
    /// The last one, if it looks at several.
    #[serde(default)]
    pub last: Option<u32>,
    /// Which parts of the page, if not all of it.
    #[serde(default)]
    pub regions: Vec<Region>,
}

/// What a batch did.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Applied {
    /// Number of the change set; nothing if everything was so already.
    pub number: Option<u32>,
    /// New entities with the ref they had in the batch.
    pub created: Vec<(Option<String>, Id)>,
    pub new_findings: Vec<Finding>,
}

/// Why something was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The server does not answer.
    Offline,
    /// The key of this browser ran out or was taken back while the page was open.
    SignedOut,
    /// Change set `by` touched `id` in the meantime.
    Conflict {
        id: Id,
        by: u32,
    },
    Refused(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Offline => f.write_str(word::not_sent()),
            Self::SignedOut => f.write_str(word::signed_out()),
            Self::Conflict { .. } => f.write_str(word::conflict()),
            Self::Refused(why) => f.write_str(why),
        }
    }
}

type Answer<T> = Result<T, Failure>;

async fn answer(response: Result<Response, gloo_net::Error>) -> Answer<Response> {
    #[derive(Deserialize)]
    struct Conflict {
        id: Id,
        by: u32,
    }
    #[derive(Deserialize)]
    struct Problem {
        detail: String,
        conflict: Option<Conflict>,
    }
    let response = response.map_err(|_| Failure::Offline)?;
    if response.ok() {
        return Ok(response);
    }
    if response.status() == 401 {
        return Err(Failure::SignedOut);
    }
    Err(match response.json::<Problem>().await {
        Ok(Problem {
            conflict: Some(Conflict { id, by }),
            ..
        }) => Failure::Conflict { id, by },
        Ok(problem) => Failure::Refused(problem.detail),
        // Nobody but a proxy whose server is gone answers in another way.
        Err(_) => Failure::Offline,
    })
}

async fn read<T: for<'de> Deserialize<'de>>(response: Response) -> Answer<T> {
    let read = response.json().await;
    read.map_err(|e| Failure::Refused(e.to_string()))
}

async fn get<T: for<'de> Deserialize<'de>>(url: &str) -> Answer<T> {
    read(answer(Request::get(url).send().await).await?).await
}

/// A write needs this header, which no other website can send.
fn ours(request: RequestBuilder) -> RequestBuilder {
    request.header("x-pramen", "1")
}

fn post(url: &str) -> RequestBuilder {
    ours(Request::post(url))
}

async fn send(url: &str, body: &impl Serialize) -> Answer<Response> {
    let request = post(url).json(body);
    answer(
        request
            .map_err(|e| Failure::Refused(e.to_string()))?
            .send()
            .await,
    )
    .await
}

/// The land under the places, if it was downloaded.
pub async fn map() -> Answer<Option<Landscape>> {
    get("api/v1/map").await
}

#[derive(Debug, Deserialize)]
pub struct Drawn {
    pub land: Landscape,
    /// Why rivers and towns are missing.
    pub problem: Option<String>,
}

/// Has the server download and draw the land.
pub async fn draw_map() -> Answer<Drawn> {
    read(answer(post("api/v1/map").send().await).await?).await
}

/// The scans of every source that are on this computer.
pub async fn scans() -> Answer<BTreeMap<Id, Vec<u32>>> {
    get("api/v1/scans").await
}

/// The languages that the project brings along: their texts by their code.
pub async fn languages() -> Answer<BTreeMap<String, serde_json::Value>> {
    get("api/v1/languages").await
}

/// Where the program and the project are on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Setup {
    pub program: String,
    pub project: String,
}

pub async fn setup() -> Answer<Setup> {
    get("api/v1/setup").await
}

pub async fn project() -> Answer<Project> {
    let export: Export = get("api/v1/project").await?;
    Project::try_from(export).map_err(|e| Failure::Refused(e.to_string()))
}

pub async fn changes() -> Answer<Vec<ChangeEntry>> {
    get("api/v1/changes?limit=200").await
}

/// Everything one change set did.
pub async fn change(number: u32) -> Answer<ChangeSet> {
    get(&format!("api/v1/changes/{number}")).await
}

pub async fn suggestions() -> Answer<Vec<Suggestion>> {
    get("api/v1/suggestions").await
}

/// Carries out a suggestion on what the person saw; the number of the change set.
pub async fn accept(number: u32, seen: &Seen) -> Answer<Option<u32>> {
    let url = format!("api/v1/suggestions/{number}/accept");
    let applied: Applied = read(send(&url, seen).await?).await?;
    Ok(applied.number)
}

pub async fn decline(number: u32) -> Answer<()> {
    let url = format!("api/v1/suggestions/{number}/decline");
    answer(post(&url).send().await).await.map(drop)
}

/// Revisions of entities as they were on the screen when somebody decided to change them.
pub type Seen = BTreeMap<Id, u32>;

pub async fn apply(ops: &[Op], reason: &str, seen: &Seen) -> Answer<Applied> {
    #[derive(Serialize)]
    struct Edit<'a> {
        ops: &'a [Op],
        reason: &'a str,
        seen: &'a Seen,
    }
    read(send("api/v1/changes", &Edit { ops, reason, seen }).await?).await
}

/// A file that came into the project.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Stored {
    /// Nothing if it was there already.
    pub number: Option<u32>,
    pub id: Id,
}

/// Brings in a file; `person` is on it.
/// `group` is the one that may see a new file.
pub async fn upload(
    file: &web_sys::File,
    title: &str,
    person: Option<Id>,
    group: Option<&str>,
) -> Answer<Stored> {
    let title = js_sys::encode_uri_component(title);
    let person = person.map(|id| format!("&person={id}")).unwrap_or_default();
    let group = group.map(|group| format!("&visible_to={group}"));
    let group = group.unwrap_or_default();
    let url = format!("api/v1/files?title={title}{person}{group}");
    let request = post(&url).body(file.clone());
    let request = request.map_err(|e| Failure::Refused(e.to_string()))?;
    read(answer(request.send().await).await?).await
}

pub async fn undo(number: u32) -> Answer<()> {
    let url = format!("api/v1/changes/{number}/undo");
    answer(post(&url).send().await).await.map(drop)
}

pub async fn set_root(person: Id) -> Answer<()> {
    let request = ours(Request::put("api/v1/root")).json(&serde_json::json!({ "person": person }));
    let request = request.map_err(|e| Failure::Refused(e.to_string()))?;
    answer(request.send().await).await.map(drop)
}

/// Listens for the whole life of the page. The browser reconnects by itself.
pub fn listen(
    on_change: impl Fn(u32) + 'static,
    on_agents: impl Fn(Vec<Presence>) + 'static,
    on_connection: impl Fn(bool) + Clone + 'static,
) {
    let Ok(events) = EventSource::new("api/v1/events") else {
        return;
    };
    let change = Closure::<dyn Fn(MessageEvent)>::new(move |e: MessageEvent| {
        on_change(
            e.data()
                .as_string()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0),
        );
    });
    let agents = Closure::<dyn Fn(MessageEvent)>::new(move |e: MessageEvent| {
        let list = e.data().as_string();
        on_agents(
            list.and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
        );
    });
    let connected = on_connection.clone();
    let open = Closure::<dyn Fn()>::new(move || connected(true));
    let error = Closure::<dyn Fn()>::new(move || on_connection(false));
    // An error here means the event source is gone, and then there is nothing to listen to.
    let _ = events.add_event_listener_with_callback("change", change.as_ref().unchecked_ref());
    let _ = events.add_event_listener_with_callback("agents", agents.as_ref().unchecked_ref());
    events.set_onopen(Some(open.as_ref().unchecked_ref()));
    events.set_onerror(Some(error.as_ref().unchecked_ref()));
    change.forget();
    agents.forget();
    open.forget();
    error.forget();
}
