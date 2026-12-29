//! GEDCOM 5.5.1 and 7.0: a file becomes a batch of operations, a project becomes a file.
//!
//! Nothing here touches the disk or the project. [`import`] returns operations for the engine to apply, and
//! [`export`] returns text. Both return a [`Report`] of everything the other side has no place for, because
//! the two models differ: GEDCOM attaches citations to facts and families, pramen has claims about people
//! that rest on records. `docs/gedcom.md` says what becomes what.
//!
//! Files come from strangers. Any input gives a result or an error; the depth of the tree, the size of a
//! file, what is unpacked and what is copied from shared notes and citations are bounded.

mod calendar;
mod date;
mod evidence;
mod export;
mod gedzip;
mod import;
mod labels;
mod report;
mod text;
mod tree;

pub use export::{Export, Options, export};
pub use gedzip::{Gedzip, is_gedzip, media_path, paths, write_gedzip};
pub use import::{Import, StoredFile, import};
pub use report::{Fate, Report};

/// Longest text that is read, in bytes. Files of half a million people stay below it.
pub const MAX_TEXT: usize = 1 << 29;

/// First line of the note of a claim that is only `possible`, since GEDCOM has no other place for doubt.
const DOUBT: &str = "Only possible, not proven.";

/// Begins a note with the people in a record whom nobody has identified, one on a line: `Petr Dvořák – godfather`.
const NAMED: &str = "Named in it:\n";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Version {
    /// Read by nearly every program.
    V551,
    #[default]
    V7,
}

impl std::str::FromStr for Version {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text {
            "5.5.1" => Ok(Self::V551),
            "7" | "7.0" => Ok(Self::V7),
            _ => Err(format!(
                "`{text}` is not a version pramen writes; use 7.0 or 5.5.1"
            )),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("this is not a GEDCOM file: it has to start with `0 HEAD`")]
    NotGedcom,
    #[error("the file has more than {} MB of text; export it in parts", MAX_TEXT >> 20)]
    TooLarge,
    #[error(
        "the file says it is written in `{0}`, which pramen cannot read; name the encoding with `--encoding`, such as windows-1250, or convert the file first: iconv -f CP852 -t UTF-8 OLD > NEW"
    )]
    Encoding(String),
    #[error(
        "this very file was imported before, as source {0}. Undo that import (`pramen history {0}`, then `pramen undo`) to repeat it"
    )]
    Again(pramen_core::Id),
    #[error("the archive cannot be read: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("the archive has no `gedcom.ged`")]
    NoGedcom,
    #[error(
        "the files in the archive are far larger than the archive itself; nothing was imported"
    )]
    Bomb,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
