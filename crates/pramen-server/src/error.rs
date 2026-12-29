//! Failures as `application/problem+json` (RFC 9457), also those of reading a request.

use axum::{
    Json,
    extract::{
        FromRequest, FromRequestParts,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use pramen_core::Id;
use pramen_engine::{EngineError, StoreError};
use pramen_map::MapError;
use pramen_media::MediaError;
use serde_json::json;

#[derive(Debug)]
pub struct Problem {
    pub status: StatusCode,
    pub detail: String,
    /// What was changed by somebody else, and by which change set.
    conflict: Option<(Id, u32)>,
}

impl Problem {
    pub fn new(status: StatusCode, detail: impl Into<String>) -> Self {
        Self {
            status,
            detail: detail.into(),
            conflict: None,
        }
    }

    pub fn internal(error: impl std::fmt::Display) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
    }
}

impl From<EngineError> for Problem {
    fn from(error: EngineError) -> Self {
        let status = match &error {
            EngineError::Missing(_)
            | EngineError::Store(StoreError::NoChange(_) | StoreError::NoSuggestion(_)) => {
                StatusCode::NOT_FOUND
            }
            EngineError::Store(StoreError::Erased(_))
            | EngineError::UndoConflict { .. }
            | EngineError::Conflict { .. } => StatusCode::CONFLICT,
            EngineError::Store(_) | EngineError::NoRandomness(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
            EngineError::UnknownToken => StatusCode::UNAUTHORIZED,
            EngineError::ReadOnly
            | EngineError::Limited(_)
            | EngineError::PersonOnly(_)
            | EngineError::UndoPerson(_) => StatusCode::FORBIDDEN,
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

impl From<MediaError> for Problem {
    fn from(error: MediaError) -> Self {
        let status = match &error {
            MediaError::Missing(_) | MediaError::NoScan { .. } | MediaError::NoImage(_) => {
                StatusCode::NOT_FOUND
            }
            MediaError::WrongKind { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            MediaError::UnknownContent => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let detail = match error {
            // Where the project lies on this computer is not for everybody with a token.
            MediaError::Missing(_) => "its file is not in the media folder".to_owned(),
            error => error.to_string(),
        };
        Self::new(status, detail)
    }
}

impl From<MapError> for Problem {
    fn from(error: MapError) -> Self {
        let status = match &error {
            MapError::NoPlaces => StatusCode::UNPROCESSABLE_ENTITY,
            // The fault is with the service or the connection.
            MapError::Download(_) | MapError::Tile(_) | MapError::Answer(_) => {
                StatusCode::BAD_GATEWAY
            }
            MapError::Io { .. } => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self::new(status, error.to_string())
    }
}

#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(Problem))]
pub struct Path<T>(pub T);

#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(Problem))]
pub struct Query<T>(pub T);

/// A JSON body.
#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(Problem))]
pub struct Body<T>(pub T);

macro_rules! from_rejection {
    ($($rejection:ty),*) => {$(
        impl From<$rejection> for Problem {
            fn from(rejection: $rejection) -> Self {
                Self::new(rejection.status(), rejection.body_text())
            }
        }
    )*};
}
from_rejection!(JsonRejection, PathRejection, QueryRejection);

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let detail = if self.status == StatusCode::INTERNAL_SERVER_ERROR {
            // The cause may name files of this computer; whoever runs the server finds it in the log.
            tracing::error!("{}", self.detail);
            "something went wrong inside pramen; its log says what".to_owned()
        } else {
            self.detail
        };
        let mut body = json!({
            "title": self.status.canonical_reason(),
            "status": self.status.as_u16(),
            "detail": detail,
        });
        if let Some((id, by)) = self.conflict {
            body["conflict"] = json!({ "id": id, "by": by });
        }
        let mut response = (self.status, Json(body)).into_response();
        let headers = response.headers_mut();
        headers.insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("application/problem+json"),
        );
        if self.status == StatusCode::UNAUTHORIZED {
            headers.insert(
                header::WWW_AUTHENTICATE,
                header::HeaderValue::from_static("Bearer"),
            );
        }
        response
    }
}
