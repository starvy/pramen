//! `pramen view`: a look at an image, at a size and contrast that can be read.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, bail};
use clap::Args;
use pramen_core::{Id, Kind, Region};
use pramen_engine::{Act, Engine, Look};
use pramen_media::{Image, Media, ScanList, Scans, View, ViewOptions, sheet, view};

#[derive(Args)]
pub struct ViewArgs {
    /// A source with a scan number, a record or a file: `S3 12`, `R7`, `F2`.
    id: Id,
    /// Several scans come on one sheet: `S3 12-15,18`. With --region, the same part of each.
    scan: Option<ScanList>,
    /// Part of the image, or of the entry, as `x,y,w,h` in fractions of it. Given twice for scans, both parts
    /// of each, such as the names on the left and on the right page.
    #[arg(long)]
    region: Vec<Region>,
    /// Longer side in pixels, of a sheet as a whole.
    #[arg(long, default_value_t = 1500)]
    max_side: u32,
    /// Grayscale with stretched contrast.
    #[arg(long)]
    enhance: bool,
    /// Draw coordinates.
    #[arg(long)]
    grid: bool,
    /// Where to save it. A record of several parts gives several files.
    #[arg(long, short)]
    output: PathBuf,
}

impl ViewArgs {
    fn options(&self, region: Option<Region>) -> ViewOptions {
        ViewOptions {
            region,
            max_side: self.max_side,
            enhance: self.enhance,
            grid: self.grid,
        }
    }
}

fn save(output: &Path, view: &View, what: &str) -> Result<String> {
    std::fs::write(output, &view.jpeg).with_context(|| output.display().to_string())?;
    Ok(format!("{} {what}{}\n", output.display(), view.caption()))
}

/// Leafs through a volume: many scans, or parts of them, on one sheet.
fn several(media: &Media, args: &ViewArgs, scans: &ScanList) -> Result<String> {
    let Scans { present, missing } = media.scans_in(args.id, scans)?;
    let picture = match (present.as_slice(), args.region.as_slice()) {
        ([], _) => None,
        ([(_, path)], [] | [_]) => Some(view(path, &args.options(args.region.first().copied()))?),
        (scans, regions) => Some(sheet(scans, regions, &args.options(None))?),
    };
    let mut text = match picture {
        Some(picture) => save(&args.output, &picture, "")?,
        None => String::new(),
    };
    if let Some(missing) = missing {
        if present.is_empty() {
            return Err(missing.into());
        }
        writeln!(text, "{missing}")?;
    }
    Ok(text)
}

pub fn run(engine: &mut Engine, args: &ViewArgs) -> Result<String> {
    let media = Media::of_project(engine.dir());
    let project = engine.project()?;
    let scan = args.scan.as_ref().map(ScanList::first);
    let part = args.region.first().copied();
    let look = Look {
        scans: args
            .scan
            .as_ref()
            .map(|scans| (scans.first(), scans.last())),
        regions: &args.region,
    };
    if let (Kind::Source, Some(scans)) = (args.id.kind, &args.scan)
        && (!scans.is_single() || args.region.len() > 1)
    {
        engine.note(Act::Reading, &[args.id], look);
        return several(&media, args, scans);
    }
    if args.region.len() > 1 {
        bail!("several regions are for scans of a source");
    }
    let images = match (args.id.kind, scan) {
        (Kind::Source, Some(scan)) => vec![media.scan(args.id, scan).map(|path| Image {
            path,
            region: None,
            scan: Some((args.id, scan)),
        })],
        (Kind::Source, None) => bail!("which scan of {}? Such as `view {} 12`", args.id, args.id),
        (Kind::Record, _) => media.images(&project, args.id)?,
        (Kind::File, _) => {
            let file = project
                .file(args.id)
                .with_context(|| format!("{} does not exist", args.id))?;
            vec![Ok(Image {
                path: media.file(file),
                region: None,
                scan: None,
            })]
        }
        _ => bail!("only sources, records and files have images"),
    };
    engine.note(Act::Reading, &[args.id], look);
    let mut text = String::new();
    let mut missing = Vec::new();
    for (n, image) in images.into_iter().enumerate() {
        let picture = image.and_then(|image| {
            let region = match (image.region, part) {
                (Some(entry), Some(part)) => Some(entry.within(part)),
                (entry, part) => entry.or(part),
            };
            Ok((view(&image.path, &args.options(region))?, image))
        });
        let (view, image) = match picture {
            Ok(picture) => picture,
            Err(e) => {
                missing.push(e.to_string());
                continue;
            }
        };
        let mut output = args.output.clone();
        if n > 0 {
            let stem = output.file_stem().unwrap_or_default().to_string_lossy();
            output.set_file_name(format!("{stem}-{}.jpg", n + 1));
        }
        text.push_str(&save(&output, &view, &image.to_string())?);
    }
    let missing = missing.join("\n");
    if text.is_empty() {
        bail!(missing);
    }
    if !missing.is_empty() {
        writeln!(text, "{missing}")?;
    }
    Ok(text)
}
