//! `pramen import` and `pramen export --gedcom`: exchange with other programs.

use std::{
    fmt::Write as _,
    fs::{self, File},
    io::{Cursor, Read, Write as _},
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, bail};
use clap::Args;
use pramen_core::{Actor, ActorKind, Kind, Viewer, date::PartialDate};
use pramen_engine::Engine;
use pramen_gedcom::{Gedzip, MAX_TEXT, Options, Report, StoredFile, Version};
use pramen_media::Media;

/// Groups of losses, and places of each, that are listed without `--all`.
const LISTED: usize = 12;

#[derive(Args)]
pub struct ImportArgs {
    /// A .ged file, with its pictures beside it, or a .gdz archive.
    file: PathBuf,
    /// Say what would come in, without storing anything.
    #[arg(long)]
    dry_run: bool,
    /// How the file is written, such as windows-1250, if names come out wrong.
    #[arg(long)]
    encoding: Option<String>,
    /// List every single thing that did not fit.
    #[arg(long)]
    all: bool,
}

#[derive(Args)]
pub struct ExportArgs {
    /// Write GEDCOM to this file. A name ending in .gdz makes an archive with the pictures.
    #[arg(long, value_name = "FILE")]
    pub gedcom: Option<PathBuf>,
    /// 7.0, or 5.5.1 for older programs.
    #[arg(long, default_value = "7.0", requires = "gedcom")]
    version: Version,
    /// Also write who may still be living, and what only some may see.
    #[arg(long, requires = "gedcom")]
    everything: bool,
    /// List every single thing that did not fit.
    #[arg(long, requires = "gedcom")]
    all: bool,
}

/// Where the pictures of a file are.
enum Pictures {
    Folder(PathBuf),
    Archive(Box<Gedzip<File>>),
}

impl Pictures {
    /// Puts a picture into the library, if it is there.
    fn add(&mut self, written: &str, library: &Media) -> Result<Option<StoredFile>> {
        for path in pramen_gedcom::paths(written) {
            let stored = match self {
                Self::Folder(folder) => {
                    // A link inside the folder may still lead out of it.
                    let found = folder.join(&path).canonicalize();
                    let found = found
                        .ok()
                        .filter(|f| f.starts_with(&*folder) && f.is_file());
                    found.map(|file| library.add(&file)).transpose()?
                }
                Self::Archive(archive) => {
                    let extension = path.rsplit('.').next().unwrap_or_default();
                    let suffix = format!(".{extension}");
                    let mut copy = tempfile::Builder::new().suffix(&suffix).tempfile()?;
                    let found = archive.unpack(&path, &mut copy)?;
                    found.then(|| library.add(copy.path())).transpose()?
                }
            };
            if let Some(stored) = stored {
                return Ok(Some(StoredFile {
                    hash: stored.hash,
                    extension: stored.extension,
                }));
            }
        }
        Ok(None)
    }
}

pub fn import(engine: &mut Engine, actor: &str, args: &ImportArgs) -> Result<String> {
    let path = &args.file;
    let shown = || path.display().to_string();
    let (bytes, mut pictures) = open(path).with_context(shown)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // A dry run looks at the pictures as well, but keeps them elsewhere.
    let elsewhere = tempfile::tempdir()?;
    let folder = if args.dry_run {
        elsewhere.path()
    } else {
        engine.dir()
    };
    let library = Media::of_project(folder);
    let mut failed = None;
    let mut media = |written: &str| match pictures.add(written, &library) {
        Ok(stored) => stored,
        Err(error) => {
            failed.get_or_insert(error);
            None
        }
    };
    let import = {
        let project = engine.project()?;
        let encoding = args.encoding.as_deref();
        pramen_gedcom::import(&bytes, &name, encoding, &project, &mut media).with_context(shown)?
    };
    if let Some(error) = failed {
        return Err(error);
    }

    // A person started it, but judged nothing in it, and agents may correct it.
    engine.set_actor(Actor {
        kind: ActorKind::Import,
        name: actor.to_owned(),
    });
    let applied = engine.apply(&import.ops, &format!("Import {name}"), args.dry_run)?;

    let mut out = format!("{name}: {}\n", import.about);
    if import.guessed {
        out.push_str("the file does not say how it is written; if names look wrong, repeat with --encoding, such as windows-1250 or windows-1252\n");
    }
    let counts: Vec<String> = import
        .counts
        .iter()
        .map(|(kind, n)| plural(*kind, *n))
        .collect();
    let _ = writeln!(out, "{}", counts.join(", "));
    match applied.number {
        Some(number) => {
            let _ = writeln!(
                out,
                "applied as #{number}; `pramen undo {number}` takes it back"
            );
        }
        None => out.push_str("dry run, nothing stored\n"),
    }
    if !import.known.is_empty() {
        let _ = writeln!(
            out,
            "{} people have the name and year of birth of somebody who was here before; compare and `merge` them:",
            import.known.len()
        );
        for (name, known) in import
            .known
            .iter()
            .take(if args.all { usize::MAX } else { LISTED })
        {
            let _ = writeln!(out, "  {known} {name}");
        }
    }
    if !applied.new_findings.is_empty() {
        let _ = writeln!(
            out,
            "{} new findings; see `pramen check`",
            applied.new_findings.len()
        );
    }
    if engine.project()?.root.is_none() && !args.dry_run {
        out.push_str("choose the person the research starts from: `pramen root P1`\n");
    }
    list(&mut out, &import.report, args.all);
    Ok(out)
}

fn open(path: &Path) -> Result<(Vec<u8>, Pictures)> {
    let mut file = File::open(path)?;
    let mut start = Vec::new();
    (&mut file).take(4).read_to_end(&mut start)?;
    if pramen_gedcom::is_gedzip(&start) {
        let mut archive = Gedzip::open(file)?;
        return Ok((archive.gedcom()?, Pictures::Archive(Box::new(archive))));
    }
    // One more byte than allowed, so that the import says what is wrong.
    file.take(MAX_TEXT as u64).read_to_end(&mut start)?;
    let folder = path.canonicalize()?;
    let folder = folder.parent().unwrap_or(&folder).to_owned();
    Ok((start, Pictures::Folder(folder)))
}

pub fn export(engine: &mut Engine, file: &Path, args: &ExportArgs) -> Result<String> {
    if file.exists() {
        bail!(
            "{} exists; choose another name or remove it first",
            file.display()
        );
    }
    let today = jiff::tz::Offset::UTC
        .to_datetime(jiff::Timestamp::now())
        .date();
    let year = i32::from(today.year());
    let today = PartialDate {
        year,
        month: u8::try_from(today.month()).ok(),
        day: u8::try_from(today.day()).ok(),
    };
    let library = Media::of_project(engine.dir());
    let project = engine.project()?;
    let options = Options {
        version: args.version,
        today,
    };
    let before = Kind::ALL.map(|kind| (kind, project.count(kind)));
    let (shown, hidden) = if args.everything {
        (project.into_owned(), 0)
    } else {
        let public = Viewer::Public { year };
        (project.seen_by(&public), project.private(&public).len())
    };
    let export = pramen_gedcom::export(&shown, options);
    let archive = file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("gdz"));
    let files = export
        .files
        .iter()
        .filter_map(|(path, id)| Some((path, library.file(shown.file(*id)?))));
    let (present, missing): (Vec<_>, Vec<_>) = files.partition(|(_, file)| file.is_file());

    let mut to = File::create_new(file).with_context(|| file.display().to_string())?;
    let mut unreadable = Vec::new();
    let written = if archive {
        let files = present.iter().filter_map(|(path, file)| {
            let content: std::io::Result<Box<dyn Read>> = if args.everything || !is_jpeg(path) {
                File::open(file).map(|file| Box::new(file) as Box<dyn Read>)
            } else if let Ok(jpeg) = pramen_media::redrawn(file) {
                // Cameras write into photographs where they were taken, and with which device.
                Ok(Box::new(Cursor::new(jpeg)))
            } else {
                unreadable.push(path.as_str());
                return None;
            };
            Some(((*path).clone(), content))
        });
        pramen_gedcom::write_gedzip(&mut to, &export.text, files).map_err(anyhow::Error::from)
    } else {
        to.write_all(export.text.as_bytes())
            .map_err(anyhow::Error::from)
    };
    if let Err(error) = written {
        // Half a file would pass for a whole one.
        let _ = fs::remove_file(file);
        return Err(error.context(file.display().to_string()));
    }

    let mut out = format!(
        "wrote {}: {}, {}\n",
        file.display(),
        plural(Kind::Person, shown.count(Kind::Person)),
        plural(Kind::File, present.len() - unreadable.len()),
    );
    if args.everything {
        out.push_str("WARNING: this file tells everything about living people and what only some may see. Do not publish it or send it to a website\n");
    } else {
        let _ = writeln!(
            out,
            "{hidden} people who may be living are left out or only called `Living`, and so are pictures and whatever else is not meant for the public, as on a website. --everything includes it all"
        );
        let gone = before.map(|(kind, n)| (kind, n.saturating_sub(shown.count(kind))));
        let gone = gone.into_iter().filter(|(_, n)| *n > 0);
        let gone: Vec<String> = gone.map(|(kind, n)| plural(kind, n)).collect();
        if !gone.is_empty() {
            let _ = writeln!(out, "left out for that reason: {}", gone.join(", "));
        }
    }
    if !archive && !present.is_empty() {
        out.push_str("pictures are not in the file, which looks for them in media/files; a name ending in .gdz takes them along\n");
    }
    let as_they_are = present.iter().filter(|(path, _)| !is_jpeg(path)).count();
    if archive && !args.everything && as_they_are > 0 {
        let _ = writeln!(
            out,
            "{} that are not JPEG went as they are, with whatever programs wrote into them, such as an author",
            plural(Kind::File, as_they_are)
        );
    }
    not_taken_along(&mut out, &unreadable, &missing);
    list(&mut out, &export.report, args.all);
    Ok(out)
}

fn is_jpeg(path: &str) -> bool {
    let extension = Path::new(path).extension();
    extension.is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"))
}

fn not_taken_along(out: &mut String, unreadable: &[&str], missing: &[(&String, PathBuf)]) {
    if !unreadable.is_empty() {
        let _ = writeln!(
            out,
            "left out, because they cannot be read as pictures: {}",
            unreadable.join(", ")
        );
    }
    if !missing.is_empty() {
        let _ = writeln!(
            out,
            "{} not in the library: {}",
            plural(Kind::File, missing.len()),
            missing[0].0
        );
    }
}

fn list(out: &mut String, report: &Report, all: bool) {
    if report.is_empty() {
        return;
    }
    out.push_str(&report.text((!all).then_some(LISTED)));
    if !all
        && report
            .groups()
            .any(|(_, _, _, places)| places.len() > LISTED)
    {
        out.push_str("--all lists every one\n");
    }
}

fn plural(kind: Kind, n: usize) -> String {
    match (kind, n) {
        (_, 1) => format!("1 {kind}"),
        (Kind::Person, _) => format!("{n} people"),
        (Kind::Story, _) => format!("{n} stories"),
        _ => format!("{n} {kind}s"),
    }
}
