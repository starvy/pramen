//! The `pramen` command: everything the engine can do, for terminals, scripts and agents without MCP.

mod fetch;
mod gedcom;
mod install;
mod language;
mod site;
mod token;
mod view;

use std::{
    fmt::Write as _,
    io::{Read as _, Write as _},
    ops::RangeInclusive,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Context as _, Result};
use clap::{CommandFactory as _, Parser, Subcommand, builder::FalseyValueParser};
use pramen_core::{Actor, ActorKind, Id, Kind, Op};
use pramen_engine::{Engine, Restored, guide};
use pramen_map::Atlas;
use pramen_media::Media;

/// The one place where anybody asks how old their pramen is.
const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "\nIt never looks for a newer version by itself; see ",
    env!("CARGO_PKG_REPOSITORY"),
    "/releases"
);

/// Evidence-first genealogy for people and AI agents.
#[derive(Parser)]
#[command(name = "pramen", version, long_version = LONG_VERSION)]
struct Cli {
    /// Folder of the project.
    #[arg(
        long,
        short = 'C',
        global = true,
        env = "PRAMEN_PROJECT",
        default_value = "."
    )]
    project: PathBuf,
    /// Name under which changes are recorded.
    #[arg(long, global = true, env = "PRAMEN_ACTOR")]
    actor: Option<String>,
    /// Record changes as made by an AI agent, so that they respect what a person wrote.
    #[arg(long, global = true, env = "PRAMEN_AGENT", value_parser = FalseyValueParser::new())]
    agent: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a project.
    Init {
        #[arg(long)]
        title: String,
    },
    /// State of the research on one screen.
    Brief,
    /// Search names in any spelling, places, years and texts.
    Find {
        #[arg(required = true)]
        query: Vec<String>,
        /// `person`, `source`, `record`, `place`, …
        #[arg(long, value_parser = parse_kind)]
        kind: Option<Kind>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Everything about the given entities, such as P1 or R12.
    Show {
        #[arg(required = true)]
        ids: Vec<Id>,
    },
    /// Which scan of a source shows a page.
    Locate {
        source: Id,
        /// `393`, `214r`, `214v`, or a mark such as the letter `W`.
        page: String,
        #[arg(long, default_value = "")]
        section: String,
    },
    /// Download images of scans into the project, politely and none twice.
    Fetch(fetch::FetchArgs),
    /// Show or set how fast a site may be asked. Only the owner of this computer sets it.
    Pace(fetch::PaceArgs),
    /// Save a view of a scan, a record or a file as JPEG.
    View(view::ViewArgs),
    /// Copy a photograph or document into the project.
    Add {
        file: PathBuf,
        /// What it shows.
        #[arg(long)]
        title: String,
    },
    /// Apply a batch of operations, all or none. See `pramen guide`.
    Apply {
        /// JSON array of operations; `-` reads standard input.
        file: PathBuf,
        /// Why, in one sentence.
        #[arg(long, short)]
        reason: String,
        /// Check and report without storing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Get scans to read that nobody else is reading, for an hour; without a source, entries that need a
    /// second reading. With a question such as Q4: that question, so that nobody else works on it.
    Reserve {
        /// Source or open question.
        source: Option<Id>,
        /// Among which scans, such as `40-60`.
        #[arg(value_parser = parse_scans)]
        scans: Option<RangeInclusive<u32>>,
        /// How many scans (default 5) or entries (default 1).
        #[arg(long)]
        count: Option<usize>,
    },
    /// Hand in a second reading of a record and see where it differs.
    ///
    /// Write each word as it stands, `(?)` after one that is doubtful and `[…]` for what cannot be read.
    /// Case, accents, punctuation, line breaks and notes in brackets such as `[Father]` make no difference.
    Compare {
        record: Id,
        /// Text file with every word as read; `-` reads standard input.
        file: PathBuf,
    },
    /// Names in a source, or words similar to one that is hard to read and where to see them.
    Hints {
        source: Id,
        #[arg(long)]
        scan: Option<u32>,
        #[arg(long, default_value = "")]
        like: String,
    },
    /// Contradictions and weak spots.
    Check,
    /// Who changed what and why, newest first.
    History {
        id: Option<Id>,
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// Revert one change set by a new one.
    Undo { number: u32 },
    /// Changes agents would like to make to what a person wrote.
    Suggestions,
    /// Carry out a suggestion.
    Accept { number: u32 },
    /// Drop a suggestion.
    Decline { number: u32 },
    /// Go back to a copy of the project from one of the last days; without a name, list them.
    ///
    /// Copies are made by themselves, before the first change of a day and before an upgrade. Scans and files
    /// are not part of them and stay as they are.
    Restore { copy: Option<String> },
    /// Remove a person or file for good, also from history and backups. This cannot be undone.
    Erase {
        id: Id,
        /// Confirms that it cannot be undone.
        #[arg(long, required = true)]
        forever: bool,
        /// Leave the name where the text of something else in the project has it.
        #[arg(long)]
        keep_mentions: bool,
    },
    /// Set the person the research starts from.
    Root { person: Id },
    /// Give the project another title. It is shown on a website made from the project.
    Title { title: String },
    /// Add the content of a GEDCOM file (.ged) or GEDZIP archive (.gdz) to the project.
    Import(gedcom::ImportArgs),
    /// Print the whole project as JSON, or write it as GEDCOM.
    Export(gedcom::ExportArgs),
    /// Make a website of the project that can be hosted anywhere.
    #[command(subcommand)]
    Site(site::SiteCommand),
    /// Download the land under the places of the project, once: hills, rivers and towns. The services that
    /// have it learn the region, but none of the places.
    Map,
    /// Put the texts of the browser app into the project to translate them into another language, or see what a
    /// translation lacks. The app offers every language that is there.
    Language {
        /// Its code, such as `de`.
        code: String,
    },
    /// Print the rules of research and the format of operations.
    Guide,
    /// Serve the project to an AI agent over MCP on standard input and output.
    Mcp,
    /// Let programs in over HTTP, or shut them out again.
    #[command(subcommand)]
    Token(token::TokenCommand),
    /// Serve the project to browsers, and to programs over HTTP and MCP.
    Serve {
        #[arg(long, default_value_t = 4777)]
        port: u16,
        /// Let browsers in only through a link with a key, for a computer that others use too.
        #[arg(long)]
        key: bool,
    },
    /// Write the man pages and shell completions into a folder laid out like `/usr/share`.
    #[command(hide = true)]
    InstallFiles { dir: PathBuf },
}

fn parse_scans(text: &str) -> Result<RangeInclusive<u32>, String> {
    let (first, last) = text.split_once('-').unwrap_or((text, text));
    match (first.trim().parse(), last.trim().parse()) {
        (Ok(first), Ok(last)) if first <= last => Ok(first..=last),
        _ => Err("use one scan or a range, such as `40-60`".to_owned()),
    }
}

fn parse_kind(text: &str) -> Result<Kind, String> {
    let names = || Kind::ALL.map(Kind::as_str).join(", ");
    Kind::ALL
        .into_iter()
        .find(|kind| kind.as_str() == text)
        .ok_or_else(|| format!("use one of {}", names()))
}

/// Agents that run commands announce themselves in the environment. Their changes must not pass for those
/// of the person whose terminal they use.
fn agent_in_environment() -> Option<&'static str> {
    [
        ("CLAUDECODE", "Claude Code"),
        ("GEMINI_CLI", "Gemini CLI"),
        ("CURSOR_AGENT", "Cursor"),
    ]
    .into_iter()
    .find(|(variable, _)| std::env::var_os(variable).is_some_and(|value| !value.is_empty()))
    .map(|(_, name)| name)
}

fn main() -> ExitCode {
    // Standard output belongs to answers and to the MCP protocol; logs go to standard error.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("PRAMEN_LOG")
                .unwrap_or_else(|_| "warn".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        // `pramen show P1 | head` closes the pipe early, which is fine.
        Err(e) if is_broken_pipe(&e) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn is_broken_pipe(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<std::io::Error>()
        .is_some_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe)
}

fn print(text: &str) -> Result<()> {
    let mut out = std::io::stdout().lock();
    out.write_all(text.as_bytes())?;
    Ok(out.flush()?)
}

fn run(cli: Cli) -> Result<()> {
    let detected = agent_in_environment();
    let agent = cli.agent || detected.is_some();
    let kind = if agent {
        ActorKind::Agent
    } else {
        ActorKind::Human
    };
    let name = cli
        .actor
        .clone()
        .unwrap_or_else(|| detected.unwrap_or(kind.as_str()).to_owned());
    let actor = Actor { kind, name };
    let dir = &cli.project;
    let done = match &cli.command {
        Command::Init { title } => {
            Engine::create(dir, title, actor)?;
            format!(
                "created project `{title}` in {}. The title is shown on a website made from it; `pramen title` changes it\n",
                dir.display()
            )
        }
        Command::Guide => format!("{}\n\n{}\n", guide::INSTRUCTIONS, guide::APPLY),
        Command::Pace(args) => fetch::pace(args, agent)?,
        Command::Restore { copy: None } => Engine::copies_text(dir)?,
        Command::Restore { copy: Some(copy) } => restore(dir, copy, &actor)?,
        Command::InstallFiles { dir } => return install::write(Cli::command(), dir),
        _ => return with_project(cli, actor, agent, detected),
    };
    print(&done)
}

/// Commands that need an open project.
fn with_project(cli: Cli, actor: Actor, agent: bool, detected: Option<&'static str>) -> Result<()> {
    let mut engine = Engine::open(&cli.project, actor)?;
    let text = match cli.command {
        Command::Init { .. }
        | Command::Guide
        | Command::Pace(_)
        | Command::Restore { .. }
        | Command::InstallFiles { .. } => unreachable!("handled above"),
        Command::Brief => engine.brief_text()?,
        Command::Find { query, kind, limit } => engine.find_text(&query.join(" "), kind, limit)?,
        Command::Show { ids } => engine.show_text(&ids)?,
        Command::Locate {
            source,
            page,
            section,
        } => engine.locate_text(source, &section, &page)?,
        Command::Fetch(args) => return fetch::run(&mut engine, &args),
        Command::View(args) => view::run(&mut engine, &args)?,
        Command::Add { file, title } => add(&mut engine, &file, &title)?,
        Command::Apply {
            file,
            reason,
            dry_run,
        } => {
            let ops = read_ops(&file)?;
            engine.apply(&ops, &reason, dry_run)?.text(dry_run)
        }
        Command::Reserve {
            source,
            scans,
            count,
        } => match (source, scans) {
            (Some(source), Some(scans)) => {
                engine.reserve_text(source, scans, count.unwrap_or(5))?
            }
            (Some(question), None) if question.kind == Kind::Question => {
                engine.reserve_question_text(question)?
            }
            (Some(_), None) => anyhow::bail!("say among which scans, such as `40-60`"),
            (None, _) => engine.reserve_entries_text(count.unwrap_or(1))?,
        },
        Command::Compare { record, file } => engine.compare_text(record, &read(&file)?)?,
        Command::Hints { source, scan, like } => engine.hints_text(source, scan, &like)?,
        Command::Check => engine.check_text()?,
        Command::History { id, limit } => engine.history_text(id, limit)?,
        Command::Undo { number } => format!("undid #{number} as #{}\n", engine.undo(number)?),
        Command::Suggestions => engine.suggestions_text()?,
        Command::Accept { number } => engine.accept(number, None)?.text(false),
        Command::Decline { number } => {
            engine.decline(number)?;
            format!("declined suggestion {number}\n")
        }
        Command::Erase {
            id, keep_mentions, ..
        } => erase(&mut engine, id, keep_mentions)?,
        Command::Root { person } => {
            engine.set_root(person)?;
            format!("research starts from {person}\n")
        }
        Command::Title { title } => {
            engine.set_title(&title)?;
            format!("the project is called `{}`\n", title.trim())
        }
        Command::Import(args) => {
            let name = cli.actor.as_deref().or(detected);
            gedcom::import(&mut engine, name.unwrap_or("import"), &args)?
        }
        Command::Export(args) => match &args.gedcom {
            Some(file) => gedcom::export(&mut engine, file, &args)?,
            None => serde_json::to_string_pretty(&engine.project()?.export())? + "\n",
        },
        Command::Site(command) => return site::run(engine, &command),
        Command::Map => map(&mut engine)?,
        Command::Language { code } => language::run(engine.dir(), &code)?,
        Command::Mcp => {
            return Ok(runtime()?.block_on(pramen_mcp::serve_stdio(engine, cli.actor))?);
        }
        Command::Token(command) => token::run(&mut engine, command)?,
        Command::Serve { port, key } => return serve(engine, port, key, agent),
    };
    print(&text)
}

fn map(engine: &mut Engine) -> Result<String> {
    let atlas = Atlas::of_project(engine.dir());
    let access = pramen_archive::Access::of_user()?;
    let progress = |step: &str| eprintln!("{step}");
    let (land, problem) = atlas.draw(&*engine.project()?, access, progress)?;
    if let Some(problem) = problem {
        eprintln!("without all rivers and towns, try again later: {problem}");
    }
    Ok(format!(
        "drew {} sheets with {} rivers and {} towns; data: Terrain Tiles and © OpenStreetMap contributors\n",
        land.sheets.len(),
        land.rivers.len(),
        land.towns.len()
    ))
}

fn serve(engine: Engine, port: u16, locked: bool, agent: bool) -> Result<()> {
    let ready = |address, key: &pramen_server::Key| {
        // With the link an agent would pass for the person, whose edits no agent may touch.
        let sign_in = if !locked {
            format!("Open http://{address} in a browser on this computer.")
        } else if agent {
            format!(
                "Project at http://{address} for browsers that are signed in already. To sign in another one, \
                 a person runs `pramen serve --key` in their own terminal and opens the link it prints there."
            )
        } else {
            format!(
                "Open this link to sign in; keep it to yourself:\n  http://{address}{}",
                key.path()
            )
        };
        // Nobody may be listening on standard output, and the server runs regardless.
        let _ = print(&format!(
            "{sign_in}\n\
             Programs: http://{address}/api/v1 and /mcp, with a token from `pramen token add`\n\
             Ctrl+C stops.\n"
        ));
    };
    let stop = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    runtime()?
        .block_on(pramen_server::serve(engine, port, locked, ready, stop))
        .with_context(|| format!("port {port}"))
}

fn add(engine: &mut Engine, file: &Path, title: &str) -> Result<String> {
    let stored = Media::of_project(engine.dir()).add(file)?;
    let (id, change) = engine.add_file(title, &stored.hash, &stored.extension, None, None)?;
    Ok(match change {
        Some(number) => format!("applied as #{number}\ncreated: {id}\n"),
        None => format!("already there as {id}\n"),
    })
}

fn restore(dir: &Path, copy: &str, actor: &Actor) -> Result<String> {
    let was = match Engine::restore(dir, copy, actor)? {
        Restored::Kept(name) => format!("what was there before is kept as {name}"),
        Restored::Unreadable(folder) => format!(
            "the file that could not be read lies in {}. Restart pramen where it is running",
            folder.display()
        ),
        Restored::Nothing => "there was no project file any more".to_owned(),
    };
    Ok(format!("the project is as in {copy} again; {was}\n"))
}

fn erase(engine: &mut Engine, id: Id, keep_mentions: bool) -> Result<String> {
    let erased = engine.erase(id, keep_mentions)?;
    let media = Media::of_project(engine.dir());
    for (hash, extension) in &erased.files {
        media.remove(hash, extension)?;
    }
    let gone = join(&erased.ids);
    let mut text = match erased.unfinished {
        None => format!(
            "erased {gone} from the project, its history and its backups; copies elsewhere are untouched\n"
        ),
        Some(why) => format!(
            "erased {gone} from the project and its history. Unused parts of its file or its backups may still hold the content, because: {why}. Opening the project again finishes this\n"
        ),
    };
    if !erased.cut.is_empty() {
        writeln!(
            text,
            "these changes cannot be undone any more or lost their reason: {}",
            join(&erased.cut)
        )?;
    }
    if erased.suggestions > 0 {
        writeln!(text, "{} suggestions went with it", erased.suggestions)?;
    }
    if !erased.mentioned_in.is_empty() {
        writeln!(
            text,
            "still named in the text of {}",
            join(&erased.mentioned_in)
        )?;
    }
    if id.kind == Kind::Person {
        writeln!(
            text,
            "older changes lost what had the full name in it, but may hold other forms of it, such as declined ones"
        )?;
    }
    Ok(text)
}

fn join<T: ToString>(items: impl IntoIterator<Item = T>) -> String {
    let items: Vec<String> = items.into_iter().map(|item| item.to_string()).collect();
    items.join(" ")
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?)
}

/// The text of a file, or of standard input for `-`.
fn read(file: &Path) -> Result<String> {
    if file.as_os_str() == "-" {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text)?;
        return Ok(text);
    }
    std::fs::read_to_string(file).with_context(|| file.display().to_string())
}

fn read_ops(file: &Path) -> Result<Vec<Op>> {
    serde_json::from_str(&read(file)?)
        .context("the operations are not valid; `pramen guide` shows the format")
}
