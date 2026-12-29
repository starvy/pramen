//! The few calls to the server.

use gloo_net::http::Request;
use pramen_core::{Actor, Id, Project, project::Export};
use serde::Deserialize;
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{EventSource, MessageEvent};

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
    pub reviewed_at: Option<String>,
    #[serde(default)]
    pub ids: Vec<Id>,
}

async fn get<T: for<'de> Deserialize<'de>>(url: &str) -> Result<T, String> {
    let response = Request::get(url).send().await.map_err(|e| e.to_string())?;
    if !response.ok() {
        return Err(format!("{url}: {}", response.status()));
    }
    response.json().await.map_err(|e| e.to_string())
}

pub async fn project() -> Result<Project, String> {
    let export: Export = get("api/project").await?;
    Project::try_from(export).map_err(|e| e.to_string())
}

pub async fn changes() -> Result<Vec<ChangeEntry>, String> {
    get("api/changes?limit=50").await
}

pub async fn review(number: u32) -> Result<(), String> {
    let response = Request::post("api/review")
        .header("x-pramen", "1")
        .json(&[number])
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if response.ok() {
        Ok(())
    } else {
        Err(response.status().to_string())
    }
}

/// Listens for the whole life of the page. The browser reconnects by itself.
pub fn listen(on_change: impl Fn(u32) + 'static, on_connection: impl Fn(bool) + Clone + 'static) {
    let Ok(events) = EventSource::new("api/events") else {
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
    let connected = on_connection.clone();
    let open = Closure::<dyn Fn()>::new(move || connected(true));
    let error = Closure::<dyn Fn()>::new(move || on_connection(false));
    // An error here means the event source is gone, and then there is nothing to listen to.
    let _ = events.add_event_listener_with_callback("change", change.as_ref().unchecked_ref());
    events.set_onopen(Some(open.as_ref().unchecked_ref()));
    events.set_onerror(Some(error.as_ref().unchecked_ref()));
    change.forget();
    open.forget();
    error.forget();
}
