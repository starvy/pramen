//! The land under the places of a family.
//!
//! It is downloaded once into the folder of the project and drawn there, so that the map works without a
//! connection and nobody learns afterwards what is looked at. The services learn only the region, which is
//! wider than the places by [`plan::MARGIN`].
//!
//! A family from one region needs one sheet. One that is scattered over countries gets a sheet for each
//! region it lived in, and a coarse one under them that holds everything.

mod osm;
mod plan;
mod relief;

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use pramen_archive::{Access, Client};
use pramen_core::{
    Project,
    geo::{Landscape, Sheet},
};

pub use plan::{Frame, plan};

/// Folder in the project.
const FOLDER: &str = "map";
const INDEX: &str = "map.json";

#[derive(Debug, thiserror::Error)]
pub enum MapError {
    #[error(
        "no place of the project has a point on the map; give places `at`, such as [50.21, 15.83]"
    )]
    NoPlaces,
    #[error(transparent)]
    Download(#[from] pramen_archive::Error),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("a height tile cannot be read: {0}")]
    Tile(image::ImageError),
    #[error("the service for rivers and towns gave an answer that cannot be read: {0}")]
    Answer(serde_json::Error),
}

pub type Result<T, E = MapError> = std::result::Result<T, E>;

fn at(path: &Path) -> impl FnOnce(io::Error) -> MapError {
    move |source| MapError::Io {
        path: path.to_owned(),
        source,
    }
}

/// Where the map of a project lies.
#[derive(Debug, Clone)]
pub struct Atlas {
    dir: PathBuf,
}

impl Atlas {
    pub fn of_project(project: &Path) -> Self {
        Self {
            dir: project.join(FOLDER),
        }
    }

    /// What has been downloaded, if anything. A map of another version counts as none; it is drawn anew.
    pub fn read(&self) -> Option<Landscape> {
        let text = fs::read_to_string(self.dir.join(INDEX)).ok()?;
        let land: Landscape = serde_json::from_str(&text).ok()?;
        (land.format == Landscape::FORMAT).then_some(land)
    }

    /// The drawing of a sheet.
    pub fn image(&self, name: &str) -> Option<PathBuf> {
        let known = self.read()?.sheets.iter().any(|s| s.image == name);
        known.then(|| self.dir.join(name))
    }

    /// Downloads and draws the land under all places of `project`, in place of an older map. Rivers and towns
    /// are left out if their service fails, which the second result explains.
    pub fn draw(
        &self,
        project: &Project,
        access: Access,
        mut progress: impl FnMut(&str),
    ) -> Result<(Landscape, Option<MapError>)> {
        let frames = plan(project);
        let first = frames.first().ok_or(MapError::NoPlaces)?;
        let client = Client::new(access);
        let parent = self.dir.parent().unwrap_or(&self.dir);
        // Complete before it takes the place of the old one.
        let new = tempfile::Builder::new()
            .prefix(".map-")
            .tempdir_in(parent)
            .map_err(at(parent))?;
        let mut land = Landscape {
            format: Landscape::FORMAT,
            origin: [first.x, first.y],
            ..Landscape::default()
        };
        let mut problem = None;
        for (n, frame) in frames.iter().enumerate() {
            progress(&format!("sheet {} of {}: hills", n + 1, frames.len()));
            let image = format!("sheet-{n}.jpg");
            let path = new.path().join(&image);
            let jpeg = relief::draw(&client, frame)?;
            fs::write(&path, jpeg).map_err(at(&path))?;
            land.sheets.push(Sheet {
                image,
                x: frame.x - first.x,
                y: frame.y - first.y,
                width: frame.width,
                height: frame.height,
            });
            if problem.is_none() {
                progress(&format!(
                    "sheet {} of {}: rivers and towns",
                    n + 1,
                    frames.len()
                ));
                match osm::ask(&client, frame, land.origin) {
                    Ok((rivers, towns)) => {
                        land.rivers.extend(rivers);
                        for town in towns {
                            // The coarse sheet knows the cities already.
                            if !land.towns.iter().any(|t| (t.x, t.y) == (town.x, town.y)) {
                                land.towns.push(town);
                            }
                        }
                    }
                    Err(e) => problem = Some(e),
                }
            }
        }
        let index = new.path().join(INDEX);
        let text = serde_json::to_string(&land).map_err(MapError::Answer)?;
        fs::write(&index, text).map_err(at(&index))?;
        match fs::remove_dir_all(&self.dir) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(at(&self.dir)(e)),
            _ => {}
        }
        fs::rename(new.keep(), &self.dir).map_err(at(&self.dir))?;
        Ok((land, problem))
    }
}
