//! The files of the web UI.

#[cfg(not(feature = "embed-web"))]
pub fn files() -> tower_http::services::ServeDir {
    tower_http::services::ServeDir::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../pramen-web/dist"))
}

#[cfg(feature = "embed-web")]
pub fn files() -> axum::Router {
    use axum::{
        http::{StatusCode, header},
        response::{IntoResponse, Response},
    };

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
            None => crate::error::Problem::new(StatusCode::NOT_FOUND, format!("no file {path}"))
                .into_response(),
        }
    }
    axum::Router::new().fallback(file)
}
