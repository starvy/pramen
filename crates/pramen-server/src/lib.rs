//! Local web server: JSON API, live events, media and the web UI.
//!
//! There are no accounts yet, so the server trusts whoever reaches it. Two rules keep that safe on a
//! personal computer: it listens on the loopback interface only, and it refuses requests that a foreign
//! website could make a browser send (see [`guard`]). Whoever gets through is the owner at the browser.

use std::{
    convert::Infallible,
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::{Method, StatusCode, header},
    middleware::{self, Next},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};
use futures::{Stream, StreamExt as _, stream};
use pramen_core::{
    Actor, ActorKind, ChangeSet, Id, Op, Project, Region, change::Suggestion, project::Export,
};
use pramen_engine::{Applied, Engine, EngineError, Seen, StoreError};
use pramen_media::{Media, MediaError, ViewOptions};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::{net::TcpListener, sync::watch};
use tower_http::services::ServeDir;

/// Header a browser only sends for our own scripts, never for a plain form or link from elsewhere.
const CSRF_HEADER: &str = "x-pramen";
const POLL: Duration = Duration::from_millis(500);
/// Large enough for a scan or the best phone camera.
const LARGEST_FILE: usize = 64 * 1024 * 1024;

#[derive(Clone)]
struct App {
    engine: Arc<Mutex<Engine>>,
    /// Number of the newest change set. Sent again when something else changed.
    newest: watch::Sender<u32>,
}

impl App {
    /// Runs a use case off the async threads; `SQLite` and rendering block.
    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Engine) -> Result<T, EngineError> + Send + 'static,
    ) -> Result<T, ApiError> {
        let engine = Arc::clone(&self.engine);
        tokio::task::spawn_blocking(move || {
            // The engine holds no state that a panic could leave half-changed: SQLite rolls back.
            work(&mut engine.lock().unwrap_or_else(PoisonError::into_inner))
        })
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(ApiError::from)
    }

    /// Like [`Self::run`] for a use case that writes; every open browser learns of it at once.
    async fn write<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Engine) -> Result<T, EngineError> + Send + 'static,
    ) -> Result<T, ApiError> {
        let (done, newest) = self
            .run(|engine| Ok((work(engine)?, engine.last_change()?)))
            .await?;
        self.newest.send_replace(newest);
        Ok(done)
    }
}

#[derive(Debug, Default)]
struct ApiError {
    status: StatusCode,
    message: String,
    /// What was changed by somebody else, and by which change set.
    conflict: Option<(Id, u32)>,
}

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
            conflict: None,
        }
    }
}

impl From<EngineError> for ApiError {
    fn from(error: EngineError) -> Self {
        let status = match &error {
            EngineError::Missing(_)
            | EngineError::Store(StoreError::NoChange(_) | StoreError::NoSuggestion(_)) => {
                StatusCode::NOT_FOUND
            }
            EngineError::Store(StoreError::Erased(_))
            | EngineError::UndoConflict { .. }
            | EngineError::Conflict { .. } => StatusCode::CONFLICT,
            EngineError::Store(_) => StatusCode::INTERNAL_SERVER_ERROR,
            EngineError::ReadOnly | EngineError::PersonOnly(_) => StatusCode::FORBIDDEN,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        };
        let conflict = match error {
            EngineError::UndoConflict { id, later, .. } | EngineError::Conflict { id, later } => {
                Some((id, later))
            }
            _ => None,
        };
        Self {
            conflict,
            ..Self::new(status, error.to_string())
        }
    }
}

impl From<MediaError> for ApiError {
    fn from(error: MediaError) -> Self {
        let status = match &error {
            MediaError::Missing(_) | MediaError::NoScan { .. } | MediaError::NoImage(_) => {
                StatusCode::NOT_FOUND
            }
            MediaError::WrongKind { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            MediaError::UnknownContent => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self::new(status, error.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if self.status.is_server_error() {
            tracing::error!("{}", self.message);
        }
        let mut body = json!({ "error": self.message });
        if let Some((id, by)) = self.conflict {
            body["conflict"] = json!({ "id": id, "by": by });
        }
        (self.status, Json(body)).into_response()
    }
}

/// Serves the project until `shutdown` completes. Port 0 picks a free one; `ready` gets the address.
pub async fn serve(
    engine: Engine,
    port: u16,
    ready: impl FnOnce(SocketAddr),
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let address = listener.local_addr()?;
    // Open event streams would keep a graceful shutdown waiting forever, so they end with it.
    let (stop, stopped) = watch::channel(false);
    let router = router(engine, stopped).map_err(std::io::Error::other)?;
    ready(address);
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            shutdown.await;
            let _ = stop.send(true);
        })
        .await
}

/// The whole application. `stopped` turning true ends the event streams.
pub fn router(mut engine: Engine, stopped: watch::Receiver<bool>) -> Result<Router, EngineError> {
    // An agent may have started the server, but a person sits at the browser.
    if engine.actor().kind != ActorKind::Human {
        engine.set_actor(Actor {
            kind: ActorKind::Human,
            name: ActorKind::Human.as_str().to_owned(),
        });
    }
    let app = App {
        newest: watch::Sender::new(engine.last_change()?),
        engine: Arc::new(Mutex::new(engine)),
    };
    tokio::spawn(watch_changes(app.clone(), stopped.clone()));
    let api =
        Router::new()
            .route("/project", get(project))
            .route("/changes", get(changes))
            .route("/changes/{number}", get(change))
            .route("/review", post(review))
            .route("/changes/{number}/undo", post(undo))
            .route("/apply", post(apply))
            .route("/root/{person}", post(root))
            .route("/suggestions", get(suggestions))
            .route("/suggestions/{number}/accept", post(accept))
            .route("/suggestions/{number}/decline", post(decline))
            .route(
                "/files",
                post(upload).layer(DefaultBodyLimit::max(LARGEST_FILE)),
            )
            .route(
                "/events",
                get(move |State(app): State<App>| async move {
                    events(app.newest.subscribe(), stopped)
                }),
            )
            .fallback(|| async { ApiError::new(StatusCode::NOT_FOUND, "no such endpoint") });
    let media = Router::new()
        .route("/files/{file}", get(file))
        .route("/records/{record}/{part}", get(record_image))
        .route("/scans/{source}/{scan}", get(scan_image));
    Ok(Router::new()
        .nest("/api", api)
        .nest("/media", media)
        .fallback_service(web_ui())
        .layer(middleware::from_fn(guard))
        .with_state(app))
}

/// Refuses requests from other websites.
///
/// A page anywhere on the internet can make a browser send requests to localhost. The `Host` check stops
/// pages that point their own domain at this computer. A write needs a header that a form cannot send and
/// that a script of another website may only send if we said so, which we never do; browsers also name the
/// website in `Origin`. Reads give the other website nothing, because the browser does not show it the
/// answer, and pictures say that they are only for us.
async fn guard(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let refuse = |why: &str| ApiError::new(StatusCode::FORBIDDEN, why).into_response();
    let named = |name| headers.get(name).and_then(|value| value.to_str().ok());
    if !named(header::HOST).is_some_and(is_local) {
        return refuse("open pramen through http://localhost or http://127.0.0.1");
    }
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    if !reads && !headers.contains_key(CSRF_HEADER) {
        return refuse("requests that change something need the header `x-pramen: 1`");
    }
    // `null` and what cannot be read are not ours either.
    let from = headers.contains_key(header::ORIGIN).then(|| {
        named(header::ORIGIN)
            .and_then(|origin| origin.strip_prefix("http://"))
            .is_some_and(is_local)
    });
    if !reads && from == Some(false) {
        return refuse("another website cannot change the project");
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::HeaderName::from_static("cross-origin-resource-policy"),
        header::HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        header::HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        // The generated loader of the web UI is an inline module that starts WebAssembly.
        header::HeaderValue::from_static(
            "default-src 'self'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; \
             style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'",
        ),
    );
    response
}

/// Whether `host`, with or without a port, is this computer.
fn is_local(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    matches!(name, "localhost" | "127.0.0.1")
}

async fn project(State(app): State<App>) -> Result<Json<Export>, ApiError> {
    app.run(|engine| Ok(Json(engine.project()?.export()))).await
}

#[derive(Deserialize)]
struct Limit {
    #[serde(default = "Limit::default_value")]
    limit: u32,
}

impl Limit {
    const fn default_value() -> u32 {
        50
    }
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
    #[serde(skip_serializing_if = "Option::is_none")]
    reviewed_at: Option<String>,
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
            reviewed_at: set.reviewed_at,
            ids: set.changes.iter().map(|c| c.id).collect(),
        }
    }
}

async fn changes(
    State(app): State<App>,
    Query(Limit { limit }): Query<Limit>,
) -> Result<Json<Vec<ChangeSummary>>, ApiError> {
    let sets = app
        .run(move |engine| engine.history(None, limit.min(500)))
        .await?;
    Ok(Json(sets.into_iter().map(Into::into).collect()))
}

/// Marks change sets as looked at; several, because agents make many small ones.
async fn review(
    State(app): State<App>,
    Json(numbers): Json<Vec<u32>>,
) -> Result<StatusCode, ApiError> {
    app.write(move |engine| numbers.into_iter().try_for_each(|n| engine.review(n)))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn change(
    State(app): State<App>,
    Path(number): Path<u32>,
) -> Result<Json<ChangeSet>, ApiError> {
    app.run(move |engine| engine.change_set(number).map(Json))
        .await
}

/// A change as a person made it in the browser.
#[derive(Deserialize)]
struct Edit {
    ops: Vec<Op>,
    reason: String,
    /// Revision of everything that is changed, as the browser had it when the person began.
    #[serde(default)]
    seen: Seen,
}

async fn apply(State(app): State<App>, Json(edit): Json<Edit>) -> Result<Json<Applied>, ApiError> {
    app.write(move |engine| engine.edit(&edit.ops, &edit.reason, &edit.seen).map(Json))
        .await
}

/// Number of the change set that a write led to, if it changed anything.
#[derive(Serialize)]
struct Done {
    number: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<Id>,
}

async fn undo(State(app): State<App>, Path(number): Path<u32>) -> Result<Json<Done>, ApiError> {
    let number = Some(app.write(move |engine| engine.undo(number)).await?);
    Ok(Json(Done { number, id: None }))
}

async fn root(State(app): State<App>, Path(person): Path<Id>) -> Result<StatusCode, ApiError> {
    app.write(move |engine| engine.set_root(person)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn suggestions(State(app): State<App>) -> Result<Json<Vec<Suggestion>>, ApiError> {
    app.run(|engine| engine.suggestions().map(Json)).await
}

/// Takes the revisions on which the person based the decision.
async fn accept(
    State(app): State<App>,
    Path(number): Path<u32>,
    Json(seen): Json<Seen>,
) -> Result<Json<Applied>, ApiError> {
    app.write(move |engine| engine.accept(number, Some(&seen)).map(Json))
        .await
}

async fn decline(State(app): State<App>, Path(number): Path<u32>) -> Result<StatusCode, ApiError> {
    app.write(move |engine| engine.decline(number)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Upload {
    title: String,
    /// Somebody it shows.
    person: Option<Id>,
}

/// Takes the content of one file as it is.
async fn upload(
    State(app): State<App>,
    Query(Upload { title, person }): Query<Upload>,
    content: Bytes,
) -> Result<Json<Done>, ApiError> {
    let (id, number) = app
        .write(move |engine| {
            Ok(Media::of_project(engine.dir())
                .add_content(&content)
                .map(|stored| engine.add_file(&title, &stored.hash, &stored.extension, person)))
        })
        .await???;
    Ok(Json(Done {
        number,
        id: Some(id),
    }))
}

#[derive(Deserialize)]
struct Size {
    /// Longer side in pixels.
    side: Option<u32>,
}

type Image = (PathBuf, Option<Region>);

/// Everything in the media folder is reached through an entity, so that it is only given to those who may
/// see that entity.
async fn image(
    app: App,
    size: Size,
    find: impl FnOnce(&Media, &Project) -> Result<Image, MediaError> + Send + 'static,
) -> Result<Response, ApiError> {
    let (path, region) = app
        .run(move |engine| {
            let media = Media::of_project(engine.dir());
            let project = engine.project()?;
            Ok(find(&media, &project))
        })
        .await??;
    let options = ViewOptions {
        region,
        max_side: size.side.unwrap_or(2000).clamp(16, 6000),
        ..ViewOptions::default()
    };
    let view = tokio::task::spawn_blocking(move || pramen_media::view(&path, &options))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(([(header::CONTENT_TYPE, "image/jpeg")], view.jpeg).into_response())
}

async fn record_image(
    State(app): State<App>,
    Path((record, part)): Path<(Id, usize)>,
    Query(size): Query<Size>,
) -> Result<Response, ApiError> {
    image(app, size, move |media, project| {
        let images = media.images(project, record)?;
        images
            .into_iter()
            .nth(part)
            .ok_or(MediaError::NoImage(record))
    })
    .await
}

async fn scan_image(
    State(app): State<App>,
    Path((source, scan)): Path<(Id, u32)>,
    Query(size): Query<Size>,
) -> Result<Response, ApiError> {
    image(app, size, move |media, _| {
        Ok((media.scan(source, scan)?, None))
    })
    .await
}

/// The original, unaltered; with `side` a smaller picture of it.
async fn file(
    State(app): State<App>,
    Path(id): Path<Id>,
    Query(size): Query<Size>,
) -> Result<Response, ApiError> {
    if size.side.is_some() {
        return image(app, size, move |media, project| {
            let file = project.file(id).ok_or(MediaError::NoImage(id))?;
            Ok((media.file(file), None))
        })
        .await;
    }
    let (path, extension) = app
        .run(move |engine| {
            let media = Media::of_project(engine.dir());
            let project = engine.project()?;
            let file = project.file(id).ok_or(EngineError::Missing(id))?;
            Ok((media.file(file), file.extension.clone()))
        })
        .await?;
    // Only pictures are shown. Anything else could be a page with a script, so it is downloaded.
    let mime = match extension.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    };
    let content = tokio::fs::read(&path)
        .await
        .map_err(|_| MediaError::Missing(path))?;
    Ok(([(header::CONTENT_TYPE, mime)], content).into_response())
}

/// Tells the browser about every change, whichever process made it.
fn events(
    newest: watch::Receiver<u32>,
    mut stopped: watch::Receiver<bool>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let updates = stream::unfold(newest, |mut newest| async move {
        newest.changed().await.ok()?;
        let number = *newest.borrow_and_update();
        Some((
            Ok(Event::default().event("change").data(number.to_string())),
            newest,
        ))
    });
    let end = async move {
        let _ = stopped.wait_for(|stop| *stop).await;
    };
    Sse::new(updates.take_until(Box::pin(end))).keep_alive(KeepAlive::default())
}

/// Agents write to the project file from their own processes, so the file is what we have to watch.
async fn watch_changes(app: App, mut stopped: watch::Receiver<bool>) {
    let mut version = None;
    loop {
        tokio::select! {
            () = tokio::time::sleep(POLL) => {}
            _ = stopped.changed() => return,
        }
        let state = app
            .run(|engine| Ok((engine.data_version()?, engine.last_change()?)))
            .await;
        match state {
            Ok((seen, newest)) => {
                // The version also changes for things that are no change set, such as a review.
                if version.replace(seen).is_some_and(|old| old != seen)
                    || *app.newest.borrow() != newest
                {
                    app.newest.send_replace(newest);
                }
            }
            Err(error) => tracing::warn!("watching for changes: {}", error.message),
        }
    }
}

#[cfg(not(feature = "embed-web"))]
fn web_ui() -> ServeDir {
    ServeDir::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../pramen-web/dist"))
}

#[cfg(feature = "embed-web")]
fn web_ui() -> Router {
    #[derive(rust_embed::RustEmbed)]
    #[folder = "../pramen-web/dist"]
    struct Dist;

    async fn file(uri: axum::http::Uri) -> Response {
        let path = match uri.path().trim_start_matches('/') {
            "" => "index.html",
            path => path,
        };
        match Dist::get(path) {
            Some(file) => (
                [(header::CONTENT_TYPE, file.metadata.mimetype().to_owned())],
                file.data,
            )
                .into_response(),
            None => ApiError::new(StatusCode::NOT_FOUND, format!("no file {path}")).into_response(),
        }
    }
    Router::new().fallback(file)
}
