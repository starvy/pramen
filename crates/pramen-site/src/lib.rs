//! A static website of a project.
//!
//! A website is a folder with three kinds of content: `data` with plain JSON, `public/media` with pictures,
//! and a template that turns them into pages. The first two belong to pramen and are replaced on every
//! update. The template is copied once and then belongs to whoever designs the website.
//!
//! What may be published is decided in `pramen-core`, not here: everything is read as [`Viewer::Public`].

mod data;
mod report;
mod template;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use jiff::ZonedDateTime;
use pramen_core::{
    HistoricalDate, Id, Kind, LIFETIME, Project, Viewer,
    geo::{self, Landscape},
    model::{File, Part},
};
use pramen_engine::{Engine, EngineError};
use pramen_map::Atlas;
use pramen_media::{Media, MediaError, ViewOptions, view};
use serde::Serialize;

pub use data::FORMAT;
pub use report::report;
pub use template::Template;

/// Longer side of a picture, enough to read an entry of a register on a large screen.
const LARGE: u32 = 1800;
/// Enough for a phone or a list.
const SMALL: u32 = 720;

const DATA: &str = "data";
const MEDIA: &str = "public/media";

#[derive(Debug, thiserror::Error)]
pub enum SiteError {
    #[error(transparent)]
    Engine(#[from] EngineError),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error(
        "{} is not empty; name a new folder, or refresh an existing website with `pramen site update`",
        .0.display()
    )]
    NotEmpty(PathBuf),
    #[error("{} is not a website made by pramen: it has no {manifest}; make one with `pramen site new`", .0.display(), manifest = template::MANIFEST)]
    NotSite(PathBuf),
    #[error(
        "there is no template `{0}`; use `default` or the path of a folder with a {manifest}", manifest = template::MANIFEST)]
    NoTemplate(String),
    #[error("{} is not valid: {problem}; it needs `name` and `formats`, such as {{\"name\": \"default\", \"formats\": [{FORMAT}]}}", path.display())]
    Manifest { path: PathBuf, problem: String },
    #[error(
        "the template `{name}` reads data format {}, but this pramen writes format {FORMAT}. Nothing was changed. Either make a new website with `pramen site new` and move your changes there, or adapt this one to format {FORMAT}, which the README of a new website describes, and add {FORMAT} to `formats` in its {manifest}",
        known.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "),
        manifest = template::MANIFEST
    )]
    Format { name: String, known: Vec<u32> },
    #[error(
        "the tree has nowhere to start: {}",
        .0.map_or_else(
            || "choose whose ancestors to show with `pramen root P1`".to_owned(),
            |id| format!("{id} is limited by `visible_to`, so nobody may see them; choose another person with `pramen root`"),
        )
    )]
    NoRoot(Option<Id>),
}

type Result<T, E = SiteError> = std::result::Result<T, E>;

fn at(path: &Path) -> impl FnOnce(io::Error) -> SiteError {
    move |source| SiteError::Io {
        path: path.to_owned(),
        source,
    }
}

/// What was written.
#[derive(Debug)]
pub struct Written {
    /// People with a name, records, stories and pictures.
    pub people: usize,
    pub records: usize,
    pub stories: usize,
    pub images: usize,
    /// Pictures that may be shown but could not be, and why.
    pub missing: Vec<String>,
}

/// The current year, which decides who may still be alive.
pub fn this_year() -> i32 {
    i32::from(ZonedDateTime::now().year())
}

/// Which images of records are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Entries {
    /// Only those the owner has made public one by one.
    #[default]
    Permitted,
    /// Also the cut-outs of all records that are shown and older than anybody living. An image can say more
    /// than was read of it, so newer ones still need a decision, and so does a whole page.
    AllOld,
}

/// Creates a website in `dir`, which must be new or empty.
pub fn create(
    engine: Engine,
    dir: &Path,
    template: &Template,
    entries: Entries,
) -> Result<Written> {
    template.understands()?;
    match fs::read_dir(dir) {
        Ok(entries) => {
            if entries.count() > 0 {
                return Err(SiteError::NotEmpty(dir.to_owned()));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(at(dir)(e)),
    }
    let public = public(engine, entries)?;
    fs::create_dir_all(dir).map_err(at(dir))?;
    template.copy_to(dir)?;
    write(&public, dir)
}

/// Refreshes data and pictures and leaves everything else as it is.
pub fn update(engine: Engine, dir: &Path, entries: Entries) -> Result<Written> {
    if !dir.join(template::MANIFEST).exists() {
        return Err(SiteError::NotSite(dir.to_owned()));
    }
    Template::folder(dir)?.understands()?;
    write(&public(engine, entries)?, dir)
}

/// All that this crate ever gets to see of a project, apart from the report to the owner.
struct Public {
    project: Project,
    root: Id,
    media: Media,
    atlas: Atlas,
    /// Files that are cut-outs of records and may be shown as such, though not as pictures of their own.
    cuttings: BTreeMap<Id, File>,
    /// Images of the records whose cut-outs are shown without a decision about each.
    old: BTreeMap<Id, Vec<Part>>,
    /// Claims whose proof the family keeps.
    kept: BTreeSet<Id>,
}

fn public(mut engine: Engine, entries: Entries) -> Result<Public> {
    let whole = engine.project()?.into_owned();
    let root = whole.root;
    let year = this_year();
    let viewer = Viewer::Public { year };
    let kept = whole.kept_by_family(&viewer);
    engine.set_viewer(viewer);
    let project = engine.project()?.into_owned();
    let mut old = BTreeMap::new();
    let mut cuttings = BTreeMap::new();
    if entries == Entries::AllOld {
        let is_old = |date: HistoricalDate| date.latest().is_some_and(|d| d.0 < year - LIFETIME);
        for (id, _) in project
            .records()
            .filter(|(_, r)| r.date.is_some_and(is_old))
        {
            // What the public sees of a record no longer names files that are not public.
            let parts = whole
                .record(id)
                .map(|r| r.parts.clone())
                .unwrap_or_default();
            for file in parts.iter().filter_map(|part| part.file) {
                let undecided = whole.file(file).filter(|f| f.visible_to.is_none());
                cuttings.extend(undecided.map(|f| (file, f.clone())));
            }
            old.insert(id, parts);
        }
    }
    Ok(Public {
        root: project.root.ok_or(SiteError::NoRoot(root))?,
        media: Media::of_project(engine.dir()),
        atlas: Atlas::of_project(engine.dir()),
        project,
        cuttings,
        old,
        kept,
    })
}

fn write(public: &Public, dir: &Path) -> Result<Written> {
    // Complete before it takes the place of the old one, and on the same disk.
    let new = tempfile::Builder::new()
        .prefix(".pramen-")
        .tempdir_in(dir)
        .map_err(at(dir))?;
    let media = new.path().join("media");
    let folder = new.path().join(DATA);
    for path in [&media, &folder] {
        fs::create_dir(path).map_err(at(path))?;
    }

    let mut missing = Vec::new();
    let images = pictures(public, &media, &mut missing)?;
    let today = ZonedDateTime::now().date().to_string();
    let data = data::data(&public.project, public.root, &images, &public.kept, today);
    save(&folder, "site", &json(&data.site))?;
    list(&folder, "people", &data.people)?;
    list(&folder, "claims", &data.claims)?;
    list(&folder, "records", &data.records)?;
    list(&folder, "sources", &data.sources)?;
    list(&folder, "places", &data.places)?;
    list(&folder, "photos", &data.photos)?;
    list(&folder, "stories", &data.stories)?;
    list(&folder, "questions", &data.questions)?;
    save(&folder, "journey", &json(&data.journey))?;
    save(&folder, "land", &json(&land(public, &data, &media)?))?;

    // Everything old goes, above all what may no longer be shown.
    for (from, to) in [(folder, dir.join(DATA)), (media, dir.join(MEDIA))] {
        match fs::remove_dir_all(&to) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(at(&to)(e)),
            _ => {}
        }
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(at(parent))?;
        }
        fs::rename(&from, &to).map_err(at(&to))?;
    }
    Ok(Written {
        people: data.people.iter().filter(|p| !p.living).count(),
        records: data.records.len(),
        stories: data.stories.len(),
        images: images.values().map(Vec::len).sum(),
        missing,
    })
}

/// Copies the drawings of the land around the places on the map of the website.
fn land(public: &Public, data: &data::Data, media: &Path) -> Result<Option<Landscape>> {
    let journey = &data.journey;
    let stays = journey.stays.iter().map(|s| &s.place);
    let shown: BTreeSet<&String> = stays
        .chain(journey.events.iter().map(|e| &e.place))
        .collect();
    let places = data.places.iter().filter(|p| shown.contains(&p.id));
    let points: Vec<[f64; 2]> = places.filter_map(|p| p.at.map(geo::project)).collect();
    let Some(land) = public.atlas.read().map(|land| land.only(&points)) else {
        return Ok(None);
    };
    let folder = media.join("map");
    fs::create_dir(&folder).map_err(at(&folder))?;
    for sheet in &land.sheets {
        let Some(from) = public.atlas.image(&sheet.image) else {
            continue;
        };
        fs::copy(&from, folder.join(&sheet.image)).map_err(at(&from))?;
    }
    Ok(Some(land))
}

/// One item on a line, so that a diff of two exports can be read.
fn list<T: Serialize>(folder: &Path, name: &str, items: &[T]) -> Result<()> {
    let lines: Vec<String> = items.iter().map(json).collect();
    save(folder, name, &format!("[\n{}\n]\n", lines.join(",\n")))
}

fn json<T: Serialize>(content: &T) -> String {
    serde_json::to_string(content).expect("plain data has string keys")
}

fn save(folder: &Path, name: &str, text: &str) -> Result<()> {
    let path = folder.join(format!("{name}.json"));
    fs::write(&path, text).map_err(at(&path))
}

/// Saves every picture that may be shown. They are drawn anew, so nothing hidden in the original, such as
/// where a photograph was taken, comes along.
fn pictures(public: &Public, folder: &Path, missing: &mut Vec<String>) -> Result<data::Images> {
    let mut images = data::Images::new();
    let project = &public.project;
    for (id, file) in project.files() {
        let path = public.media.file(file);
        match picture(&path, None, folder, &id.to_string().to_lowercase()) {
            Ok(image) => drop(images.insert(id, vec![image])),
            Err(Problem::Site(e)) => return Err(e),
            Err(Problem::Media(e)) => missing.push(format!("{id}: {e}")),
        }
    }
    for (id, record) in project.records() {
        let allowed = project
            .get(id)
            .is_some_and(pramen_core::Entity::is_published);
        let mut parts = Vec::new();
        let old = public.old.get(&id);
        let file = |id| project.file(id).or_else(|| public.cuttings.get(&id));
        for (n, part) in (1..).zip(old.unwrap_or(&record.parts)) {
            // A file is there only if it is public itself, or the cut-out of an old record.
            let path = match (part.scan, part.file.and_then(file)) {
                (Some(scan), _) if allowed || old.is_some() && part.region.is_some() => {
                    public.media.scan(record.source, scan)
                }
                (None, Some(file)) => Ok(public.media.file(file)),
                _ => continue,
            };
            let name = format!("{}-{n}", id.to_string().to_lowercase());
            let saved = path
                .map_err(Problem::Media)
                .and_then(|path| picture(&path, part.region, folder, &name));
            match saved {
                Ok(image) => parts.push(image),
                Err(Problem::Site(e)) => return Err(e),
                Err(Problem::Media(e)) => missing.push(format!("{id}: {e}")),
            }
        }
        if !parts.is_empty() {
            images.insert(id, parts);
        }
    }
    debug_assert!(
        images
            .keys()
            .all(|id| matches!(id.kind, Kind::File | Kind::Record))
    );
    Ok(images)
}

enum Problem {
    /// This picture has to be left out.
    Media(MediaError),
    Site(SiteError),
}

fn picture(
    path: &Path,
    region: Option<pramen_core::Region>,
    folder: &Path,
    name: &str,
) -> Result<data::Image, Problem> {
    let save = |from: &Path, region, max_side, name: String| {
        let options = ViewOptions {
            region,
            max_side,
            ..ViewOptions::default()
        };
        let picture = view(from, &options).map_err(Problem::Media)?;
        let to = folder.join(&name);
        fs::write(&to, &picture.jpeg).map_err(|e| Problem::Site(at(&to)(e)))?;
        Ok(data::Image {
            src: name,
            width: picture.width,
            height: picture.height,
            small: None,
        })
    };
    let mut large = save(path, region, LARGE, format!("{name}.jpg"))?;
    if large.width.max(large.height) > SMALL * 3 / 2 {
        let from = folder.join(&large.src);
        let small = save(&from, None, SMALL, format!("{name}-small.jpg"))?;
        large.small = Some(Box::new(small));
    }
    Ok(large)
}
