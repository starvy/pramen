//! `pramen fetch` and `pramen pace`: images of scans into the project's media folder, and how fast.

use std::{
    collections::HashSet,
    fmt::Write as _,
    path::PathBuf,
    sync::{Mutex, PoisonError},
};

use anyhow::{Context as _, Result, bail};
use clap::Args;
use pramen_archive::{Access, Outcome, Pace, Paces, Scan};
use pramen_core::Id;
use pramen_engine::{Act, Engine, Look};
use pramen_media::Media;

#[derive(Args)]
#[command(
    override_usage = "pramen fetch <SOURCE> <SCAN> <URL>\n       pramen fetch <SOURCE> --list <FILE>",
    after_help = "Stops at the first refusal by the site. Do not look for another way in then."
)]
pub struct FetchArgs {
    source: Id,
    /// Number of the scan in the source, counted from 1.
    #[arg(required_unless_present = "list", requires = "url")]
    scan: Option<u32>,
    /// Address of the image itself, not of the page that shows it.
    url: Option<String>,
    /// File with a line `scan<TAB>url` for each scan; `-` reads standard input.
    #[arg(long, value_name = "FILE", conflicts_with_all = ["scan", "url"])]
    list: Option<PathBuf>,
}

#[derive(Args)]
pub struct PaceArgs {
    /// Host of the images, such as `images.example.org`. Without it, all paces are listed.
    host: Option<String>,
    /// Seconds between the starts of two requests, 0.2 to 60.
    #[arg(long, value_name = "SECONDS", requires = "host")]
    every: Option<f64>,
    /// Requests that may run at once, 1 to 8.
    #[arg(long, value_name = "COUNT", requires = "host")]
    parallel: Option<usize>,
    /// Go back to the default.
    #[arg(long, requires = "host", conflicts_with_all = ["every", "parallel"])]
    reset: bool,
}

pub fn run(engine: &mut Engine, args: &FetchArgs) -> Result<()> {
    let source = args.source;
    let scans = match (args.scan, &args.url, &args.list) {
        (Some(number), Some(url), _) => vec![scan(number, url)?],
        (.., Some(file)) => parse_list(&crate::read(file)?)?,
        _ => bail!("give a scan and the address of its image, or `--list FILE`"),
    };
    let project = engine.project()?;
    let volume = project
        .source(source)
        .with_context(|| format!("{source} is not a source of this project"))?;
    let last = volume.scans;
    if let Some(last) = last
        && let Some(beyond) = scans.iter().find(|s| s.number > last)
    {
        bail!(
            "{source} has only {last} scans, so there is no scan {}",
            beyond.number
        );
    }
    let folder = Media::of_project(engine.dir()).scans(source)?;

    // Several scans may arrive at once.
    let engine = Mutex::new(engine);
    let outcome = |scan: &Scan, outcome: &Outcome<'_>| {
        let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        let look = Look {
            scans: Some((scan.number, scan.number)),
            regions: &[],
        };
        engine.note(Act::Fetching, &[source], look);
        print_outcome(scan, outcome);
    };
    let report = pramen_archive::fetch(&Access::of_user()?, &folder, &scans, &outcome)?;
    if let Some(reason) = report.stopped {
        let context = format!("stopped with {} of {} scans left", report.left, scans.len());
        return Err(anyhow::Error::new(reason).context(context));
    }
    if report.failed > 0 {
        bail!(
            "{} of {} scans could not be fetched",
            report.failed,
            scans.len()
        );
    }
    Ok(())
}

fn print_outcome(scan: &Scan, outcome: &Outcome<'_>) {
    let number = scan.number;
    match outcome {
        Outcome::Saved(path) => println!("scan {number}: {}", path.display()),
        Outcome::Present(path) => println!("scan {number}: already at {}", path.display()),
        Outcome::Failed(error) => eprintln!("scan {number}: {error}"),
    }
}

fn scan(number: u32, url: &str) -> Result<Scan> {
    if number == 0 {
        bail!("there is no scan 0; they are counted from 1");
    }
    Ok(Scan {
        number,
        address: url.parse()?,
    })
}

/// Lines of `scan<TAB>url`. One bad line refuses the whole list, before anything is asked.
fn parse_list(text: &str) -> Result<Vec<Scan>> {
    let mut seen = HashSet::new();
    let mut scans = Vec::new();
    for (line, n) in text.lines().zip(1..) {
        if line.trim().is_empty() {
            continue;
        }
        let parsed = parse_line(line).with_context(|| format!("line {n}"))?;
        if !seen.insert(parsed.number) {
            bail!("line {n}: scan {} is in the list twice", parsed.number);
        }
        scans.push(parsed);
    }
    if scans.is_empty() {
        bail!("the list is empty; it needs a line `scan<TAB>url` for each scan");
    }
    Ok(scans)
}

fn parse_line(line: &str) -> Result<Scan> {
    let (number, url) = line
        .trim()
        .split_once(char::is_whitespace)
        .and_then(|(number, url)| Some((number.parse().ok()?, url.trim())))
        .with_context(|| {
            format!(
                "`{line}` is not `scan<TAB>url`, such as `12<TAB>https://images.example.org/12.jpg`"
            )
        })?;
    scan(number, url)
}

/// Sets the pace of a host if asked to, and describes the paces.
pub fn pace(args: &PaceArgs, agent: bool) -> Result<String> {
    let paces = Paces::of_user()?;
    let Some(host) = &args.host else {
        let mut text = format!("default: {}\n", Pace::DEFAULT);
        for (host, pace) in paces.all()? {
            writeln!(text, "{host}: {pace}")?;
        }
        return Ok(text);
    };
    let changes = args.reset || args.every.is_some() || args.parallel.is_some();
    if changes && agent {
        bail!(
            "only the owner of this computer decides how fast a site is asked; ask them to run `pramen pace`"
        );
    }
    if args.reset {
        paces.reset(host)?;
    } else if changes {
        let now = paces.get(host)?;
        let every = args.every.unwrap_or(now.every());
        let parallel = args.parallel.unwrap_or(now.parallel());
        paces.set(host, Pace::new(every, parallel)?)?;
    }
    Ok(format!("{host}: {}\n", paces.get(host)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_taken_whole_or_not_at_all() {
        let good = "12\thttps://a.test/x.jpg\n\n 7  https://a.test/y.jpg\r\n";
        let numbers: Vec<_> = parse_list(good).unwrap().iter().map(|s| s.number).collect();
        assert_eq!(numbers, [12, 7]);
        for (bad, message) in [
            ("", "empty"),
            ("12", "line 1"),
            ("\nx\thttps://a.test/", "line 2"),
            ("0\thttps://a.test/", "counted from 1"),
            ("1\tfile:///etc/passwd", "https://"),
            ("1\thttps://a.test/1\n1\thttps://a.test/2", "twice"),
        ] {
            let error = format!("{:#}", parse_list(bad).unwrap_err());
            assert!(error.contains(message), "{bad}: {error}");
        }
    }
}
