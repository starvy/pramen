//! `pramen site`: a website of the project, without anybody who may be alive.

use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, Subcommand};
use pramen_engine::Engine;
use pramen_site::{Entries, Template, Written};

#[derive(Subcommand)]
pub enum SiteCommand {
    /// Create a website in a new folder, from a template.
    New {
        dir: PathBuf,
        /// `default`, or the folder of another template.
        #[arg(long, default_value = "default")]
        template: String,
        #[command(flatten)]
        show: Show,
    },
    /// Refresh data and pictures of a website. The template and changes to it stay.
    Update {
        dir: PathBuf,
        #[command(flatten)]
        show: Show,
    },
}

#[derive(Args)]
pub struct Show {
    /// Show the cut-out entries of all records older than anybody living, not only of those that are `public`.
    /// Whole pages and photographs still need a decision each. Ask the archives whether they agree.
    #[arg(long)]
    images: bool,
}

impl Show {
    const fn entries(&self) -> Entries {
        if self.images {
            Entries::AllOld
        } else {
            Entries::Permitted
        }
    }
}

pub fn run(mut engine: Engine, command: &SiteCommand) -> Result<()> {
    // Before anything is written, so that nobody publishes without having read it.
    crate::print(&pramen_site::report(&mut engine, pramen_site::this_year())?)?;
    let (dir, written) = match command {
        SiteCommand::New {
            dir,
            template,
            show,
        } => {
            let template = Template::find(template)?;
            (
                dir,
                pramen_site::create(engine, dir, &template, show.entries())?,
            )
        }
        SiteCommand::Update { dir, show } => {
            (dir, pramen_site::update(engine, dir, show.entries())?)
        }
    };
    let Written {
        people,
        records,
        stories,
        images,
        missing,
    } = written;
    for problem in missing {
        crate::print(&format!("image left out: {problem}\n"))?;
    }
    crate::print(&format!(
        "wrote {people} people, {records} records, {stories} stories and {images} images to {dir}\nbuild it with Node 22.23 or 24: cd {dir} && npm ci && npm run build\nthe website is then in {dir}/dist; what was published before stays online until you replace it\n",
        dir = dir.display()
    ))
}
