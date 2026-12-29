//! How fast a host may be asked, which only the owner of the computer decides.

use std::{collections::BTreeMap, fmt, fs, io, path::PathBuf, time::Duration};

use serde::{Deserialize, Serialize};

use crate::{Error, Result, access::user_dir, address::host_name, file::write_atomically};

/// Pause between the starts of two requests to a host, and how many may run at once.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Unchecked")]
pub struct Pace {
    /// In seconds.
    every: f64,
    parallel: usize,
}

/// A pace as somebody may have typed it into the file.
#[derive(Deserialize)]
struct Unchecked {
    every: f64,
    parallel: usize,
}

impl Pace {
    pub(crate) const UNPAUSED: Self = Self {
        every: 0.0,
        ..Self::DEFAULT
    };
    /// Suits an archive whose scans are megabytes read from slow storage.
    pub const DEFAULT: Self = Self {
        every: 2.0,
        parallel: 2,
    };
    pub const MIN_EVERY: f64 = 0.2;
    /// With all requests of [`Self::MAX_PARALLEL`] waiting, still well below the longest queue.
    pub const MAX_EVERY: f64 = 60.0;
    pub const MAX_PARALLEL: usize = 8;

    pub fn new(every: f64, parallel: usize) -> Result<Self> {
        if !(Self::MIN_EVERY..=Self::MAX_EVERY).contains(&every) {
            return Err(Error::Pace(format!(
                "a request every {every} s is not possible; use {} to {} seconds",
                Self::MIN_EVERY,
                Self::MAX_EVERY
            )));
        }
        if !(1..=Self::MAX_PARALLEL).contains(&parallel) {
            return Err(Error::Pace(format!(
                "{parallel} requests at once are not possible; use 1 to {}",
                Self::MAX_PARALLEL
            )));
        }
        Ok(Self { every, parallel })
    }

    /// Seconds between the starts of two requests.
    pub fn every(self) -> f64 {
        self.every
    }

    /// Requests that may run at the same time.
    pub fn parallel(self) -> usize {
        self.parallel
    }

    pub(crate) fn interval_ms(self) -> u64 {
        u64::try_from(Duration::from_secs_f64(self.every).as_millis()).unwrap_or(u64::MAX)
    }
}

impl TryFrom<Unchecked> for Pace {
    type Error = Error;

    fn try_from(pace: Unchecked) -> Result<Self> {
        Self::new(pace.every, pace.parallel)
    }
}

impl fmt::Display for Pace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "every {} s, {} parallel", self.every, self.parallel)
    }
}

/// The file with the hosts that have a pace of their own.
#[derive(Debug, Clone)]
pub struct Paces {
    file: PathBuf,
    default: Pace,
}

impl Paces {
    /// Amazon hands out open data for as many requests as anybody makes; the hills of the map come from there.
    const OPEN_DATA: (&str, Pace) = (
        "s3.amazonaws.com",
        Pace {
            every: Pace::MIN_EVERY,
            parallel: Pace::MAX_PARALLEL,
        },
    );

    /// `pramen/pace.json` in the user's configuration folder.
    pub fn of_user() -> Result<Self> {
        let folder = user_dir("XDG_CONFIG_HOME", ".config")?;
        Ok(Self::new(folder.join("pace.json"), Pace::DEFAULT))
    }

    pub(crate) fn new(file: PathBuf, default: Pace) -> Self {
        Self { file, default }
    }

    /// The hosts with a pace of their own.
    pub fn all(&self) -> Result<BTreeMap<String, Pace>> {
        match fs::read(&self.file) {
            // Falling back to the default could be faster than the owner allowed.
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| Error::file(&self.file)(e.into()))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(e) => Err(Error::file(&self.file)(e)),
        }
    }

    pub fn get(&self, host: &str) -> Result<Pace> {
        let host = checked(host)?;
        Ok(self.all()?.get(&host).copied().unwrap_or_else(|| {
            let (open, pace) = Self::OPEN_DATA;
            if host == open { pace } else { self.default }
        }))
    }

    pub fn set(&self, host: &str, pace: Pace) -> Result<()> {
        let mut all = self.all()?;
        all.insert(checked(host)?, pace);
        self.save(&all)
    }

    /// Gives a host the default pace again; `false` if it had no other.
    pub fn reset(&self, host: &str) -> Result<bool> {
        let mut all = self.all()?;
        let had = all.remove(&checked(host)?).is_some();
        if had {
            self.save(&all)?;
        }
        Ok(had)
    }

    fn save(&self, all: &BTreeMap<String, Pace>) -> Result<()> {
        let json = serde_json::to_vec_pretty(all).map_err(|e| Error::file(&self.file)(e.into()))?;
        write_atomically(&self.file, &json)
    }
}

fn checked(host: &str) -> Result<String> {
    host_name(host).ok_or_else(|| {
        Error::Pace(format!(
            "`{host}` is no host; use the name between `//` and the next `/` of an address, without a port"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_owner_sets_a_pace_within_limits() {
        let dir = tempfile::tempdir().unwrap();
        let paces = Paces::new(dir.path().join("new/pace.json"), Pace::DEFAULT);
        assert_eq!(paces.get("a.test").unwrap(), Pace::DEFAULT);
        let fast = Pace::new(0.5, 6).unwrap();
        paces.set("A.test", fast).unwrap();
        assert_eq!(paces.get("a.test.").unwrap(), fast);
        assert_eq!(paces.get("b.test").unwrap(), Pace::DEFAULT);
        assert!(paces.reset("a.test").unwrap() && !paces.reset("a.test").unwrap());

        for (every, parallel) in [(0.1, 2), (f64::NAN, 2), (61.0, 2), (1.0, 0), (1.0, 9)] {
            assert!(Pace::new(every, parallel).is_err(), "{every} {parallel}");
        }
        assert!(paces.set("https://a.test/", fast).is_err());
    }

    #[test]
    fn limits_hold_for_an_edited_file_too() {
        let dir = tempfile::tempdir().unwrap();
        let paces = Paces::new(dir.path().join("pace.json"), Pace::DEFAULT);
        fs::write(&paces.file, r#"{"a.test": {"every": 0, "parallel": 50}}"#).unwrap();
        let error = paces.get("a.test").unwrap_err().to_string();
        assert!(error.contains("use 0.2 to 60 seconds"), "{error}");
    }
}
