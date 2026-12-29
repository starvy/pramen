use std::{io, path::PathBuf, time::SystemTime};

/// Messages are written for an agent that has to decide what to do next.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("`{address}` cannot be fetched: {problem}")]
    Address { address: String, problem: String },
    #[error("{0}")]
    NotFound(String),
    /// The host asked us to stop, now or during an earlier run.
    #[error(
        "{host} refused us: {reason}. pramen leaves it alone for {}. Do not try another address, tool or \
         identity to get in; tell the owner and work on something else. Only the owner decides about the pace",
        wait(*until)
    )]
    Refused {
        host: String,
        reason: String,
        until: SystemTime,
    },
    #[error("{host} cannot be reached: {message}")]
    Network { host: String, message: String },
    #[error("unexpected answer from {host}: {message}")]
    Unexpected { host: String, message: String },
    #[error("{0}")]
    Pace(String),
    #[error("no home folder to remember the pace towards archives in; set HOME")]
    NoHome,
    #[error("{}: {source}", path.display())]
    File { path: PathBuf, source: io::Error },
}

impl Error {
    pub(crate) fn file(path: impl Into<PathBuf>) -> impl FnOnce(io::Error) -> Self {
        let path = path.into();
        move |source| Self::File { path, source }
    }
}

fn wait(until: SystemTime) -> String {
    let left = until.duration_since(SystemTime::now()).unwrap_or_default();
    match left.as_secs().div_ceil(60) {
        minutes @ 0..=120 => format!("{minutes} min"),
        minutes => format!("{} h", minutes.div_ceil(60)),
    }
}
