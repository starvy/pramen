//! GEDZIP: a GEDCOM file and its pictures in one zip archive. And which paths may be followed at all.

use std::io::{Read, Seek, SeekFrom, Write};

use pramen_core::model::File;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{MAX_TEXT, ReadError};

const TEXT_NAME: &str = "gedcom.ged";
/// Largest picture or document that is unpacked.
const MAX_FILE: u64 = 1 << 30;
/// How many times the size of the archive its files may have together; photographs hardly shrink at all.
const MAX_RATIO: u64 = 50;

/// What a family tree has a reason to refer to. A file from a stranger must not make us copy anything else
/// that happens to lie beside it.
const DOCUMENTS: [&str; 28] = [
    "jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff", "webp", "heic", "avif", "jp2", "pdf", "txt",
    "rtf", "doc", "docx", "odt", "htm", "html", "mp3", "wav", "ogg", "m4a", "flac", "mp4", "mov",
    "avi", "webm",
];

pub fn is_gedzip(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
}

#[derive(Debug)]
pub struct Gedzip<R> {
    archive: ZipArchive<R>,
    /// Bytes that may still be unpacked, or a small archive would fill the disk.
    left: u64,
}

impl<R: Read + Seek> Gedzip<R> {
    pub fn open(mut archive: R) -> Result<Self, ReadError> {
        let size = archive.seek(SeekFrom::End(0))?;
        Ok(Self {
            archive: ZipArchive::new(archive)?,
            left: size.saturating_mul(MAX_RATIO) + (100 << 20),
        })
    }

    /// The bytes of `gedcom.ged`.
    pub fn gedcom(&mut self) -> Result<Vec<u8>, ReadError> {
        let entry = self.archive.by_name(TEXT_NAME).map_err(|e| match e {
            zip::result::ZipError::FileNotFound => ReadError::NoGedcom,
            e => e.into(),
        })?;
        let mut bytes = Vec::new();
        // The size in the archive is only a claim.
        entry.take(MAX_TEXT as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > MAX_TEXT {
            return Err(ReadError::TooLarge);
        }
        Ok(bytes)
    }

    /// Unpacks one entry into `to`. `false` if there is none of this name or it is far too large.
    pub fn unpack(&mut self, path: &str, to: &mut impl Write) -> Result<bool, ReadError> {
        let Ok(entry) = self.archive.by_name(path) else {
            return Ok(false);
        };
        let size = std::io::copy(&mut entry.take(MAX_FILE.min(self.left)), to)?;
        self.left -= size;
        if self.left == 0 {
            return Err(ReadError::Bomb);
        }
        Ok(size < MAX_FILE)
    }
}

/// Writes an archive of the text and the files, each with the path the text gives it.
pub fn write_gedzip<R: Read>(
    to: impl Write + Seek,
    text: &str,
    files: impl IntoIterator<Item = (String, std::io::Result<R>)>,
) -> Result<(), ReadError> {
    let mut archive = ZipWriter::new(to);
    let options = SimpleFileOptions::default().large_file(true);
    let deflated = options.compression_method(CompressionMethod::Deflated);
    archive.start_file(TEXT_NAME, deflated)?;
    archive.write_all(text.as_bytes())?;
    for (path, file) in files {
        // Pictures are compressed already.
        archive.start_file(path, options.compression_method(CompressionMethod::Stored))?;
        std::io::copy(&mut file?, &mut archive)?;
    }
    archive.finish()?;
    Ok(())
}

/// Path of a file in an export: where it lies in the folder of the project.
pub fn media_path(file: &File) -> String {
    let folder = file.hash.get(..2).unwrap_or("00");
    format!("media/files/{folder}/{}.{}", file.hash, file.extension)
}

/// Where a picture may be, relative to the file or archive that refers to it, the likeliest first.
///
/// Programs write paths of the computer they ran on, such as `C:\Users\Jan\Tree\mill.jpg`; the end of such
/// a path is often right. Nothing leads out of the folder, to a hidden file or to anything but a document.
pub fn paths(written: &str) -> Vec<String> {
    let mut found = Vec::new();
    for path in [written.to_owned(), percent_decoded(written)] {
        let path = path.replace('\\', "/");
        let local = path.strip_prefix("file://").unwrap_or(&path);
        let parts: Vec<&str> = local.split('/').filter(|p| !p.is_empty()).collect();
        let elsewhere = local.starts_with('/') || parts.first().is_some_and(|p| p.ends_with(':'));
        let starts = if elsewhere { parts.len().min(32) } else { 1 };
        for start in 0..starts {
            let safe = |part: &&str| {
                !part.starts_with('.') && !part.contains(':') && !part.contains(char::is_control)
            };
            let rest = &parts[start..];
            let path = rest.join("/");
            let extension = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
            let document = extension.is_some_and(|e| DOCUMENTS.contains(&e.as_str()));
            if document && rest.iter().all(safe) && !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found
}

fn percent_decoded(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        let digits = tail.get(..2).filter(|_| byte == b'%');
        let code = digits.and_then(|d| u8::from_str_radix(std::str::from_utf8(d).ok()?, 16).ok());
        bytes.push(code.unwrap_or(byte));
        rest = if code.is_some() { &tail[2..] } else { tail };
    }
    String::from_utf8(bytes).unwrap_or_else(|_| text.to_owned())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn paths_stay_in_the_folder() {
        assert_eq!(
            paths("media/my%20mill.jpg"),
            ["media/my%20mill.jpg", "media/my mill.jpg"]
        );
        assert_eq!(
            paths(r"C:\Trees\Novák\mill.JPG"),
            ["Trees/Novák/mill.JPG", "Novák/mill.JPG", "mill.JPG"]
        );
        assert_eq!(paths("/home/jan/mill.png").last().unwrap(), "mill.png");
        for outside in [
            "../mill.jpg",
            "a/../../mill.jpg",
            "%2e%2e/mill.jpg",
            r"..\mill.jpg",
            ".ssh/key.txt",
            "pramen.db",
            "id_rsa",
            "",
            "mill.jpg/",
            "a:b.jpg",
        ] {
            let found = paths(outside);
            let safe =
                |p: &String| !p.contains("..") && !p.starts_with(['/', '.']) && !p.contains(':');
            assert!(found.iter().all(safe), "{outside}: {found:?}");
            // An odd name is not a way out: `%2e%2e` is one until it is decoded.
            let harmless = matches!(outside, "mill.jpg/" | "%2e%2e/mill.jpg");
            assert!(harmless || found.is_empty(), "{outside}: {found:?}");
        }
    }

    #[test]
    fn an_archive_is_read_back() {
        let mut bytes = Cursor::new(Vec::new());
        let files = [("media/mill.jpg".to_owned(), Ok(&b"picture"[..]))];
        write_gedzip(&mut bytes, "0 HEAD\n0 TRLR\n", files).unwrap();
        assert!(is_gedzip(bytes.get_ref()));
        let mut archive = Gedzip::open(bytes).unwrap();
        assert_eq!(archive.gedcom().unwrap(), b"0 HEAD\n0 TRLR\n");
        let mut picture = Vec::new();
        assert!(archive.unpack("media/mill.jpg", &mut picture).unwrap());
        assert_eq!(picture, b"picture");
        assert!(!archive.unpack("../mill.jpg", &mut picture).unwrap());
        archive.left = 7;
        assert!(archive.unpack("media/mill.jpg", &mut picture).is_err());
        assert!(Gedzip::open(Cursor::new(b"PK\x03\x04junk")).is_err());
    }
}
