//! Downloading a list of scans.

use std::{
    fs::{self, File},
    hash::{DefaultHasher, Hash as _, Hasher as _},
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use crate::{
    Access, Address, Client, Error, Result,
    file::write_atomically,
    image::{EXTENSIONS, extension, is_complete},
};

/// Room for an uncompressed page in high resolution.
const MAX_BYTES: u64 = 200_000_000;

/// One scan of a source and the address of its image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scan {
    /// Its place in the source, counted from 1. Names the file.
    pub number: u32,
    pub address: Address,
}

/// What became of one scan, reported from the worker threads.
#[derive(Debug)]
pub enum Outcome<'a> {
    /// The file was already there; nothing was asked.
    Present(PathBuf),
    Saved(PathBuf),
    /// This scan is not to be had, but the others may be.
    Failed(&'a Error),
}

#[derive(Debug, Default)]
pub struct Report {
    pub present: usize,
    pub saved: usize,
    pub failed: usize,
    /// Scans not tried because the run was stopped.
    pub left: usize,
    /// Why the run ended early: a refusal, an unreachable host or a full disk.
    pub stopped: Option<Error>,
}

/// Downloads scans into `folder` as `0012.jpg`, `0013.png` and so on, unless they are there already.
///
/// Works through `scans` in order, as many at once as the pace of their hosts allows. The first refusal
/// ends the run.
pub fn fetch(
    access: &Access,
    folder: &Path,
    scans: &[Scan],
    on_done: &(dyn Fn(&Scan, &Outcome<'_>) + Sync),
) -> Result<Report> {
    let mut workers = 1;
    for scan in scans {
        workers = workers.max(access.paces.get(scan.address.host())?.parallel());
    }
    let run = Run {
        client: Client::new(access.clone()),
        locks: &access.state_dir,
        folder,
        scans,
        next: AtomicUsize::new(0),
        report: Mutex::default(),
        on_done,
    };
    thread::scope(|scope| {
        for _ in 0..workers.min(scans.len()) {
            scope.spawn(|| run.work());
        }
    });
    let mut report = run
        .report
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    report.left = scans.len() - report.present - report.saved - report.failed;
    Ok(report)
}

struct Run<'a> {
    client: Client,
    /// Folder shared by all processes of the user.
    locks: &'a Path,
    folder: &'a Path,
    scans: &'a [Scan],
    next: AtomicUsize,
    report: Mutex<Report>,
    on_done: &'a (dyn Fn(&Scan, &Outcome<'_>) + Sync),
}

impl Run<'_> {
    fn work(&self) {
        while self.report().stopped.is_none()
            && let Some(scan) = self.scans.get(self.next.fetch_add(1, Ordering::Relaxed))
        {
            let outcome = match self.one(scan) {
                Ok(outcome) => outcome,
                Err(
                    ref error @ (Error::NotFound(_)
                    | Error::Address { .. }
                    | Error::Unexpected { .. }),
                ) => {
                    self.report().failed += 1;
                    (self.on_done)(scan, &Outcome::Failed(error));
                    continue;
                }
                Err(error) => {
                    self.report().stopped.get_or_insert(error);
                    break;
                }
            };
            match outcome {
                Outcome::Present(_) => self.report().present += 1,
                _ => self.report().saved += 1,
            }
            (self.on_done)(scan, &outcome);
        }
    }

    fn report(&self) -> MutexGuard<'_, Report> {
        self.report.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets one request at a time ask for an address. A few files serve all addresses, so sometimes two
    /// different ones wait for each other.
    fn lock(&self, address: &Address) -> Result<File> {
        let mut hash = DefaultHasher::new();
        address.to_string().hash(&mut hash);
        let path = self.locks.join(format!("scan{}.lock", hash.finish() % 64));
        fs::create_dir_all(self.locks).map_err(Error::file(self.locks))?;
        let file = File::create(&path).map_err(Error::file(&path))?;
        file.lock().map_err(Error::file(&path))?;
        Ok(file)
    }

    fn one(&self, scan: &Scan) -> Result<Outcome<'static>> {
        let file = |extension| self.folder.join(format!("{:04}.{extension}", scan.number));
        let present = || EXTENSIONS.map(file).into_iter().find(|f| f.exists());
        if let Some(present) = present() {
            return Ok(Outcome::Present(present));
        }
        // Another process may be fetching the same scan. Then this waits and finds the file.
        let _lock = self.lock(&scan.address)?;
        if let Some(present) = present() {
            return Ok(Outcome::Present(present));
        }
        let bytes = self.client.get(&scan.address, MAX_BYTES)?;
        let unexpected = |message: &str| Error::Unexpected {
            host: scan.address.host().to_owned(),
            message: format!("{message} at `{}`", scan.address),
        };
        let extension = extension(&bytes)
            .ok_or_else(|| unexpected("no JPEG, PNG, TIFF, WebP or JPEG 2000 image"))?;
        if !is_complete(&bytes) {
            return Err(unexpected("an image that is cut off"));
        }
        let path = file(extension);
        write_atomically(&path, &bytes)?;
        Ok(Outcome::Saved(path))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::mock::{Answer, Mock, jpeg};

    struct Setup {
        dir: tempfile::TempDir,
        mock: Mock,
    }

    impl Setup {
        fn new(answer: impl Fn(&str) -> Answer + Send + Sync + 'static) -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
                mock: Mock::start(answer),
            }
        }

        fn folder(&self) -> PathBuf {
            self.dir.path().join("scans/S1")
        }

        fn fetch(&self, numbers: &[u32]) -> Report {
            let scan = |&number| Scan {
                number,
                address: self.mock.address(&format!("/{number}")),
            };
            let scans: Vec<_> = numbers.iter().map(scan).collect();
            let access = Access::for_tests(self.dir.path().join("state"));
            fetch(&access, &self.folder(), &scans, &|_, _| {}).unwrap()
        }

        fn files(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(self.folder())
                .into_iter()
                .flatten()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    #[test]
    fn saves_new_images_and_nothing_else() {
        let s = Setup::new(|path| match path {
            "/1" => Answer::ok(&jpeg()),
            "/2" => Answer::ok(b"II*\0 and so on"),
            "/3" => Answer::ok(&jpeg()[..50]),
            "/4" => Answer::ok(b"{}"),
            _ => Answer::status(404),
        });
        let report = s.fetch(&[1, 2, 3, 4, 5]);
        assert!(report.stopped.is_none(), "{report:?}");
        assert_eq!((report.saved, report.failed, report.left), (2, 3, 0));
        assert_eq!(s.files(), ["0001.jpg", "0002.tif"], "nothing partial");
        assert_eq!(fs::read(s.folder().join("0001.jpg")).unwrap(), jpeg());

        assert_eq!(s.fetch(&[1, 2]).present, 2);
        assert_eq!(s.mock.requests().len(), 5, "no image is asked for twice");
    }

    #[test]
    fn never_more_at_once_than_allowed() {
        let s = Setup::new(|_| {
            thread::sleep(Duration::from_millis(60));
            Answer::ok(&jpeg())
        });
        // Two runs side by side, as two agents would start them.
        thread::scope(|scope| {
            for scans in [[1, 2, 3], [4, 5, 6]] {
                let s = &s;
                scope.spawn(move || s.fetch(&scans));
            }
        });
        assert_eq!(s.files().len(), 6);
        assert!(s.mock.most_parallel() <= 2);
    }

    #[test]
    fn two_runs_of_one_list_ask_for_each_scan_once() {
        let s = Setup::new(|_| {
            thread::sleep(Duration::from_millis(30));
            Answer::ok(&jpeg())
        });
        thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| s.fetch(&[1, 2, 3, 4]));
            }
        });
        assert_eq!(s.mock.requests().len(), 4);
    }

    #[test]
    fn the_first_refusal_ends_this_run_and_the_next() {
        let s = Setup::new(|_| Answer::status(429));
        let report = s.fetch(&[1, 2, 3]);
        assert!(
            matches!(report.stopped, Some(Error::Refused { .. })),
            "{report:?}"
        );
        assert_eq!((report.saved, report.left), (0, 3));
        assert!(!s.folder().exists());

        let sent = s.mock.requests().len();
        assert!(sent <= 2, "at most two were already on their way");
        let next = s.fetch(&[1, 2, 3]);
        assert!(matches!(next.stopped, Some(Error::Refused { .. })));
        assert_eq!(s.mock.requests().len(), sent);
    }
}
