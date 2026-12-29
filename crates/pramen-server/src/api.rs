//! The HTTP API, version 1. It translates between HTTP and the use cases of the engine and has no rules of
//! its own. `openapi.json` describes it; a test compares the two.

use std::{collections::BTreeMap, path::PathBuf};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post, put},
};
use pramen_archive::Access;
use pramen_core::{
    Actor, ActorKind, ChangeSet, Finding, Id, Kind, Op, change::Suggestion, geo::Landscape,
    project::Export,
};
use pramen_engine::{Applied, EngineError, Entry, Location, Seen, guide};
use pramen_map::Atlas;
use pramen_media::Media;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, watch};

use crate::{
    App,
    auth::By,
    error::{Body, Path, Problem, Query},
    events, languages, reading,
};

/// Large enough for a scan or the best phone camera.
const LARGEST_FILE: usize = 64 * 1024 * 1024;
/// Most entries of a list in one answer.
const MOST: u32 = 500;

pub type Answer<T> = Result<Json<T>, Problem>;

pub fn routes(stopped: watch::Receiver<bool>) -> Router<App> {
    Router::new()
        .route("/project", get(project))
        .route("/root", put(root))
        .route("/entities", get(entities))
        .route("/entities/{id}", get(entity))
        .route("/findings", get(findings))
        .route("/sources/{id}/locate", get(locate))
        .route("/changes", get(changes).post(apply))
        .route("/changes/{number}", get(change))
        .route("/changes/{number}/undo", post(undo))
        .route("/suggestions", get(suggestions))
        .route("/suggestions/{number}/accept", post(accept))
        .route("/suggestions/{number}/decline", post(decline))
        .route(
            "/files",
            post(upload).layer(DefaultBodyLimit::max(LARGEST_FILE)),
        )
        .route("/map", get(map).post(draw_map))
        .route("/scans", get(scans))
        .route("/languages", get(languages::list))
        .merge(reading::routes())
        .route("/guide", get(the_guide))
        .route("/setup", get(setup))
        .route(
            "/events",
            get(move |State(app): State<App>| async move {
                events::stream(app.newest.subscribe(), app.working.subscribe(), stopped)
            }),
        )
        .fallback(|| async {
            Problem::new(
                StatusCode::NOT_FOUND,
                "no such endpoint; /api/v1/openapi.json lists them",
            )
        })
}

/// Describes the API. It says nothing about the project, so it needs no token.
pub async fn description() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json")],
        include_str!("openapi.json"),
    )
}

async fn the_guide() -> String {
    format!("{}\n\n{}\n", guide::INSTRUCTIONS, guide::APPLY)
}

#[derive(Serialize)]
struct Setup {
    /// This program.
    program: PathBuf,
    /// Folder of the project.
    project: PathBuf,
}

/// What somebody needs to connect an agent on this computer. Programs have no business with its paths.
async fn setup(State(app): State<App>, By(by): By) -> Answer<Setup> {
    if by.actor.kind != ActorKind::Human {
        return Err(EngineError::PersonOnly("reading where things are on this computer").into());
    }
    let program = std::env::current_exe().map_err(Problem::internal)?;
    app.run(by, |engine| {
        let project = engine.dir();
        Ok(Json(Setup {
            program,
            project: std::path::absolute(project).unwrap_or_else(|_| project.to_owned()),
        }))
    })
    .await
}

async fn project(State(app): State<App>, By(by): By) -> Answer<Export> {
    app.run(by, |engine| Ok(Json(engine.project()?.export())))
        .await
}

/// The scans of every source that are on this computer.
async fn scans(State(app): State<App>, By(by): By) -> Answer<BTreeMap<Id, Vec<u32>>> {
    app.run(by, |engine| {
        let media = Media::of_project(engine.dir());
        let project = engine.project()?;
        let of = |(id, _)| {
            // One folder that cannot be read says nothing about the others.
            let scans = media.scans_present(id).ok()?;
            let scans: Vec<u32> = scans.into_iter().map(|(n, _)| n).collect();
            (!scans.is_empty()).then_some((id, scans))
        };
        Ok(Json(project.sources().filter_map(of).collect()))
    })
    .await
}

/// The land under the places; nothing if it has not been downloaded.
async fn map(State(app): State<App>, By(by): By) -> Answer<Option<Landscape>> {
    app.run(by, |engine| {
        Ok(Json(Atlas::of_project(engine.dir()).read()))
    })
    .await
}

#[derive(Serialize)]
struct Drawn {
    land: Landscape,
    /// Why rivers and towns are missing.
    problem: Option<String>,
}

/// Downloads the land, which takes up to a few minutes. Only a person decides that a service on the internet
/// is asked.
async fn draw_map(State(app): State<App>, By(by): By) -> Answer<Drawn> {
    static DRAWING: Mutex<()> = Mutex::const_new(());
    if by.actor.kind != ActorKind::Human {
        return Err(EngineError::PersonOnly("downloading a map through the browser app").into());
    }
    let _one = DRAWING.lock().await;
    let (atlas, project) = app
        .run(by, |engine| {
            let atlas = Atlas::of_project(engine.dir());
            Ok((atlas, engine.project()?.into_owned()))
        })
        .await?;
    // Meanwhile the engine works for others.
    let drawn =
        tokio::task::spawn_blocking(move || atlas.draw(&project, Access::of_user()?, |_| {}));
    let (land, problem) = drawn.await.map_err(Problem::internal)??;
    Ok(Json(Drawn {
        land,
        problem: problem.map(|p| p.to_string()),
    }))
}

#[derive(Deserialize)]
struct Root {
    person: Id,
}

async fn root(
    State(app): State<App>,
    By(by): By,
    Body(Root { person }): Body<Root>,
) -> Result<StatusCode, Problem> {
    app.write(by, move |engine| engine.set_root(person)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    #[serde(default)]
    q: String,
    kind: Option<Kind>,
    #[serde(default)]
    offset: usize,
    #[serde(default = "fifty")]
    limit: u32,
}

const fn fifty() -> u32 {
    50
}

#[derive(Serialize)]
struct Page {
    /// How many there are without the limit.
    total: usize,
    items: Vec<Entry>,
}

async fn entities(
    State(app): State<App>,
    By(by): By,
    Query(search): Query<Search>,
) -> Answer<Page> {
    app.run(by, move |engine| {
        let limit = search.limit.min(MOST) as usize;
        let (total, items) = engine.entries(&search.q, search.kind, search.offset, limit)?;
        Ok(Json(Page { total, items }))
    })
    .await
}

async fn entity(State(app): State<App>, By(by): By, Path(id): Path<Id>) -> Answer<Entry> {
    app.run(by, move |engine| engine.entry(id).map(Json)).await
}

async fn findings(State(app): State<App>, By(by): By) -> Answer<Vec<Finding>> {
    app.run(by, |engine| engine.findings().map(Json)).await
}

#[derive(Deserialize)]
struct Place {
    page: String,
    #[serde(default)]
    section: String,
}

/// `null` if it cannot be computed from the anchors of the source.
async fn locate(
    State(app): State<App>,
    By(by): By,
    Path(source): Path<Id>,
    Query(Place { page, section }): Query<Place>,
) -> Answer<Option<Location>> {
    app.run(by, move |engine| {
        engine.locate(source, &section, &page).map(Json)
    })
    .await
}

#[derive(Deserialize)]
struct Past {
    about: Option<Id>,
    /// Only change sets with a lower number, for the next page.
    before: Option<u32>,
    #[serde(default = "fifty")]
    limit: u32,
}

/// A change set without the bodies of its changes.
#[derive(Serialize)]
struct ChangeSummary {
    number: u32,
    at: String,
    actor: Actor,
    reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    undoes: Option<u32>,
    ids: Vec<Id>,
}

impl From<ChangeSet> for ChangeSummary {
    fn from(set: ChangeSet) -> Self {
        Self {
            number: set.number,
            at: set.at,
            actor: set.actor,
            reason: set.reason,
            undoes: set.undoes,
            ids: set.changes.iter().map(|c| c.id).collect(),
        }
    }
}

async fn changes(
    State(app): State<App>,
    By(by): By,
    Query(past): Query<Past>,
) -> Answer<Vec<ChangeSummary>> {
    let sets = app
        .run(by, move |engine| {
            engine.history(past.about, past.before, past.limit.min(MOST))
        })
        .await?;
    Ok(Json(sets.into_iter().map(Into::into).collect()))
}

async fn change(State(app): State<App>, By(by): By, Path(number): Path<u32>) -> Answer<ChangeSet> {
    app.run(by, move |engine| engine.change_set(number).map(Json))
        .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    ops: Vec<Op>,
    reason: String,
    /// Revision of everything that is changed, as it was read. If given, the batch is refused when somebody
    /// changed it since.
    seen: Option<Seen>,
    #[serde(default)]
    dry_run: bool,
}

async fn apply(State(app): State<App>, By(by): By, Body(batch): Body<Batch>) -> Answer<Applied> {
    app.write(by, move |engine| {
        engine
            .submit(
                &batch.ops,
                &batch.reason,
                batch.dry_run,
                batch.seen.as_ref(),
            )
            .map(Json)
    })
    .await
}

/// What a write led to.
#[derive(Serialize)]
struct Done {
    /// The change set, if anything changed.
    number: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<Id>,
}

async fn undo(State(app): State<App>, By(by): By, Path(number): Path<u32>) -> Answer<Done> {
    let number = Some(app.write(by, move |engine| engine.undo(number)).await?);
    Ok(Json(Done { number, id: None }))
}

async fn suggestions(State(app): State<App>, By(by): By) -> Answer<Vec<Suggestion>> {
    app.run(by, |engine| engine.suggestions().map(Json)).await
}

/// Takes the revisions on which the person based the decision.
async fn accept(
    State(app): State<App>,
    By(by): By,
    Path(number): Path<u32>,
    Body(seen): Body<Seen>,
) -> Answer<Applied> {
    app.write(by, move |engine| {
        engine.accept(number, Some(&seen)).map(Json)
    })
    .await
}

async fn decline(
    State(app): State<App>,
    By(by): By,
    Path(number): Path<u32>,
) -> Result<StatusCode, Problem> {
    app.write(by, move |engine| engine.decline(number)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Upload {
    title: String,
    /// Somebody it shows.
    person: Option<Id>,
    /// The one group it is limited to, such as `family`.
    visible_to: Option<String>,
}

/// Takes the content of one file as it is.
async fn upload(
    State(app): State<App>,
    By(by): By,
    Query(upload): Query<Upload>,
    content: Bytes,
) -> Answer<Done> {
    let (id, number) = app
        .write(by, move |engine| {
            engine.can_write()?;
            Ok(Media::of_project(engine.dir())
                .add_content(&content)
                .map(|stored| {
                    let Upload {
                        title,
                        person,
                        visible_to,
                    } = &upload;
                    let (hash, extension) = (&stored.hash, &stored.extension);
                    engine.add_file(title, hash, extension, *person, visible_to.as_deref())
                }))
        })
        .await???;
    Ok(Json(Done {
        number,
        id: Some(id),
    }))
}
