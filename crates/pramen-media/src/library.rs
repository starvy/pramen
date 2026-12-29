use std::{
    collections::BTreeSet,
    fmt::{self, Write as _},
    fs,
    io::{self, Read as _, Write as _},
    path::{Path, PathBuf},
    str::FromStr,
};

use pramen_core::{Id, Kind, Project, Region, model::File};
use sha2::{Digest as _, Sha256};

use crate::{MediaError, sheet::MAX_PAGES};

/// Numbers of scans, written like `40-43,47`; never none, and at most as many as fit on a
/// [`sheet`](crate::sheet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanList(BTreeSet<u32>);

impl ScanList {
    pub fn first(&self) -> u32 {
        self.0.first().copied().unwrap_or_default()
    }

    pub fn last(&self) -> u32 {
        self.0.last().copied().unwrap_or_default()
    }

    pub fn is_single(&self) -> bool {
        self.0.len() == 1
    }
}

impl From<u32> for ScanList {
    fn from(scan: u32) -> Self {
        Self(BTreeSet::from([scan]))
    }
}

impl FromStr for ScanList {
    type Err = MediaError;

    fn from_str(text: &str) -> Result<Self, MediaError> {
        let mut scans = BTreeSet::new();
        for part in text.split(',') {
            let (first, last) = part.split_once('-').unwrap_or((part, part));
            let range = match (first.trim().parse::<u32>(), last.trim().parse::<u32>()) {
                (Ok(first), Ok(last)) if first <= last => first..=last,
                _ => return Err(MediaError::ScanList(text.to_owned())),
            };
            // Before counting them one by one, because a slip may ask for billions.
            let asked = (range.end() - range.start()) as usize;
            if asked >= MAX_PAGES {
                return Err(MediaError::SheetSize(asked.saturating_add(1)));
            }
            scans.extend(range);
        }
        if scans.len() > MAX_PAGES {
            return Err(MediaError::SheetSize(scans.len()));
        }
        Ok(Self(scans))
    }
}

/// Some scans of a source, by their numbers.
#[derive(Debug)]
pub struct Scans {
    pub present: Vec<(u32, PathBuf)>,
    /// What to say of those that are not here.
    pub missing: Option<MediaError>,
}

/// The `media` folder of a project.
///
/// Scans of a source lie in `scans/S3/0012.jpg` and can be downloaded again. Files that belong to the
/// research lie in `files/ab/abcd….jpg`, named by their SHA-256: each is kept once and never altered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Media {
    /// The `media` folder itself.
    pub root: PathBuf,
}

/// Where a picture lies and the region of it that matters.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub path: PathBuf,
    pub region: Option<Region>,
    /// The source and its scan, if it is one.
    pub scan: Option<(Id, u32)>,
}

impl fmt::Display for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.scan {
            Some((source, scan)) => write!(f, "{source} scan {scan}, "),
            None => Ok(()),
        }
    }
}

/// Name of a file in the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub hash: String,
    pub extension: String,
}

/// The ending that fits the content, for the pictures a browser shows and documents people scan. A name
/// can say anything; the first bytes are what programs go by.
pub fn extension_of(content: &[u8]) -> Option<&'static str> {
    Some(match content {
        [0xff, 0xd8, 0xff, ..] => "jpg",
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => "png",
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => "webp",
        [b'%', b'P', b'D', b'F', b'-', ..] => "pdf",
        _ => return None,
    })
}

impl Media {
    pub fn of_project(folder: &Path) -> Self {
        Self {
            root: folder.join("media"),
        }
    }

    /// Folder for the scans of a source, whether or not it is there.
    pub fn scans(&self, source: Id) -> Result<PathBuf, MediaError> {
        if source.kind != Kind::Source {
            return Err(MediaError::WrongKind {
                expected: Kind::Source,
                actual: source,
            });
        }
        Ok(self.root.join("scans").join(source.to_string()))
    }

    /// Scans of a source that are on disk, in order.
    pub fn scans_present(&self, source: Id) -> Result<Vec<(u32, PathBuf)>, MediaError> {
        let folder = self.scans(source)?;
        let error = |source| MediaError::Folder {
            path: folder.clone(),
            source,
        };
        let entries = match fs::read_dir(&folder) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries.map_err(error)?,
        };
        let mut scans = Vec::new();
        for entry in entries {
            let path = entry.map_err(error)?.path();
            let number = path.file_stem().and_then(|n| n.to_str());
            // Anything not named like a scan is a leftover or not ours.
            let scan = number.and_then(|n| Some((n, n.parse::<u32>().ok()?)));
            if let Some((_, n)) = scan.filter(|(text, n)| *text == format!("{n:04}")) {
                scans.push((n, path));
            }
        }
        scans.sort_unstable();
        Ok(scans)
    }

    pub fn scan(&self, source: Id, scan: u32) -> Result<PathBuf, MediaError> {
        self.scans_present(source)?
            .into_iter()
            .find(|(n, _)| *n == scan)
            .map(|(_, path)| path)
            .ok_or(MediaError::NoScan {
                source_id: source,
                scan,
            })
    }

    /// The scans of a list, and which of them are not on disk.
    pub fn scans_in(&self, source: Id, list: &ScanList) -> Result<Scans, MediaError> {
        let mut present = self.scans_present(source)?;
        present.retain(|(n, _)| list.0.contains(n));
        let missing = list.0.iter().copied();
        let missing: Vec<u32> = missing
            .filter(|n| !present.iter().any(|(m, _)| m == n))
            .collect();
        let missing = (!missing.is_empty()).then_some(MediaError::NoScans {
            source_id: source,
            scans: missing,
        });
        Ok(Scans { present, missing })
    }

    /// Where the content of a file lies.
    pub fn file(&self, file: &File) -> PathBuf {
        self.path(&file.hash, &file.extension)
    }

    fn path(&self, hash: &str, extension: &str) -> PathBuf {
        let folder = hash.get(..2).unwrap_or("00");
        self.root
            .join("files")
            .join(folder)
            .join(format!("{hash}.{extension}"))
    }

    /// Images of a record, each with the region that shows the entry. One that is missing does not keep
    /// the others from being shown.
    pub fn images(
        &self,
        project: &Project,
        record: Id,
    ) -> Result<Vec<Result<Image, MediaError>>, MediaError> {
        let body = project.record(record).ok_or(MediaError::WrongKind {
            expected: Kind::Record,
            actual: record,
        })?;
        let mut images = Vec::new();
        for part in &body.parts {
            let path = match (part.scan, part.file.and_then(|id| project.file(id))) {
                (Some(scan), _) => self.scan(body.source, scan),
                (None, Some(file)) => Ok(self.file(file)),
                (None, None) => continue,
            };
            let scan = part.scan.map(|scan| (body.source, scan));
            images.push(path.map(|path| Image {
                path,
                region: part.region,
                scan,
            }));
        }
        if images.is_empty() {
            return Err(MediaError::NoImage(record));
        }
        Ok(images)
    }

    /// Copies a file into the library, unless it is there already.
    pub fn add(&self, from: &Path) -> Result<Stored, MediaError> {
        let extension = from
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .filter(|e| (1..=5).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_alphanumeric()))
            .ok_or_else(|| MediaError::NoExtension(from.to_owned()))?;
        let read = |source| MediaError::Write {
            path: from.to_owned(),
            source,
        };
        let files = self.root.join("files");
        let write = |source| MediaError::Write {
            path: files.clone(),
            source,
        };
        fs::create_dir_all(&files).map_err(write)?;
        let mut copy = tempfile::Builder::new()
            .prefix(".part-")
            .tempfile_in(&files)
            .map_err(write)?;
        // In one pass, so the hash is that of the copy even if the file changes in the meantime.
        let mut original = fs::File::open(from).map_err(read)?;
        let mut digest = Sha256::new();
        let mut buffer = vec![0; 1 << 16];
        loop {
            let n = original.read(&mut buffer).map_err(read)?;
            if n == 0 {
                break;
            }
            digest.update(&buffer[..n]);
            copy.write_all(&buffer[..n]).map_err(write)?;
        }
        let hash = digest.finalize().iter().fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        });
        let target = self.path(&hash, &extension);
        let folder = target.parent().unwrap_or(&files);
        fs::create_dir_all(folder).map_err(write)?;
        // The same content may be there under another ending.
        for entry in fs::read_dir(folder).map_err(write)? {
            let name = entry.map_err(write)?.file_name();
            let known = name.to_str().and_then(|name| name.split_once('.'));
            if let Some((_, extension)) = known.filter(|(known, _)| *known == hash) {
                let extension = extension.to_owned();
                return Ok(Stored { hash, extension });
            }
        }
        copy.persist(&target).map_err(|e| write(e.error))?;
        Ok(Stored { hash, extension })
    }

    /// Puts content that was sent to us into the library, if [`extension_of`] knows it.
    pub fn add_content(&self, content: &[u8]) -> Result<Stored, MediaError> {
        let extension = extension_of(content).ok_or(MediaError::UnknownContent)?;
        let write = |source| MediaError::Write {
            path: self.root.clone(),
            source,
        };
        fs::create_dir_all(&self.root).map_err(write)?;
        let mut file = tempfile::Builder::new()
            .prefix(".upload-")
            .suffix(&format!(".{extension}"))
            .tempfile_in(&self.root)
            .map_err(write)?;
        file.write_all(content).map_err(write)?;
        self.add(file.path())
    }

    /// Deletes a file from the library.
    pub fn remove(&self, hash: &str, extension: &str) -> Result<(), MediaError> {
        let path = self.path(hash, extension);
        match fs::remove_file(&path) {
            Err(source) if source.kind() != io::ErrorKind::NotFound => {
                Err(MediaError::Write { path, source })
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn lists_scans_and_ignores_other_files() {
        let dir = TempDir::new().unwrap();
        let media = Media::of_project(dir.path());
        let source = Id::new(Kind::Source, 1);
        assert!(media.scans_present(source).unwrap().is_empty());
        let folder = media.scans(source).unwrap();
        fs::create_dir_all(&folder).unwrap();
        for name in ["0200.png", "0012.jpg", "12345.jpg", "12.jpg", ".part-1.jpg"] {
            fs::write(folder.join(name), "").unwrap();
        }
        let scans = media.scans_present(source).unwrap();
        assert_eq!(
            scans.iter().map(|s| s.0).collect::<Vec<_>>(),
            [12, 200, 12345]
        );
        assert!(media.scan(source, 200).unwrap().ends_with("0200.png"));
        assert!(media.scan(source, 13).is_err());
        assert!(media.scans(Id::new(Kind::Person, 1)).is_err());

        let some = media.scans_in(source, &"12-13, 200".parse().unwrap());
        let some = some.unwrap();
        assert_eq!(some.present.len(), 2);
        assert!(some.missing.unwrap().to_string().starts_with("scans 13 of"));
    }

    #[test]
    fn a_list_of_scans_is_short_and_in_order() {
        let list: ScanList = "47,40-42,41".parse().unwrap();
        assert_eq!(list.0, BTreeSet::from([40, 41, 42, 47]));
        assert!(list.first() == 40 && !list.is_single());
        assert!("7".parse::<ScanList>().unwrap().is_single());
        for wrong in ["", "4-", "9-3", "1,,2", "x"] {
            assert!(matches!(
                wrong.parse::<ScanList>(),
                Err(MediaError::ScanList(_))
            ));
        }
        for long in ["0-4294967295", "1-30,41-60"] {
            assert!(matches!(
                long.parse::<ScanList>(),
                Err(MediaError::SheetSize(_))
            ));
        }
    }

    #[test]
    fn a_file_is_kept_once_under_its_hash() {
        let dir = TempDir::new().unwrap();
        let media = Media::of_project(dir.path());
        for name in ["a.JPG", "b.jpg", "c.png"] {
            fs::write(dir.path().join(name), "abc").unwrap();
        }
        let stored = media.add(&dir.path().join("a.JPG")).unwrap();
        assert_eq!(
            stored.hash,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        for same in ["b.jpg", "c.png"] {
            assert_eq!(media.add(&dir.path().join(same)).unwrap(), stored);
        }
        let path = media.path(&stored.hash, &stored.extension);
        assert_eq!(fs::read(&path).unwrap(), b"abc");
        media.remove(&stored.hash, &stored.extension).unwrap();
        assert!(!path.exists());
    }
}
