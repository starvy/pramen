use std::{env, path::PathBuf};

use crate::{Error, Pace, Paces, Result};

/// Where the pace towards hosts and their refusals are remembered.
///
/// This has to be the same place for every process of the user, because archives count per IP address.
#[derive(Debug, Clone)]
pub struct Access {
    pub(crate) state_dir: PathBuf,
    pub(crate) paces: Paces,
    /// Whether this computer may be asked, which only tests do.
    pub(crate) loopback: bool,
}

impl Access {
    /// The user's state and configuration folders.
    pub fn of_user() -> Result<Self> {
        Ok(Self {
            state_dir: user_dir("XDG_STATE_HOME", ".local/state")?,
            paces: Paces::of_user()?,
            loopback: false,
        })
    }

    /// For tests against a server on this computer: everything is kept in `dir`, and requests follow each
    /// other without a pause unless `dir` holds a pace for the host.
    pub fn for_tests(dir: impl Into<PathBuf>) -> Self {
        let state_dir = dir.into();
        Self {
            paces: Paces::new(state_dir.join("pace.json"), Pace::UNPAUSED),
            state_dir,
            loopback: true,
        }
    }

    pub fn paces(&self) -> &Paces {
        &self.paces
    }
}

pub(crate) fn user_dir(variable: &str, default: &str) -> Result<PathBuf> {
    let base = env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(env::home_dir()?.join(default)))
        .ok_or(Error::NoHome)?;
    Ok(base.join("pramen"))
}
