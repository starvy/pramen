//! Endpoints that help several readers with old handwriting.

use axum::{
    Json, Router,
    extract::State,
    routing::{get, post},
};
use pramen_core::{Id, model::RecordKind, reading::Difference};
use pramen_engine::{EngineError, Hint, Reserved};
use serde::{Deserialize, Serialize};

use crate::{
    App,
    api::Answer,
    auth::By,
    error::{Body, Path, Query},
};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/sources/{id}/reservations", post(reserve))
        .route("/sources/{id}/hints", get(hints))
        .route("/records/reservations", post(reserve_entries))
        .route("/questions/{id}/reservations", post(reserve_question))
        .route("/records/{id}/readings", post(compare))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scans {
    from: u32,
    to: u32,
    #[serde(default = "five")]
    count: usize,
}

const fn five() -> usize {
    5
}

async fn reserve(
    State(app): State<App>,
    By(by): By,
    Path(source): Path<Id>,
    Body(Scans { from, to, count }): Body<Scans>,
) -> Answer<Reserved> {
    app.run(by, move |engine| {
        engine.reserve(source, from..=to, count).map(Json)
    })
    .await
}

/// Who works on a question instead of the caller, if somebody does.
#[derive(Serialize)]
struct Taken {
    by: Option<String>,
}

async fn reserve_question(
    State(app): State<App>,
    By(by): By,
    Path(question): Path<Id>,
) -> Answer<Taken> {
    app.run(by, move |engine| {
        let taken = engine.reserve_question(question)?;
        Ok(Json(Taken {
            by: taken.map(|busy| busy.by),
        }))
    })
    .await
}

#[derive(Deserialize)]
struct Hard {
    scan: Option<u32>,
    #[serde(default)]
    like: String,
}

async fn hints(
    State(app): State<App>,
    By(by): By,
    Path(source): Path<Id>,
    Query(Hard { scan, like }): Query<Hard>,
) -> Answer<Vec<Hint>> {
    app.run(by, move |engine| {
        engine.hints(source, scan, &like).map(Json)
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entries {
    #[serde(default = "one")]
    count: usize,
}

const fn one() -> usize {
    1
}

/// What a second reader may know: nothing of what was read there.
#[derive(Serialize)]
struct Unread {
    id: Id,
    kind: RecordKind,
    source: Id,
    language: String,
}

async fn reserve_entries(
    State(app): State<App>,
    By(by): By,
    Body(Entries { count }): Body<Entries>,
) -> Answer<Vec<Unread>> {
    app.run(by, move |engine| {
        let entries = engine.reserve_entries(count)?;
        let project = engine.project()?;
        let unread = |id| {
            let record = project.record(id)?;
            Some(Unread {
                id,
                kind: record.kind,
                source: record.source,
                language: record.language.clone(),
            })
        };
        Ok(Json(entries.into_iter().filter_map(unread).collect()))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reading {
    text: String,
}

#[derive(Serialize)]
struct Compared {
    differences: Vec<Difference>,
    /// The reading waits as this suggestion, because the caller may only suggest.
    #[serde(skip_serializing_if = "Option::is_none")]
    suggestion: Option<u32>,
}

async fn compare(
    State(app): State<App>,
    By(by): By,
    Path(record): Path<Id>,
    Body(Reading { text }): Body<Reading>,
) -> Answer<Compared> {
    app.write(by, move |engine| {
        let (differences, suggestion) = engine.compare(record, &text)?;
        Ok::<_, EngineError>(Json(Compared {
            differences,
            suggestion,
        }))
    })
    .await
}
