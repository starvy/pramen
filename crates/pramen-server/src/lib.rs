//! Local web server: the HTTP API, MCP over HTTP, media and the web UI.
//!
//! It listens on the loopback interface only and lets nobody in without a token or a signed-in browser, see
//! [`auth`]. It has no rules about the project; those are in the engine.

mod api;
mod auth;
mod error;
mod events;
mod languages;
mod media;
mod reading;
mod ui;

use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex, PoisonError},
};

use axum::{Router, middleware, routing::get};
use pramen_engine::{Engine, EngineError, Presence, Session};
use tokio::{net::TcpListener, sync::watch};

pub use auth::Key;
use error::Problem;
pub use languages::{LANGUAGES, is_language};

#[derive(Clone)]
struct App {
    engine: Arc<Mutex<Engine>>,
    /// Number of the newest change set. Sent again when something else changed.
    newest: watch::Sender<u32>,
    /// Agents at work.
    working: watch::Sender<Vec<Presence>>,
    key: Key,
}

impl App {
    /// Runs a use case in the name of `by`.
    async fn run<T: Send + 'static>(
        &self,
        by: Session,
        work: impl FnOnce(&mut Engine) -> Result<T, EngineError> + Send + 'static,
    ) -> Result<T, Problem> {
        self.engine(|engine| {
            engine.act_as(by);
            work(engine)
        })
        .await
    }

    /// Like [`Self::run`] for a use case that writes; every open browser learns of it at once.
    async fn write<T: Send + 'static>(
        &self,
        by: Session,
        work: impl FnOnce(&mut Engine) -> Result<T, EngineError> + Send + 'static,
    ) -> Result<T, Problem> {
        let (done, newest) = self
            .run(by, |engine| Ok((work(engine)?, engine.last_change()?)))
            .await?;
        self.newest.send_replace(newest);
        Ok(done)
    }

    /// The engine as somebody left it, for what is done in nobody's name. It works off the async threads,
    /// because `SQLite` blocks.
    async fn engine<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Engine) -> Result<T, EngineError> + Send + 'static,
    ) -> Result<T, Problem> {
        let engine = Arc::clone(&self.engine);
        tokio::task::spawn_blocking(move || {
            // The engine holds no state that a panic could leave half-changed: SQLite rolls back.
            work(&mut engine.lock().unwrap_or_else(PoisonError::into_inner))
        })
        .await
        .map_err(Problem::internal)?
        .map_err(Problem::from)
    }
}

/// Serves the project until `shutdown` completes. Port 0 picks a free one; `ready` gets the address and the
/// way in for the owner. If it is `locked`, browsers need a key that nobody else knows.
pub async fn serve(
    engine: Engine,
    port: u16,
    locked: bool,
    ready: impl FnOnce(SocketAddr, &Key),
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let address = listener.local_addr()?;
    // Open event streams would keep a graceful shutdown waiting forever, so they end with it.
    let (stop, stopped) = watch::channel(false);
    let secret = locked.then(pramen_engine::secret).transpose();
    let key = Key::new(secret.map_err(std::io::Error::other)?, address.port());
    let router = router(engine, key.clone(), stopped).map_err(std::io::Error::other)?;
    ready(address, &key);
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            shutdown.await;
            let _ = stop.send(true);
        })
        .await
}

/// The whole application. `stopped` turning true ends the event streams.
pub fn router(
    engine: Engine,
    key: Key,
    stopped: watch::Receiver<bool>,
) -> Result<Router, EngineError> {
    let newest = watch::Sender::new(engine.last_change()?);
    let working = watch::Sender::new(engine.working());
    let engine = Arc::new(Mutex::new(engine));
    let mcp = pramen_mcp::over_http(Arc::clone(&engine));
    let app = App {
        engine,
        newest,
        working,
        key,
    };
    tokio::spawn(events::watch_changes(app.clone(), stopped.clone()));
    let private = Router::new()
        .nest("/api/v1", api::routes(stopped))
        .nest("/media", media::routes())
        .route_service("/mcp", mcp)
        .route_layer(middleware::from_fn_with_state(
            app.clone(),
            auth::authenticate,
        ));
    Ok(Router::new()
        .route("/api/v1/openapi.json", get(api::description))
        .merge(private)
        .fallback_service(ui::files())
        .layer(middleware::from_fn_with_state(app.clone(), auth::door))
        .layer(middleware::from_fn(auth::guard))
        .with_state(app))
}
