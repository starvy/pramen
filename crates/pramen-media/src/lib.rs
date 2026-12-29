//! Scans, photographs and documents: where they lie, and views that make a record cheap to read.
//!
//! Reading a register means looking at a whole page once and then at a few lines of it closely.
//! [`view`] serves both: a page with a coordinate grid to choose from, then the chosen [`Region`] alone.

mod grid;
mod library;
mod sheet;
mod view;

use std::{io, path::PathBuf};

pub use library::{Image, Media, ScanList, Scans, Stored, extension_of};
pub use sheet::{MAX_PAGES, sheet};
pub use view::{View, ViewOptions, redrawn, view};

#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error("there is no image at {}", .0.display())]
    Missing(PathBuf),
    #[error("cannot read the image {}: {source}", path.display())]
    Decode {
        path: PathBuf,
        source: image::ImageError,
    },
    #[error("cannot encode the image: {0}")]
    Encode(image::ImageError),
    #[error("cannot write {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
    #[error("cannot read the folder {}: {source}", path.display())]
    Folder { path: PathBuf, source: io::Error },
    #[error("scan {scan} of {source_id} is not downloaded; get it with `pramen fetch`")]
    NoScan {
        source_id: pramen_core::Id,
        scan: u32,
    },
    #[error("scans {} of {source_id} are not downloaded; get them with `pramen fetch`", scans.iter().map(u32::to_string).collect::<Vec<_>>().join(", "))]
    NoScans {
        source_id: pramen_core::Id,
        scans: Vec<u32>,
    },
    #[error("a sheet has room for 2 to {MAX_PAGES} scans or parts of them, not {0}")]
    SheetSize(usize),
    #[error("`{0}` names no scans; write them like `40-43,47`")]
    ScanList(String),
    #[error("{0} has no image; look for its page in the source")]
    NoImage(pramen_core::Id),
    #[error("{} has no ending such as .jpg or .pdf, so its type is unknown", .0.display())]
    NoExtension(PathBuf),
    #[error("this is no JPEG, PNG or WebP picture and no PDF")]
    UnknownContent,
    #[error("expected the id of a {expected}, not {actual}")]
    WrongKind {
        expected: pramen_core::Kind,
        actual: pramen_core::Id,
    },
}
