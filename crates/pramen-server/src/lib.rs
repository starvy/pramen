//! Local web server: JSON API, live events, media and the web UI.
//!
//! There are no accounts yet, so the server trusts whoever reaches it. Two rules keep that safe on a
//! personal computer: it listens on the loopback interface only, and it refuses requests that a foreign
//! website could make a browser send (see [`guard`]).

use std::{
    convert::Infallible,
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::{self, Next},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};
use futures::{Stream, StreamExt as _, stream};
use pramen_core::{Actor, ChangeSet, Id, Project, Region, project::Export};
use pramen_engine::{Engine, EngineError};
use pramen_media::{Media, MediaError, ViewOptions};
use serde::{Deserialize, Serialize};
use tokio::{net::TcpListener, sync::watch};
use tower_http::services::ServeDir;

/// Header a browser only sends for our own scripts, never for a plain form or link from elsewhere.
const CSRF_HEADER: &str = "x-pramen";
const POLL: Duration = Duration::from_millis(500);

#[derive(Clone)]
struct App {
    engine: Arc<Mutex<Engine>>,
    /// Number of the newest change set.
    newest: watch::Receiver<u32>,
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
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(ApiError::from)
    }
}

struct ApiError(StatusCode, String);

impl From<EngineError> for ApiError {
    fn from(error: EngineError) -> Self {
        let status = match &error {
            EngineError::Missing(_)
            | EngineError::Store(pramen_engine::StoreError::NoChange(_)) => StatusCode::NOT_FOUND,
            EngineError::Store(_) => StatusCode::INTERNAL_SERVER_ERROR,
            EngineError::UndoConflict { .. } => StatusCode::CONFLICT,
            EngineError::ReadOnly | EngineError::PersonOnly(_) => StatusCode::FORBIDDEN,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        };
        Self(status, error.to_string())
    }
}

impl From<MediaError> for ApiError {
    fn from(error: MediaError) -> Self {
        let status = match &error {
            MediaError::Missing(_) | MediaError::NoScan { .. } | MediaError::NoImage(_) => {
                StatusCode::NOT_FOUND
            }
            MediaError::WrongKind { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self(status, error.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if self.0.is_server_error() {
            tracing::error!("{}", self.1);
        }
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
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
pub fn router(engine: Engine, stopped: watch::Receiver<bool>) -> Result<Router, EngineError> {
    let (sender, newest) = watch::channel(engine.last_change()?);
    let app = App {
        engine: Arc::new(Mutex::new(engine)),
        newest,
    };
    tokio::spawn(watch_changes(app.clone(), sender, stopped.clone()));
    let api = Router::new()
        .route("/project", get(project))
        .route("/changes", get(changes))
        .route("/changes/{number}/review", post(review))
        .route(
            "/events",
            get(move |State(app): State<App>| async move { events(app, stopped) }),
        )
        .fallback(|| async { ApiError(StatusCode::NOT_FOUND, "no such endpoint".to_owned()) });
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
/// pages that point their own domain at this computer, and the header check stops blind writes.
async fn guard(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let refuse = |why: &str| ApiError(StatusCode::FORBIDDEN, why.to_owned()).into_response();
    if !is_local_host(headers) {
        return refuse("open pramen through http://localhost or http://127.0.0.1");
    }
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    if !reads && !headers.contains_key(CSRF_HEADER) {
        return refuse("requests that change something need the header `x-pramen: 1`");
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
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

fn is_local_host(headers: &HeaderMap) -> bool {
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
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

async fn review(State(app): State<App>, Path(number): Path<u32>) -> Result<StatusCode, ApiError> {
    app.run(move |engine| engine.review(number)).await?;
    Ok(StatusCode::NO_CONTENT)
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
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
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
    app: App,
    mut stopped: watch::Receiver<bool>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let updates = stream::unfold(app.newest, |mut newest| async move {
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
async fn watch_changes(app: App, sender: watch::Sender<u32>, mut stopped: watch::Receiver<bool>) {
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
                    || *sender.borrow() != newest
                {
                    sender.send_replace(newest);
                }
            }
            Err(ApiError(_, message)) => tracing::warn!("watching for changes: {message}"),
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
            None => ApiError(StatusCode::NOT_FOUND, format!("no file {path}")).into_response(),
        }
    }
    Router::new().fallback(file)
}
