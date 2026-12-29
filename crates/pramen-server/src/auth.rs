//! Who sends a request, and requests that nobody may send.
//!
//! A program sends a token as `Authorization: Bearer …`. The owner's browser has a cookie, which it gets
//! by opening the link that `pramen serve` prints; so neither another user of this computer nor an agent
//! that finds the port can act as the owner.

use axum::{
    extract::{FromRequestParts, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header, request::Parts},
    middleware::Next,
    response::{Html, IntoResponse, Redirect, Response},
};
use pramen_engine::Session;
use sha2::{Digest as _, Sha256};

use crate::{App, error::Problem};

/// Header a browser only sends for our own scripts, never for a plain form or link from elsewhere.
const CSRF_HEADER: &str = "x-pramen";
/// How long a browser stays signed in.
const DAYS: u16 = 90;

/// Refuses requests from other websites and says to browsers what our answers may do.
///
/// A page anywhere on the internet can make a browser send requests to localhost. The `Host` check stops
/// pages that point their own domain at this computer. [`authenticate`] does the rest.
pub async fn guard(request: Request, next: Next) -> Response {
    let mut response = if named(request.headers(), header::HOST).is_some_and(is_local) {
        next.run(request).await
    } else {
        Problem::new(
            StatusCode::FORBIDDEN,
            "open pramen through http://localhost or http://127.0.0.1",
        )
        .into_response()
    };
    let headers = response.headers_mut();
    for (name, value) in [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (
            HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
        (header::REFERRER_POLICY, "no-referrer"),
        (
            header::CONTENT_SECURITY_POLICY,
            // The generated loader of the web UI is an inline module that starts WebAssembly.
            "default-src 'self'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; \
             style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'",
        ),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

/// Finds out who sends the request; the handlers get it as [`Session`]. Nobody else gets further.
pub async fn authenticate(
    State(app): State<App>,
    mut request: Request,
    next: Next,
) -> Result<Response, Problem> {
    let headers = request.headers();
    let secret = if headers.contains_key(header::AUTHORIZATION) {
        // Another website cannot send this header, because we never allow it to.
        named(headers, header::AUTHORIZATION)
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, token)| token.trim().to_owned())
    } else {
        let secret = cookie(headers, &app.key.cookie).map(str::to_owned);
        // A cookie comes along whichever website sends the request.
        if secret.is_some() && !matches!(*request.method(), Method::GET | Method::HEAD) {
            own_script(headers)?;
        }
        secret
    };
    let Some(secret) = secret else {
        return Err(Problem::new(
            StatusCode::UNAUTHORIZED,
            "send a token as `Authorization: Bearer …`, made with `pramen token add`; in a browser open \
             the link that `pramen serve` printed",
        ));
    };
    let session = app.engine(move |engine| engine.session(&secret)).await?;
    request.extensions_mut().insert(session);
    Ok(next.run(request).await)
}

/// A write needs a header that a form cannot send and that a script of another website may only send if we
/// said so, which we never do. Browsers also name the website in `Origin`.
fn own_script(headers: &HeaderMap) -> Result<(), Problem> {
    let refuse = |why| Err(Problem::new(StatusCode::FORBIDDEN, why));
    if !headers.contains_key(CSRF_HEADER) {
        return refuse("requests that change something need the header `x-pramen: 1`");
    }
    // `null` and what cannot be read are not ours either.
    let ours = named(headers, header::ORIGIN)
        .and_then(|origin| origin.strip_prefix("http://"))
        .is_some_and(is_local);
    if headers.contains_key(header::ORIGIN) && !ours {
        return refuse("another website cannot change the project");
    }
    Ok(())
}

/// The key in the link that signs in the owner. It is new with every start of the server.
#[derive(Clone)]
pub struct Key {
    secret: String,
    /// Name of the cookie. Browsers keep one of a name for all ports of a computer, so with the port in it
    /// two projects that are served at the same time do not sign each other out.
    cookie: String,
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(…)")
    }
}

impl Key {
    pub fn new(secret: String, port: u16) -> Self {
        let cookie = format!("pramen-{port}");
        Self { secret, cookie }
    }

    pub fn path(&self) -> String {
        format!("/?key={}", self.secret)
    }

    fn opens(&self, query: &str) -> bool {
        // Comparing hashes takes the same time however much of the key is right.
        let hash = |text: &str| Sha256::digest(text);
        query
            .split('&')
            .filter_map(|pair| pair.strip_prefix("key="))
            .any(|key| hash(key) == hash(&self.secret))
    }
}

/// The front door: signs in who comes with the key, and explains to others how to get in.
pub async fn door(State(app): State<App>, request: Request, next: Next) -> Response {
    if request.uri().path() != "/" {
        return next.run(request).await;
    }
    if app.key.opens(request.uri().query().unwrap_or_default()) {
        return match app.engine(|engine| engine.add_browser(DAYS)).await {
            Ok(secret) => {
                let age = u32::from(DAYS) * 24 * 60 * 60;
                let name = app.key.cookie;
                let cookie =
                    format!("{name}={secret}; Path=/; HttpOnly; SameSite=Strict; Max-Age={age}");
                // Without the key in the address, so that it is not kept in bookmarks.
                ([(header::SET_COOKIE, cookie)], Redirect::to("/")).into_response()
            }
            Err(problem) => problem.into_response(),
        };
    }
    let known = match cookie(request.headers(), &app.key.cookie).map(str::to_owned) {
        Some(secret) => app
            .engine(move |engine| engine.session(&secret))
            .await
            .is_ok(),
        None => false,
    };
    if known {
        next.run(request).await
    } else {
        (StatusCode::UNAUTHORIZED, Html(include_str!("door.html"))).into_response()
    }
}

/// For handlers, which only run once [`authenticate`] has put it there.
pub struct By(pub Session);

impl<S: Send + Sync> FromRequestParts<S> for By {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Problem> {
        let session = parts.extensions.get::<Session>().cloned();
        session
            .map(Self)
            .ok_or_else(|| Problem::internal("a route without authentication"))
    }
}

fn named(headers: &HeaderMap, name: HeaderName) -> Option<&str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(name)?.strip_prefix('='))
}

/// Whether `host`, with or without a port, is this computer.
fn is_local(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    matches!(name, "localhost" | "127.0.0.1")
}
