//! Taking turns: one state file per host, shared by every process on this computer.

use std::{
    fs::{self, File},
    path::Path,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::{Access, Error, Pace, Result, file::write_atomically};

const MINUTE: u64 = 60_000;
const DAY: u64 = 24 * 60 * MINUTE;
/// Cool-down after the first, second and any further refusal within a day.
const COOL_DOWNS: [u64; 3] = [30 * MINUTE, 120 * MINUTE, 480 * MINUTE];
/// A host may ask for longer, but a nonsensical header must not lock it for years.
const LONGEST_COOL_DOWN: u64 = 7 * DAY;
/// Turns are never this far ahead, so a later one means the clock was set back.
const LONGEST_QUEUE: u64 = 10 * MINUTE;
/// Failures in a row that count as a refusal: some firewalls drop packets instead of answering, and a server
/// that breaks down needs a rest too.
const MAX_FAILURES: u32 = 3;
const POLL: Duration = Duration::from_millis(50);

/// Times are milliseconds since the Unix epoch.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    next_turn: u64,
    refused_until: u64,
    reason: String,
    refusals: Vec<u64>,
    failures: u32,
}

/// The queue in front of one host.
#[derive(Debug)]
pub(crate) struct Pacer<'a> {
    host: &'a str,
    dir: &'a Path,
    pace: Pace,
}

/// The right to send one request; given back when dropped.
#[derive(Debug)]
pub(crate) struct Turn {
    _slot: File,
}

impl<'a> Pacer<'a> {
    /// `host` names the state files and must come from [`crate::Address::host`].
    pub fn new(host: &'a str, access: &'a Access) -> Result<Self> {
        Ok(Self {
            host,
            dir: &access.state_dir,
            pace: access.paces.get(host)?,
        })
    }

    /// Waits until a request may be sent. Fails at once if the host is in a cool-down.
    pub fn turn(&self) -> Result<Turn> {
        self.update(|state, now| self.refuse_if_cooling(state, now))??;
        let slot = self.slot()?;
        let start = self.update(|state, now| {
            self.refuse_if_cooling(state, now)?;
            let queued = Some(state.next_turn).filter(|next| *next < now + LONGEST_QUEUE);
            let start = queued.unwrap_or(now).max(now);
            state.next_turn = start + self.pace.interval_ms();
            Ok(start)
        })??;
        while now() < start {
            thread::sleep(POLL.min(Duration::from_millis(start.saturating_sub(now()))));
        }
        // Another process may have been refused in the meantime.
        self.update(|state, now| self.refuse_if_cooling(state, now))??;
        Ok(Turn { _slot: slot })
    }

    /// Records a refusal and returns the error that ends the run.
    pub fn refused(&self, reason: &str, retry_after: Option<Duration>) -> Error {
        let recorded = self.update(|state, now| {
            // An answer to a parallel request is the same refusal, not a second one.
            if state.refused_until <= now {
                state.refusals.retain(|at| at + DAY > now);
                state.refusals.push(now);
                let count = state.refusals.len().min(COOL_DOWNS.len());
                state.refused_until = now + COOL_DOWNS[count - 1];
                reason.clone_into(&mut state.reason);
            }
            let asked = retry_after.map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
            state.refused_until = state.refused_until.max(now + asked.min(LONGEST_COOL_DOWN));
            state.failures = 0;
            self.refuse_if_cooling(state, now)
        });
        match recorded {
            Ok(Err(refusal)) => refusal,
            Ok(Ok(())) => unreachable!("a cool-down was just set"),
            Err(error) => error,
        }
    }

    /// Records whether the host answered properly. The third failure in a row counts as a refusal.
    pub fn answered(&self, ok: bool) -> Result<()> {
        let failures = self.update(|state, _| {
            state.failures = if ok { 0 } else { state.failures + 1 };
            state.failures
        })?;
        if failures >= MAX_FAILURES {
            return Err(self.refused(&format!("{failures} failures in a row"), None));
        }
        Ok(())
    }

    fn refuse_if_cooling(&self, state: &State, now: u64) -> Result<()> {
        if state.refused_until <= now {
            return Ok(());
        }
        Err(Error::Refused {
            host: self.host.to_owned(),
            reason: state.reason.clone(),
            until: UNIX_EPOCH + Duration::from_millis(state.refused_until),
        })
    }

    /// One of as many lock files as requests may run at once. The system frees it even if the process is killed.
    fn slot(&self) -> Result<File> {
        fs::create_dir_all(self.dir).map_err(Error::file(self.dir))?;
        loop {
            for n in 1..=self.pace.parallel() {
                let path = self.dir.join(format!("{}.slot{n}", self.host));
                let file = File::create(&path).map_err(Error::file(&path))?;
                match file.try_lock() {
                    Ok(()) => return Ok(file),
                    Err(fs::TryLockError::WouldBlock) => {}
                    Err(fs::TryLockError::Error(e)) => return Err(Error::file(path)(e)),
                }
            }
            thread::sleep(POLL);
        }
    }

    /// Reads, changes and saves the state while no other process can.
    fn update<T>(&self, change: impl FnOnce(&mut State, u64) -> T) -> Result<T> {
        fs::create_dir_all(self.dir).map_err(Error::file(self.dir))?;
        let lock_path = self.dir.join(format!("{}.lock", self.host));
        let lock = File::create(&lock_path).map_err(Error::file(&lock_path))?;
        lock.lock().map_err(Error::file(&lock_path))?;

        let path = self.dir.join(format!("{}.json", self.host));
        let mut state = match fs::read(&path) {
            // Failing is safer than forgetting a refusal.
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| Error::file(&path)(e.into()))?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => State::default(),
            Err(e) => return Err(Error::file(path)(e)),
        };
        let result = change(&mut state, now());
        let bytes = serde_json::to_vec(&state).map_err(|e| Error::file(&path)(e.into()))?;
        write_atomically(&path, &bytes)?;
        Ok(result)
    }
}

fn now() -> u64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    const HOST: &str = "archive.test";

    fn access() -> (tempfile::TempDir, Access) {
        let dir = tempfile::tempdir().unwrap();
        let access = Access::for_tests(dir.path());
        (dir, access)
    }

    fn pacer(access: &Access) -> Pacer<'_> {
        Pacer::new(HOST, access).unwrap()
    }

    fn minutes_left(error: &Error) -> u64 {
        let Error::Refused { until, .. } = error else {
            panic!("{error}");
        };
        until
            .duration_since(SystemTime::now())
            .unwrap()
            .as_secs()
            .div_ceil(60)
    }

    #[test]
    fn the_pace_of_the_owner_is_shared_by_all() {
        let (_dir, access) = access();
        access.paces.set(HOST, Pace::new(0.2, 1).unwrap()).unwrap();
        let start = Instant::now();
        // Each pacer stands for a process of its own; they share nothing but the files.
        thread::scope(|s| {
            for _ in 0..3 {
                s.spawn(|| drop(pacer(&access).turn().unwrap()));
            }
        });
        let took = start.elapsed();
        assert!(took >= Duration::from_millis(390), "{took:?}");
    }

    #[test]
    fn a_third_request_waits_for_a_free_slot() {
        let (_dir, access) = access();
        let (first, _second) = (
            pacer(&access).turn().unwrap(),
            pacer(&access).turn().unwrap(),
        );
        thread::scope(|s| {
            let third = s.spawn(|| pacer(&access).turn().map(|_| Instant::now()));
            thread::sleep(Duration::from_millis(150));
            let freed = Instant::now();
            drop(first);
            assert!(third.join().unwrap().unwrap() >= freed);
        });
    }

    #[test]
    fn cool_downs_are_shared_and_grow() {
        let (_dir, access) = access();
        let refused = || pacer(&access).refused("HTTP 429", None);
        assert_eq!(minutes_left(&refused()), 30);
        // A parallel request is refused too; that must not extend anything.
        assert_eq!(minutes_left(&refused()), 30);
        assert!(matches!(pacer(&access).turn(), Err(Error::Refused { .. })));
        for expected in [120, 480, 480] {
            pacer(&access)
                .update(|state, _| state.refused_until = 0)
                .unwrap();
            assert_eq!(minutes_left(&refused()), expected);
        }
    }

    #[test]
    fn a_longer_wait_asked_for_by_the_host_is_respected() {
        let (_dir, access) = access();
        let hours = |n| Some(Duration::from_hours(n));
        for (asked, expected) in [(None, 30), (hours(1), 60), (hours(3), 180), (hours(1), 180)] {
            assert_eq!(
                minutes_left(&pacer(&access).refused("HTTP 503", asked)),
                expected
            );
        }
    }

    #[test]
    fn three_failures_in_a_row_count_as_a_refusal() {
        let (_dir, access) = access();
        let p = pacer(&access);
        for ok in [false, false, true, false, false] {
            p.answered(ok).unwrap();
        }
        assert!(matches!(p.answered(false), Err(Error::Refused { .. })));
    }

    #[test]
    fn a_damaged_state_file_is_an_error_not_a_fresh_start() {
        let (dir, access) = access();
        fs::write(dir.path().join(format!("{HOST}.json")), "{").unwrap();
        assert!(matches!(pacer(&access).turn(), Err(Error::File { .. })));
    }
}
