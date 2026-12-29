# Design

## What it is for

AI agents are good at the slow part of genealogy: leafing through registers, reading old hands, following a family from village to village. What they lack is a place to keep it. These are the problems pramen is built around.

| Problem | Answer |
|---|---|
| An agent forgets everything between sessions, and a summary in prose loses details. | `brief` restores the state of the research in one call: where lines end, open questions, recent changes. |
| Images are expensive, and the same page is opened again and again. | *Lookups* say which scans were read. `view` shows only the region needed, at the size needed. A record knows its place on the scan. |
| Page numbers and scan numbers differ in every volume. | Pages seen once are *anchors* of a source. `locate` computes the scan of any other page and how far off it may be. |
| Searches that found nothing are forgotten, and "not there" looks like "not looked at". | A lookup records what was sought, on which scans, and the outcome. |
| A guess in a line of descent looks as solid as the rest. | Family links are claims with records, certainty and reasoning of their own. |
| Agents work for hours unwatched and make mistakes. | Every change has an author and a reason and can be undone. What a person wrote, an agent can only suggest to change. |
| Several agents and people work at once. | Atomic batches, a write lock, and revisions per entity. Questions and scans are reserved, agents that share a connection give their own names, and `apply` says when something new has the name of something older. |

## Model

```
Source ──< Record >── cited by ──< Claim >── about ── Person (and another Person)
   │          └──< people it names ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ┘
   ├──< Lookup ── Question (for, against, next) ──< Request
   └──< places covered ── Place                     Story ── cites everything
```

| Entity | Id | Is |
|---|---|---|
| Person | `P12` | A name to attach claims to, and hardly anything else. |
| Source | `S3` | A volume, website or witness, with its quality: original, secondary or oral. |
| Record | `R7` | One entry in a source: where it can be seen, the text as written, whom it names, doubts. |
| Claim | `C40` | One conclusion: birth, residence, parent, … with certainty, records and reasoning. |
| Lookup | `L2` | One search, whatever its outcome. |
| Question | `Q5` | An open problem: what speaks for and against, where to look next, the answer. |
| Place | `G4` | A village, parish or country, in one spelling, with older names and a point on the map. |
| File | `F8` | A photograph or document, with who is on it. |
| Story | `T1` | Text for readers that cites what it rests on. |
| Request | `A6` | A letter to an archive, and what came of it. |

Ids are short because they are read and written in prompts. They are never reused, so together with the random id of the project they are unique everywhere.

Two scales are kept apart. **Quality** says how close a source is to the event. **Certainty** (certain, probable, possible, refuted) is the researcher's judgement of one claim. A clear original can still be about the wrong person of the same name.

Dates keep their form: `1812-10-19`, `about 1768`, `before 1650`, `1567/1840`; a feast day or another calendar stays beside them as written. Names are matched by a key that survives spelling reforms, so Nowak finds Nováková. Matching only suggests candidates and never decides identity.

Whatever does not fit is an `event` claim with free text. A kind of its own is only worth it if pramen computes something with it.

## Changing a project

1. An agent or a person submits a batch of operations with a reason. New entities may refer to each other by `$names`.
2. The engine applies it inside one transaction. A broken reference, a claim without evidence or an ancestor circle refuses the whole batch. A dry run stops here.
3. Operations of an agent that would replace what a person wrote are set aside as a suggestion.
4. The rest is written with the state before and after, and the author.
5. The answer has the new ids and the findings that this change caused, for example a mother who died before the birth.

Undo is a new change that restores the state before, and it is refused if somebody has changed the same entity since. The one exception to "nothing is lost" is `erase`, for a person who asks to be removed. It also cuts whatever has their full name in it from history, suggestions and backups, and refuses while a text in the project still names them in any form. Declined names stay in history, because they are as often those of relatives.

## Reading a project

Everything is read through `Engine::project`, on behalf of a viewer. What the viewer may not see is not hidden later in each interface; it does not exist in the project they get. See [ADR 7](adr/0007-one-door-for-reading.md).

The public is such a viewer: `pramen site` writes a website of a project, and whoever may be alive is not in it. See [ADR 9](adr/0009-what-the-public-sees.md).

MCP, CLI and HTTP are thin layers over `pramen-engine`. Agents get text made for reading, not JSON. The browser loads the whole project and computes with the same `pramen-core`, compiled to WebAssembly. It listens for changes, so research can be watched as it happens.

The local server listens on 127.0.0.1 only and lets in programs with a token and browsers on this computer, on request only with a key, see [ADR 10](adr/0010-tokens-and-one-http-api.md). It also checks the `Host` header, and for writes a header and an origin that no other website can have, because any website could otherwise use that browser to send requests to it.

A person edits a copy that may be minutes old, while agents go on. So an edit from the browser names the revision of everything it changes (`Engine::edit`), and is refused with who changed it since. The form keeps what was typed and asks.

People like to see that an agent is at work, and on what. The engine leaves one small file per agent in the folder `working` of the project whenever the agent has read or written something. It holds ids and which part of which scan the agent looked at, never what was searched for, belongs neither to the history nor to backups, and counts for two minutes. Without a fresh file, nothing is shown.

## Reading old handwriting

Reading is where most mistakes are made, and pramen cannot read. It can keep readers from repeating work and from believing each other:

- **Reserving.** An agent asks for scans of a source and gets some that nobody else is reading. They are free again once a lookup covers them, or after an hour, so a reader who disappears blocks nothing.
- **Second reading.** An agent gets an entry on which much depends, but not what was read there before. It hands in its own text, and only the words that differ have to be looked at again. Until somebody settles them, `check` lists them.
- **Hints.** For a hard word: similar words that were read without doubt in the same book, and the scans where they can be compared letter by letter. Hints never fill anything in, and doubtful readings give none, because a guess must not confirm the next one.

See [ADR 11](adr/0011-second-readings-are-blind.md).

## Text from outside

Transcriptions, web pages and files may contain sentences that look like instructions to an agent. The guide tells agents that such text is material. That is not a guarantee, so the damage is limited by what an agent can do at all: it cannot erase, accept its own suggestions, overwrite what a person wrote, or leave the project folder, and the rest can be undone.

## Hosting later

A project is a folder, so a tenant is a folder. Self-hosting is the same binary behind a login. Central hosting adds accounts, a database that says who may open which project, and media in S3-compatible storage behind `pramen-media`. The actor and viewer then come from the login, never from the request. The model, the engine and the change format stay the same.

## Crates

| Crate | Does |
|---|---|
| `pramen-core` | Model, dates, names, page-to-scan calibration, changes, checks. No I/O; also runs in the browser. |
| `pramen-store` | SQLite file, change log, upgrades, backups. The only place with SQL. |
| `pramen-engine` | Use cases shared by all interfaces. |
| `pramen-media` | Files and scans on disk, and views of them. |
| `pramen-archive` | Polite downloads from online archives. |
| `pramen-map` | The land under the places: hills, rivers and towns, downloaded once. |
| `pramen-gedcom` | GEDCOM 5.5.1 and 7.0, in and out, with a list of [what does not fit](gedcom.md). |
| `pramen-mcp` | MCP server for agents. |
| `pramen-server` | Local web server: HTTP API, MCP over HTTP, media, UI. |
| `pramen-site` | Static website: data for the public, pictures, and the [template](../crates/pramen-site/templates/default/README.md). |
| `pramen-cli` | The `pramen` command. |
| `pramen-web` | Web UI, compiled to WebAssembly. |
