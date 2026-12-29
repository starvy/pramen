//! `pramen view`: a look at an image, at a size and contrast that can be read.

use std::{fmt::Write as _, path::PathBuf};

use anyhow::{Context as _, Result, bail};
use clap::Args;
use pramen_core::{Id, Kind, Region};
use pramen_engine::{Act, Engine};
use pramen_media::{Media, ViewOptions, view};

#[derive(Args)]
pub struct ViewArgs {
    /// A source with a scan number, a record or a file: `S3 12`, `R7`, `F2`.
    id: Id,
    scan: Option<u32>,
    /// Part of the image, or of the entry, as `x,y,w,h` in fractions of it.
    #[arg(long)]
    region: Option<Region>,
    /// Longer side in pixels.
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

pub fn run(engine: &mut Engine, args: &ViewArgs) -> Result<String> {
    let media = Media::of_project(engine.dir());
    let project = engine.project()?;
    let images = match (args.id.kind, args.scan) {
        (Kind::Source, Some(scan)) => vec![media.scan(args.id, scan).map(|path| (path, None))],
        (Kind::Source, None) => bail!("which scan of {}? Such as `view {} 12`", args.id, args.id),
        (Kind::Record, _) => media.images(&project, args.id)?,
        (Kind::File, _) => {
            let file = project
                .file(args.id)
                .with_context(|| format!("{} does not exist", args.id))?;
            vec![Ok((media.file(file), None))]
        }
        _ => bail!("only sources, records and files have images"),
    };
    engine.note(Act::Reading, &[args.id], args.scan);
    let mut text = String::new();
    let mut missing = Vec::new();
    for (n, image) in images.into_iter().enumerate() {
        let picture = image.and_then(|(path, entry)| {
            let options = ViewOptions {
                region: match (entry, args.region) {
                    (Some(entry), Some(part)) => Some(entry.within(part)),
                    (entry, part) => entry.or(part),
                },
                max_side: args.max_side,
                enhance: args.enhance,
                grid: args.grid,
            };
            view(&path, &options)
        });
        let view = match picture {
            Ok(view) => view,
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
        std::fs::write(&output, &view.jpeg).with_context(|| output.display().to_string())?;
        writeln!(
            text,
            "{} {}x{} px, region {}",
            output.display(),
            view.width,
            view.height,
            view.region
        )?;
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
