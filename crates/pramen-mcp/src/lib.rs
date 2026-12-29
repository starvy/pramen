//! MCP server through which AI agents work with a project.
//!
//! Few tools with plain text answers: every tool description and every answer costs the agent context.
//! Mistakes come back as tool errors that say how to correct the call.

use std::sync::{Arc, Mutex, PoisonError};

use axum::http::request::Parts;
use base64::{Engine as _, prelude::BASE64_STANDARD};
use pramen_core::{Actor, ActorKind, Id, Kind, Op, Region};
use pramen_engine::{Act, Engine, EngineError, Look, Session, guide};
use pramen_media::{Image, Media, MediaError, ScanList, Scans, View, ViewOptions, sheet, view};
use rmcp::{
    RoleServer, ServerHandler, ServiceExt as _,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    service::RequestContext,
    tool, tool_handler, tool_router,
    transport::{
        StreamableHttpServerConfig, StreamableHttpService, stdio,
        streamable_http_server::session::never::NeverSessionManager,
    },
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};
use tokio::sync::Semaphore;

/// Pictures that are made at the same time; a large scan takes hundreds of megabytes for a moment.
static LOOKING: Semaphore = Semaphore::const_new(4);

const DEFAULT_HITS: usize = 20;
const DEFAULT_CHANGES: u32 = 10;

#[derive(Debug, Clone)]
pub struct PramenServer {
    engine: Arc<Mutex<Engine>>,
    /// Overrides the name the client gives itself in the history.
    name: Option<String>,
    /// Requests come over HTTP, each with the session of whoever sent it.
    remote: bool,
}

#[derive(Debug, thiserror::Error)]
#[error("MCP connection: {0}")]
pub struct ServeError(String);

/// Speaks MCP on stdin and stdout until the client hangs up.
pub async fn serve_stdio(engine: Engine, name: Option<String>) -> Result<(), ServeError> {
    let error = |e: &dyn std::fmt::Display| ServeError(e.to_string());
    let service = PramenServer::new(engine, name)
        .serve(stdio())
        .await
        .map_err(|e| error(&e))?;
    service.waiting().await.map_err(|e| error(&e))?;
    Ok(())
}

/// Speaks MCP over HTTP. Whoever mounts it has to authenticate the request and put the [`Session`] into its
/// extensions; without one every call is refused.
pub fn over_http(
    engine: Arc<Mutex<Engine>>,
) -> StreamableHttpService<PramenServer, NeverSessionManager> {
    // Every request stands for itself: the token says who it is, and there is nothing to remember.
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true);
    let server = PramenServer {
        engine,
        name: None,
        remote: true,
    };
    StreamableHttpService::new(move || Ok(server.clone()), Arc::default(), config)
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FindArgs {
    /// Words that must all match: names in any spelling, places, a year of life, words from a transcription.
    query: String,
    /// Only one kind: person, source, record, claim, lookup, question, place, file, story or request.
    #[serde(default)]
    kind: Option<String>,
    /// Default 20.
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ShowArgs {
    /// Such as `["P1", "R12"]`.
    ids: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct LocateArgs {
    /// Source id, such as S3.
    source: String,
    /// Page number `393`, side of a leaf `214r` / `214v`, or a mark such as the letter `W`.
    page: String,
    /// Section of the volume with its own numbering, as in its anchors.
    #[serde(default)]
    section: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ViewArgs {
    /// Source id whose scan to show, such as S3; needs `scan` or `scans`.
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    scan: Option<u32>,
    /// Several scans such as `40-43,47` on one sheet, each with its number, instead of `scan`.
    #[serde(default)]
    scans: Option<String>,
    /// Record id whose entry to show, instead of `source` and `scan`.
    #[serde(default)]
    record: Option<String>,
    /// Part of the page, or of the entry, as `x,y,w,h` in fractions of it, such as `0,0.5,1,0.25`.
    /// Of scans also several, with spaces between: `0.1,0,0.25,1 0.58,0,0.25,1`.
    #[serde(default)]
    region: Option<String>,
    /// Longest side in pixels, default 1500. Smaller is cheaper.
    #[serde(default)]
    max_side: Option<u32>,
    /// Grayscale with stretched contrast, for faded ink.
    #[serde(default)]
    enhance: bool,
    /// Draw coordinates, to choose the next `region`.
    #[serde(default)]
    grid: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReserveArgs {
    /// Source id, such as S3.
    #[serde(default)]
    source: Option<String>,
    /// First scan.
    #[serde(default)]
    from: Option<u32>,
    /// Last scan.
    #[serde(default)]
    to: Option<u32>,
    /// How many scans (default 5) or entries (default 1).
    #[serde(default)]
    count: Option<usize>,
    /// Open question to work on, such as Q4.
    #[serde(default)]
    question: Option<String>,
    /// Your own name if agents share this connection.
    #[serde(default)]
    worker: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CompareArgs {
    /// Record id, such as R12.
    record: String,
    /// Every word of the entry as you read it from the picture.
    transcription: String,
    /// Your own name if agents share this connection.
    #[serde(default)]
    worker: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct HintsArgs {
    /// Source id, such as S3.
    source: String,
    /// Scan you are reading; examples near it come first, because the hand is the same.
    #[serde(default)]
    scan: Option<u32>,
    /// A hard word as far as you can read it. Without it: the names in the book.
    #[serde(default)]
    like: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ApplyArgs {
    /// Why, in one sentence; shown in the history.
    reason: String,
    /// Operations as described above.
    ops: Vec<Map<String, Value>>,
    /// Check and report without storing.
    #[serde(default)]
    dry_run: bool,
    /// Your own name if agents share this connection.
    #[serde(default)]
    worker: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct HistoryArgs {
    /// Only changes of this entity.
    #[serde(default)]
    id: Option<String>,
    /// Default 10.
    #[serde(default)]
    limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UndoArgs {
    /// Number of the change set, such as 12 for #12.
    number: u32,
}

/// Characters in the name of an agent that shares a connection.
const LONGEST_WORKER: usize = 40;

type Answer<T = String> = Result<T, String>;

fn parse<T: std::str::FromStr<Err: std::fmt::Display>>(text: &str) -> Answer<T> {
    text.parse().map_err(|e: T::Err| e.to_string())
}

fn picture_of(view: &View, what: &str) -> [ContentBlock; 2] {
    let caption = format!("{what}{}", view.caption());
    let image = BASE64_STANDARD.encode(&view.jpeg);
    [
        ContentBlock::text(caption),
        ContentBlock::image(image, "image/jpeg"),
    ]
}

/// Many scans, or parts of them, on one sheet, and a word about those that are not here.
fn several(
    Scans { present, missing }: &Scans,
    regions: &[Region],
    options: &ViewOptions,
) -> Answer<CallToolResult> {
    let view = match (present.as_slice(), missing) {
        ([], Some(missing)) => return Err(missing.to_string()),
        ([(_, path)], _) if regions.len() < 2 => view(path, options),
        (scans, _) => sheet(scans, regions, options),
    };
    let mut content = picture_of(&view.map_err(|e| e.to_string())?, "").to_vec();
    content.extend(missing.as_ref().map(|m| ContentBlock::text(m.to_string())));
    Ok(CallToolResult::success(content))
}

fn parse_kind(text: &str) -> Answer<Kind> {
    Kind::ALL
        .into_iter()
        .find(|k| k.as_str() == text.trim_end_matches('s'))
        .ok_or_else(|| {
            let kinds = Kind::ALL.map(Kind::as_str).join(", ");
            format!("`{text}` is no kind; use one of {kinds}")
        })
}

#[tool_router]
impl PramenServer {
    pub fn new(engine: Engine, name: Option<String>) -> Self {
        Self {
            engine: Arc::new(Mutex::new(engine)),
            name,
            remote: false,
        }
    }

    /// Everything is done in the name of the agent that asks.
    async fn run<T: Send + 'static>(
        &self,
        context: &RequestContext<RoleServer>,
        work: impl FnOnce(&mut Engine) -> Result<T, EngineError> + Send + 'static,
    ) -> Answer<T> {
        self.run_as(None, context, work).await
    }

    /// [`Self::run`] for one of several agents that share a connection. Its name is added to that of the
    /// connection, which stays visible; what it may do is not changed by it.
    async fn run_as<T: Send + 'static>(
        &self,
        worker: Option<&str>,
        context: &RequestContext<RoleServer>,
        work: impl FnOnce(&mut Engine) -> Result<T, EngineError> + Send + 'static,
    ) -> Answer<T> {
        let mut session = self.session(context)?;
        if let Some(worker) = worker.map(str::trim).filter(|w| !w.is_empty()) {
            if worker.chars().count() > LONGEST_WORKER || worker.contains(char::is_control) {
                return Err(format!(
                    "`worker` is a short name of at most {LONGEST_WORKER} characters"
                ));
            }
            session.actor.name = format!("{}/{worker}", session.actor.name);
        }
        let engine = Arc::clone(&self.engine);
        tokio::task::spawn_blocking(move || {
            // The engine holds no state that a panic could leave half-changed: SQLite rolls back.
            let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
            engine.act_as(session);
            work(&mut engine)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
    }

    /// In whose name a call is carried out.
    fn session(&self, context: &RequestContext<RoleServer>) -> Answer<Session> {
        if self.remote {
            let parts = context.extensions.get::<Parts>();
            return parts
                .and_then(|parts| parts.extensions.get::<Session>())
                .cloned()
                .ok_or_else(|| "nobody is signed in".to_owned());
        }
        let name = self
            .name
            .clone()
            .or_else(|| context.client_info().map(|client| client.name))
            .unwrap_or_else(|| "agent".to_owned());
        Ok(Session::owner(Actor {
            kind: ActorKind::Agent,
            name,
        }))
    }

    #[tool(
        description = "State of the research on one screen: where lines end, open questions, recent changes. Call it first.",
        annotations(read_only_hint = true)
    )]
    async fn brief(&self, context: RequestContext<RoleServer>) -> Answer {
        self.run(&context, Engine::brief_text).await
    }

    #[tool(
        description = "Search the project. One line per hit.",
        annotations(read_only_hint = true)
    )]
    async fn find(
        &self,
        Parameters(args): Parameters<FindArgs>,
        context: RequestContext<RoleServer>,
    ) -> Answer {
        let kind = args.kind.as_deref().map(parse_kind).transpose()?;
        let limit = args.limit.unwrap_or(DEFAULT_HITS);
        self.run(&context, move |e| e.find_text(&args.query, kind, limit))
            .await
    }

    #[tool(
        description = "Everything about the given entities: a person's claims and relatives, a source's anchors, records and scans already read, a record's text.",
        annotations(read_only_hint = true)
    )]
    async fn show(
        &self,
        Parameters(args): Parameters<ShowArgs>,
        context: RequestContext<RoleServer>,
    ) -> Answer {
        let ids = args
            .ids
            .iter()
            .map(|id| parse(id))
            .collect::<Answer<Vec<Id>>>()?;
        self.run(&context, move |e| e.show_text(&ids)).await
    }

    #[tool(
        description = "Which scan of a source shows a page or mark, computed from the anchors of that source.",
        annotations(read_only_hint = true)
    )]
    async fn locate(
        &self,
        Parameters(args): Parameters<LocateArgs>,
        context: RequestContext<RoleServer>,
    ) -> Answer {
        let source = parse(&args.source)?;
        self.run(&context, move |e| {
            e.locate_text(source, &args.section, &args.page)
        })
        .await
    }

    #[tool(
        description = "Look at a downloaded scan or the entry of a record. For a full page start with grid=true and a small max_side, then zoom with `region`. To leaf through a volume, look at several `scans` on one sheet; a `region` then shows the same part of each, such as where the names stand, and two regions the left and the right page.",
        annotations(read_only_hint = true)
    )]
    async fn view(
        &self,
        Parameters(args): Parameters<ViewArgs>,
        context: RequestContext<RoleServer>,
    ) -> Answer<CallToolResult> {
        let regions = args.region.as_deref().unwrap_or_default();
        let regions: Vec<Region> = regions
            .split_whitespace()
            .map(parse)
            .collect::<Answer<_>>()?;
        let scans = match (&args.scans, args.scan) {
            (Some(_), Some(_)) => return Err("give either `scan` or `scans`".to_owned()),
            (Some(scans), None) => Some(parse::<ScanList>(scans)?),
            (None, scan) => scan.map(ScanList::from),
        };
        let mut options = ViewOptions {
            region: regions.first().copied(),
            enhance: args.enhance,
            grid: args.grid,
            ..ViewOptions::default()
        };
        if let Some(side) = args.max_side {
            options.max_side = side.min(6000);
        }
        let session = self.session(&context)?;
        let engine = Arc::clone(&self.engine);
        let turn = LOOKING.acquire().await.map_err(|e| e.to_string())?;
        tokio::task::spawn_blocking(move || {
            let _turn = turn;
            let error = |e: MediaError| e.to_string();
            let images = {
                let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
                engine.act_as(session);
                let media = Media::of_project(engine.dir());
                match (&args.record, &args.source, &scans) {
                    (Some(_), None, None) if regions.len() > 1 => {
                        return Err("several regions are for scans of a source".to_owned());
                    }
                    (Some(record), None, None) => {
                        let record = parse(record)?;
                        let project = engine.project().map_err(|e| e.to_string())?;
                        let images = media.images(&project, record).map_err(error)?;
                        let look = Look {
                            scans: None,
                            regions: &regions,
                        };
                        engine.note(Act::Reading, &[record], look);
                        images
                    }
                    (None, Some(source), Some(scans)) => {
                        let (source, scan) = (parse(source)?, scans.first());
                        let project = engine.project().map_err(|e| e.to_string())?;
                        project
                            .source(source)
                            .ok_or(MediaError::NoScan {
                                source_id: source,
                                scan,
                            })
                            .map_err(error)?;
                        let look = Look {
                            scans: Some((scan, scans.last())),
                            regions: &regions,
                        };
                        engine.note(Act::Reading, &[source], look);
                        if !scans.is_single() || regions.len() > 1 {
                            let scans = media.scans_in(source, scans).map_err(error)?;
                            drop(engine);
                            return several(&scans, &regions, &options);
                        }
                        vec![media.scan(source, scan).map(|path| Image {
                            path,
                            region: None,
                            scan: Some((source, scan)),
                        })]
                    }
                    _ => {
                        return Err(
                            "give either `record`, or `source` with `scan` or `scans`".to_owned()
                        );
                    }
                }
            };
            let mut content = Vec::new();
            let mut shown = false;
            for image in images {
                let picture = image.and_then(|image| {
                    let region = match (image.region, options.region) {
                        (Some(entry), Some(part)) => Some(entry.within(part)),
                        (entry, part) => entry.or(part),
                    };
                    let options = ViewOptions {
                        region,
                        ..options.clone()
                    };
                    Ok((view(&image.path, &options)?, image))
                });
                match picture {
                    Ok((view, image)) => {
                        shown = true;
                        content.extend(picture_of(&view, &image.to_string()));
                    }
                    Err(e) => content.push(ContentBlock::text(e.to_string())),
                }
            }
            if !shown {
                return Ok(CallToolResult::error(content));
            }
            Ok(CallToolResult::success(content))
        })
        .await
        .map_err(|e| e.to_string())?
    }

    #[tool(description = guide::APPLY, annotations(destructive_hint = false))]
    async fn apply(
        &self,
        Parameters(args): Parameters<ApplyArgs>,
        context: RequestContext<RoleServer>,
    ) -> Answer {
        let ops = args
            .ops
            .into_iter()
            .enumerate()
            .map(|(i, op)| {
                serde_json::from_value(Value::Object(op)).map_err(|e| format!("operation {i}: {e}"))
            })
            .collect::<Answer<Vec<Op>>>()?;
        self.run_as(args.worker.as_deref(), &context, move |engine| {
            let applied = engine.apply(&ops, &args.reason, args.dry_run)?;
            Ok(applied.text(args.dry_run))
        })
        .await
    }

    #[tool(
        description = "Get scans to read that no other agent is reading, for an hour. With `question`: that question. With neither: entries for a second reading by somebody who has not seen the first."
    )]
    async fn reserve(
        &self,
        Parameters(args): Parameters<ReserveArgs>,
        context: RequestContext<RoleServer>,
    ) -> Answer {
        let worker = args.worker.as_deref();
        if let Some(question) = args.question {
            if args.source.is_some() {
                return Err("reserve either scans of a `source` or a `question`".to_owned());
            }
            let question = parse(&question)?;
            return self
                .run_as(worker, &context, move |e| e.reserve_question_text(question))
                .await;
        }
        let Some(source) = args.source else {
            let count = args.count.unwrap_or(1);
            return self
                .run_as(worker, &context, move |e| e.reserve_entries_text(count))
                .await;
        };
        let source = parse(&source)?;
        let (Some(from), Some(to)) = (args.from, args.to) else {
            return Err("say which scans, with `from` and `to`".to_owned());
        };
        let count = args.count.unwrap_or(5);
        self.run_as(worker, &context, move |e| {
            e.reserve_text(source, from..=to, count)
        })
        .await
    }

    #[tool(description = "Hand in a second reading of a record. Returns the words that differ.")]
    async fn compare(
        &self,
        Parameters(args): Parameters<CompareArgs>,
        context: RequestContext<RoleServer>,
    ) -> Answer {
        let record = parse(&args.record)?;
        self.run_as(args.worker.as_deref(), &context, move |e| {
            e.compare_text(record, &args.transcription)
        })
        .await
    }

    #[tool(
        description = "For a word that is hard to read: names in the same book, or similar words and where to see them written clearly.",
        annotations(read_only_hint = true)
    )]
    async fn hints(
        &self,
        Parameters(args): Parameters<HintsArgs>,
        context: RequestContext<RoleServer>,
    ) -> Answer {
        let source = parse(&args.source)?;
        self.run(&context, move |e| {
            e.hints_text(source, args.scan, &args.like)
        })
        .await
    }

    #[tool(
        description = "Contradictions and weak spots: impossible ages, two birth dates, certainty without an original record.",
        annotations(read_only_hint = true)
    )]
    async fn check(&self, context: RequestContext<RoleServer>) -> Answer {
        self.run(&context, Engine::check_text).await
    }

    #[tool(
        description = "Who changed what and why, newest first. + created, ~ updated, - deleted.",
        annotations(read_only_hint = true)
    )]
    async fn history(
        &self,
        Parameters(args): Parameters<HistoryArgs>,
        context: RequestContext<RoleServer>,
    ) -> Answer {
        let id = args.id.as_deref().map(parse).transpose()?;
        let limit = args.limit.unwrap_or(DEFAULT_CHANGES);
        self.run(&context, move |e| e.history_text(id, limit)).await
    }

    #[tool(
        description = "Revert one change set by a new one. Refused if something was built on it."
    )]
    async fn undo(
        &self,
        Parameters(UndoArgs { number }): Parameters<UndoArgs>,
        context: RequestContext<RoleServer>,
    ) -> Answer {
        self.run(&context, move |engine| {
            let new = engine.undo(number)?;
            Ok(format!("undid #{number} as #{new}\n"))
        })
        .await
    }
}

#[tool_handler]
impl ServerHandler for PramenServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("pramen", env!("CARGO_PKG_VERSION")))
            .with_instructions(guide::INSTRUCTIONS)
    }
}
