//! Pictures and documents. Everything in the media folder is reached through an entity, so that it is
//! only given to those who may see that entity.

use std::{path::PathBuf, time::UNIX_EPOCH};

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use pramen_core::{Id, Project, Region};
use pramen_engine::{EngineError, Session};
use pramen_map::Atlas;
use pramen_media::{Media, MediaError, ViewOptions};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use tokio::sync::Semaphore;

use crate::{
    App,
    auth::By,
    error::{Path, Problem, Query},
};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/map/{sheet}", get(sheet))
        .route("/files/{file}", get(file))
        .route("/faces/{file}/{person}", get(face))
        .route("/records/{record}/{part}", get(record_image))
        .route("/scans/{source}/{scan}", get(scan_image))
}

#[derive(Deserialize)]
struct Size {
    /// Longer side in pixels.
    side: Option<u32>,
}

/// Pictures that are made at the same time. A large one takes hundreds of megabytes for a moment, and a
/// single program could ask for a hundred.
static MAKING: Semaphore = Semaphore::const_new(4);

type Image = (PathBuf, Option<Region>);

/// The browser keeps a picture for a minute, and after that asks whether it is still the same: drawing it
/// anew from a scan is the slowest thing the server does.
const KEEP: &str = "private, max-age=60";

/// Changes with the file, the part that is shown and the size.
fn tag(path: &std::path::Path, options: &ViewOptions) -> Option<String> {
    let file = std::fs::metadata(path).ok()?;
    let changed = file.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let what = format!(
        "{} {} {} {:?} {}",
        path.display(),
        file.len(),
        changed.as_nanos(),
        options.region,
        options.max_side
    );
    let hash = Sha256::digest(what);
    let start = hash
        .first_chunk()
        .map(|start| u128::from_be_bytes(*start))?;
    Some(format!("\"{start:x}\""))
}

async fn image(
    app: App,
    by: Session,
    size: Size,
    headers: &HeaderMap,
    find: impl FnOnce(&Media, &Project) -> Result<Image, MediaError> + Send + 'static,
) -> Result<Response, Problem> {
    let (path, region) = app
        .run(by, move |engine| {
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
    let tag = tag(&path, &options).and_then(|tag| HeaderValue::try_from(tag).ok());
    let keep = [(header::CACHE_CONTROL, HeaderValue::from_static(KEEP))];
    let tag = tag.map(|tag| [(header::ETAG, tag)]);
    if let Some([(_, tag)]) = &tag
        && headers.get(header::IF_NONE_MATCH) == Some(tag)
    {
        return Ok((
            StatusCode::NOT_MODIFIED,
            keep,
            [(header::ETAG, tag.clone())],
        )
            .into_response());
    }
    let turn = MAKING.acquire().await.map_err(Problem::internal)?;
    let view = tokio::task::spawn_blocking(move || {
        // It goes on when nobody waits for it any more, so it keeps its turn.
        let _turn = turn;
        pramen_media::view(&path, &options)
    })
    .await
    .map_err(Problem::internal)??;
    let mut response = (keep, [(header::CONTENT_TYPE, "image/jpeg")], view.jpeg).into_response();
    if let Some([(name, tag)]) = tag {
        response.headers_mut().insert(name, tag);
    }
    Ok(response)
}

async fn record_image(
    State(app): State<App>,
    By(by): By,
    Path((record, part)): Path<(Id, usize)>,
    Query(size): Query<Size>,
    headers: HeaderMap,
) -> Result<Response, Problem> {
    image(app, by, size, &headers, move |media, project| {
        let images = media.images(project, record)?;
        images
            .into_iter()
            .nth(part)
            .unwrap_or(Err(MediaError::NoImage(record)))
            .map(|image| (image.path, image.region))
    })
    .await
}

/// The part of a photograph that shows one person, or all of it if nobody marked where they are.
async fn face(
    State(app): State<App>,
    By(by): By,
    Path((file, person)): Path<(Id, Id)>,
    Query(size): Query<Size>,
    headers: HeaderMap,
) -> Result<Response, Problem> {
    image(app, by, size, &headers, move |media, project| {
        let picture = project.file(file).ok_or(MediaError::NoImage(file))?;
        let shown = picture.people.iter().find(|d| d.person == person);
        let shown = shown.ok_or(MediaError::NoImage(file))?;
        Ok((media.file(picture), shown.region))
    })
    .await
}

async fn scan_image(
    State(app): State<App>,
    By(by): By,
    Path((source, scan)): Path<(Id, u32)>,
    Query(size): Query<Size>,
    headers: HeaderMap,
) -> Result<Response, Problem> {
    image(app, by, size, &headers, move |media, project| {
        // A source that somebody may not see looks like one without scans.
        project.source(source).ok_or(MediaError::NoScan {
            source_id: source,
            scan,
        })?;
        Ok((media.scan(source, scan)?, None))
    })
    .await
}

/// A drawing of the land. It shows where the family lived, so it needs a signed-in browser like everything.
async fn sheet(
    State(app): State<App>,
    By(by): By,
    Path(name): Path<String>,
) -> Result<Response, Problem> {
    let path = app
        .run(by, move |engine| {
            Ok(Atlas::of_project(engine.dir()).image(&name))
        })
        .await?;
    let path = path.ok_or_else(|| Problem::new(StatusCode::NOT_FOUND, "no such sheet"))?;
    let content = tokio::fs::read(&path)
        .await
        .map_err(|_| MediaError::Missing(path))?;
    Ok(([(header::CONTENT_TYPE, "image/jpeg")], content).into_response())
}

/// The original, unaltered; with `side` a smaller picture of it.
async fn file(
    State(app): State<App>,
    By(by): By,
    Path(id): Path<Id>,
    Query(size): Query<Size>,
    headers: HeaderMap,
) -> Result<Response, Problem> {
    if size.side.is_some() {
        return image(app, by, size, &headers, move |media, project| {
            let file = project.file(id).ok_or(MediaError::NoImage(id))?;
            Ok((media.file(file), None))
        })
        .await;
    }
    let (path, extension) = app
        .run(by, move |engine| {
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
