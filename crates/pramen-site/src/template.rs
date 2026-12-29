//! Templates: folders with an Astro project and a manifest that says which data they can read.

use std::{
    borrow::Cow,
    fs, io,
    path::{Path, PathBuf},
};

use rust_embed::RustEmbed;
use serde::Deserialize;

use crate::{DATA, FORMAT, MEDIA, Result, SiteError, at};

pub const MANIFEST: &str = "template.json";

/// The default template. What a build leaves behind in the folder is not part of it.
#[derive(RustEmbed)]
#[folder = "templates/default"]
#[exclude = "node_modules/*"]
#[exclude = "dist/*"]
#[exclude = ".astro/*"]
#[exclude = "data/*"]
#[exclude = "public/media/*"]
struct Default;

/// Not copied from a folder either.
const LEFT_OUT: [&str; 6] = ["node_modules", "dist", ".astro", ".git", DATA, MEDIA];

#[derive(Debug, Deserialize)]
struct Manifest {
    name: String,
    /// Data formats the template can read.
    formats: Vec<u32>,
}

#[derive(Debug)]
pub struct Template {
    manifest: Manifest,
    /// Missing for the one that comes with pramen.
    folder: Option<PathBuf>,
}

impl Template {
    /// The template of that name, or the one in that folder.
    pub fn find(name: &str) -> Result<Self> {
        if name == "default" {
            let manifest = Default::get(MANIFEST).expect("checked by a test");
            return Ok(Self {
                manifest: parse(&manifest.data, Path::new(MANIFEST))?,
                folder: None,
            });
        }
        let folder = Path::new(name);
        if !folder.join(MANIFEST).is_file() {
            return Err(SiteError::NoTemplate(name.to_owned()));
        }
        Self::folder(folder)
    }

    pub(crate) fn folder(folder: &Path) -> Result<Self> {
        let path = folder.join(MANIFEST);
        let text = fs::read(&path).map_err(at(&path))?;
        Ok(Self {
            manifest: parse(&text, &path)?,
            folder: Some(folder.to_owned()),
        })
    }

    pub(crate) fn understands(&self) -> Result<()> {
        if self.manifest.formats.contains(&FORMAT) {
            return Ok(());
        }
        Err(SiteError::Format {
            name: self.manifest.name.clone(),
            known: self.manifest.formats.clone(),
        })
    }

    pub(crate) fn copy_to(&self, dir: &Path) -> Result<()> {
        let mut files = Vec::new();
        if let Some(folder) = &self.folder {
            list(folder, Path::new(""), &mut files)?;
        } else {
            files.extend(Default::iter().map(|name| PathBuf::from(name.as_ref())));
        }
        for file in files {
            let content = match &self.folder {
                Some(folder) => {
                    let path = folder.join(&file);
                    Cow::Owned(fs::read(&path).map_err(at(&path))?)
                }
                None => {
                    Default::get(&file.to_string_lossy())
                        .expect("listed above")
                        .data
                }
            };
            let to = dir.join(&file);
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(at(parent))?;
            }
            fs::write(&to, content).map_err(at(&to))?;
        }
        Ok(())
    }
}

fn parse(text: &[u8], path: &Path) -> Result<Manifest> {
    serde_json::from_slice(text).map_err(|e| SiteError::Manifest {
        path: path.to_owned(),
        problem: e.to_string(),
    })
}

/// Files below `folder`, by their path in it. Links are not followed, they could lead anywhere.
fn list(folder: &Path, inside: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    let here = folder.join(inside);
    let entries = fs::read_dir(&here).map_err(at(&here))?;
    for entry in entries.collect::<io::Result<Vec<_>>>().map_err(at(&here))? {
        let path = inside.join(entry.file_name());
        let kind = entry.file_type().map_err(at(&here))?;
        if LEFT_OUT.iter().any(|name| Path::new(name) == path) {
            continue;
        }
        if kind.is_dir() {
            list(folder, &path, files)?;
        } else if kind.is_file() {
            files.push(path);
        }
    }
    Ok(())
}
