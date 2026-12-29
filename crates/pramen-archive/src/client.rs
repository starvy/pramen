//! Single requests, each of them paced and checked for a refusal.

use std::{
    io::Read as _,
    time::{Duration, SystemTime},
};

use ureq::{
    Agent, AsSendBody,
    http::{HeaderMap, Request},
    unversioned::transport::DefaultConnector,
};

use crate::{Access, Address, Error, Result, address::PublicOnly, image::is_markup, turn::Pacer};

const TIMEOUT: Duration = Duration::from_mins(5);
const MAX_REDIRECTS: usize = 5;
const WEB_PAGE: &str =
    "a web page instead of the file, so a bot check, a login or the address of a viewer";

/// Asks hosts for images and data, in turn with all other processes of the user.
///
/// It is not for web pages: one in place of an answer is a bot check or a login and counts as a refusal.
#[derive(Debug)]
pub struct Client {
    agent: Agent,
    access: Access,
}

enum Answer {
    Body(Vec<u8>),
    /// The `Location` header.
    Moved(String),
}

impl Client {
    pub fn new(access: Access) -> Self {
        let config = Agent::config_builder()
            .user_agent(concat!(
                "pramen/",
                env!("CARGO_PKG_VERSION_MAJOR"),
                ".",
                env!("CARGO_PKG_VERSION_MINOR")
            ))
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            // Each step of a redirect is a request that waits for its turn, see `get`.
            .max_redirects(0)
            .max_redirects_will_error(false)
            // A proxy would look hosts up itself, past the check of `PublicOnly`.
            .proxy(None)
            .build();
        let resolver = PublicOnly {
            loopback: access.loopback,
        };
        Self {
            agent: Agent::with_parts(config, DefaultConnector::default(), resolver),
            access,
        }
    }

    /// The body at `address`, at most `limit` bytes. Follows redirects.
    pub fn get(&self, address: &Address, limit: u64) -> Result<Vec<u8>> {
        let mut address = address.clone();
        let mut passed: Vec<String> = Vec::new();
        for _ in 0..=MAX_REDIRECTS {
            let request = Request::get(address.uri()).body(());
            let request = request.map_err(|e| unexpected(&address, e.to_string()))?;
            match self.ask(&address, request, limit) {
                Ok(Answer::Body(bytes)) => return Ok(bytes),
                Ok(Answer::Moved(location)) => {
                    let next = address.join(&location)?;
                    passed.push(address.host().to_owned());
                    address = next;
                }
                Err(error) => {
                    self.refused_beyond(&passed, &error)?;
                    return Err(error);
                }
            }
        }
        Err(unexpected(&address, "too many redirects"))
    }

    /// Sends any other request, such as a query for data. A redirect is an error.
    pub fn send(&self, request: Request<impl AsSendBody>, limit: u64) -> Result<Vec<u8>> {
        let address = request.uri().to_string().parse()?;
        match self.ask(&address, request, limit)? {
            Answer::Body(bytes) => Ok(bytes),
            Answer::Moved(to) => Err(unexpected(&address, format!("a redirect to `{to}`"))),
        }
    }

    /// A host that sends us on to a refusal has refused us as well, or the next scan would start over there.
    fn refused_beyond(&self, passed: &[String], error: &Error) -> Result<()> {
        if let Error::Refused {
            host,
            reason,
            until,
        } = error
        {
            let wait = until.duration_since(SystemTime::now()).ok();
            for earlier in passed.iter().filter(|h| *h != host) {
                let reason = format!("it leads to {host}, which refused us: {reason}");
                Pacer::new(earlier, &self.access)?.refused(&reason, wait);
            }
        }
        Ok(())
    }

    fn ask(
        &self,
        address: &Address,
        request: Request<impl AsSendBody>,
        limit: u64,
    ) -> Result<Answer> {
        let pacer = Pacer::new(address.host(), &self.access)?;
        let _turn = pacer.turn()?;
        let mut response = self
            .agent
            .run(request)
            .map_err(|e| failed(&pacer, address, e))?;
        let status = response.status().as_u16();
        match status {
            200 => {}
            301 | 302 | 303 | 307 | 308 => {
                pacer.answered(true)?;
                return header(response.headers(), "location")
                    .map(|to| Answer::Moved(to.to_owned()))
                    .ok_or_else(|| unexpected(address, "a redirect to nowhere"));
            }
            401 | 403 | 429 | 451 | 503 => {
                let wait = header(response.headers(), "retry-after").and_then(retry_after);
                return Err(pacer.refused(&format!("HTTP {status}"), wait));
            }
            404 | 410 => {
                pacer.answered(true)?;
                return Err(Error::NotFound(format!(
                    "{} has nothing at `{address}` (HTTP {status})",
                    address.host()
                )));
            }
            _ => {
                // Bot checks come with all kinds of numbers.
                let mut start = Vec::new();
                let mut body = response.body_mut().as_reader().take(1000);
                if body.read_to_end(&mut start).is_ok() && is_markup(&start) {
                    return Err(pacer.refused(&format!("HTTP {status} with {WEB_PAGE}"), None));
                }
                pacer.answered(false)?;
                return Err(unexpected(address, format!("HTTP {status}")));
            }
        }
        let body = response.body_mut().with_config().limit(limit).read_to_vec();
        let bytes = match body {
            Ok(bytes) => bytes,
            Err(ureq::Error::BodyExceedsLimit(_)) => {
                pacer.answered(true)?;
                let limit = limit / 1_000_000;
                return Err(unexpected(address, format!("more than {limit} MB")));
            }
            Err(e) => return Err(failed(&pacer, address, e)),
        };
        if is_markup(&bytes) {
            return Err(pacer.refused(WEB_PAGE, None));
        }
        pacer.answered(true)?;
        Ok(Answer::Body(bytes))
    }
}

/// What a request without a complete answer means.
fn failed(pacer: &Pacer<'_>, address: &Address, error: ureq::Error) -> Error {
    let message = match error {
        ureq::Error::Other(inner) => match inner.downcast::<Error>() {
            Ok(ours) => return *ours,
            Err(other) => other.to_string(),
        },
        ureq::Error::HostNotFound => "no such host, or this computer is offline".to_owned(),
        error => match pacer.answered(false) {
            Err(refused) => return refused,
            Ok(()) => error.to_string(),
        },
    };
    Error::Network {
        host: address.host().to_owned(),
        message,
    }
}

fn unexpected(address: &Address, message: impl Into<String>) -> Error {
    Error::Unexpected {
        host: address.host().to_owned(),
        message: message.into(),
    }
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

/// Seconds or a date.
fn retry_after(value: &str) -> Option<Duration> {
    let value = value.trim();
    if let Ok(seconds) = value.parse() {
        return Some(Duration::from_secs(seconds));
    }
    let until = httpdate::parse_http_date(value).ok()?;
    until.duration_since(SystemTime::now()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::{Answer, Mock, jpeg};

    const LIMIT: u64 = 1000;

    fn client() -> (tempfile::TempDir, Client) {
        let dir = tempfile::tempdir().unwrap();
        let client = Client::new(Access::for_tests(dir.path()));
        (dir, client)
    }

    #[test]
    fn refusals_are_told_from_other_errors() {
        for (answer, refused) in [
            (Answer::status(403), true),
            (Answer::status(429), true),
            (Answer::status(451), true),
            (Answer::status(503), true),
            (Answer::ok(b"<html>").with_status(202), true),
            (Answer::ok(b"<html>").with_status(404), false),
            (Answer::ok(b"\n<!DOCTYPE html>Are you a robot?"), true),
            (Answer::status(404), false),
            (Answer::status(500), false),
            (Answer::ok(&[7; 2000]), false),
        ] {
            let mock = Mock::start(move |_| answer.clone());
            let (_dir, client) = client();
            let error = client.get(&mock.address("/1"), LIMIT).unwrap_err();
            assert_eq!(matches!(error, Error::Refused { .. }), refused, "{error}");
            assert!(client.get(&mock.address("/2"), LIMIT).is_err());
            let expected = if refused { 1 } else { 2 };
            assert_eq!(mock.requests().len(), expected, "{error}");
        }
    }

    #[test]
    fn a_host_that_keeps_saying_no_is_left_alone() {
        let mock = Mock::start(|_| Answer::status(400));
        let (_dir, client) = client();
        for _ in 0..5 {
            client.get(&mock.address("/"), LIMIT).unwrap_err();
        }
        assert_eq!(mock.requests().len(), 3);
    }

    #[test]
    fn the_time_to_retry_may_be_a_date() {
        assert_eq!(retry_after(" 120 "), Some(Duration::from_mins(2)));
        let date = httpdate::fmt_http_date(SystemTime::now() + Duration::from_hours(5));
        assert!(retry_after(&date).unwrap() > Duration::from_hours(4));
        assert_eq!(retry_after("soon"), None);
    }

    #[test]
    fn a_redirect_to_a_refusal_closes_both_hosts() {
        let mock = Mock::start(|path| match path {
            "/image" => Answer::ok(&jpeg()),
            "/moved" => Answer::moved("/image"),
            _ => Answer::status(403),
        });
        let (_dir, client) = client();
        assert_eq!(client.get(&mock.address("/moved"), LIMIT).unwrap(), jpeg());

        // The same server under another name.
        let elsewhere = mock
            .address("/login")
            .to_string()
            .replace("127.0.0.1", "localhost");
        let sending_on = Mock::start(move |_| Answer::moved(&elsewhere));
        let error = client.get(&sending_on.address("/1"), LIMIT).unwrap_err();
        assert!(matches!(&error, Error::Refused { host, .. } if host == "localhost"));
        let sent = mock.requests().len();
        let error = client.get(&mock.address("/image"), LIMIT).unwrap_err();
        assert!(error.to_string().contains("leads to localhost"), "{error}");
        assert_eq!(mock.requests().len(), sent);
    }

    #[test]
    fn private_addresses_are_refused_even_after_a_redirect() {
        let (_dir, client) = client();
        for inside in ["http://10.0.0.1/", "http://169.254.169.254/latest"] {
            let mock = Mock::start(move |_| Answer::moved(inside));
            for address in [inside.parse().unwrap(), mock.address("/")] {
                let error = client.get(&address, LIMIT).unwrap_err();
                assert!(matches!(error, Error::Address { .. }), "{error}");
            }
        }

        // Only tests may ask this computer.
        let mock = Mock::start(|_| Answer::ok(&jpeg()));
        let dir = tempfile::tempdir().unwrap();
        let client = Client::new(Access {
            loopback: false,
            ..Access::for_tests(dir.path())
        });
        let by_name = mock
            .address("/")
            .to_string()
            .replace("127.0.0.1", "localhost");
        for address in [mock.address("/"), by_name.parse().unwrap()] {
            let error = client.get(&address, LIMIT).unwrap_err();
            assert!(error.to_string().contains("private network"), "{error}");
        }
        assert!(mock.requests().is_empty());
    }
}
