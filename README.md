# pramen

An evidence-first genealogy engine for people who research together with AI agents.

*Pramen* is Czech for both a historical source and a spring of water. Every statement in the tree flows from a record, carries its own certainty, and can be traced back.

- **Agents plug into it.** Any agent that speaks MCP, or can run a command, works with the project through the same few operations. pramen never calls a model itself and needs no API key.
- **Evidence and conclusions are separate.** Records say what was written. Claims say what we conclude from them, including who was whose parent.
- **Nothing is lost.** Every change has an author and a reason, and can be undone. Searches that found nothing are kept too.
- **People have the last word.** Agents write freely, but only suggest changes to what a person wrote or corrected.
- **Local first.** A project is a folder with one SQLite file, its images and automatic backups.

![The ancestors of an invented family in the browser, with one person and the record of his baptism open beside the tree](docs/tree.png)

![The same family on the map in 1935, after one branch crossed the ocean](docs/map.jpg)

To look around in this family yourself: `python3 examples/novak/make.py /tmp/novak`, then `pramen -C /tmp/novak serve`. It needs Pillow, draws its own old registers, and nobody in it ever lived. `pramen -C /tmp/novak map` adds the land to its map.

## Install

On Debian 12, Ubuntu 22.04 and newer, download the `.deb` from the [releases](https://github.com/starvy/pramen/releases):

```sh
sudo apt install ./pramen_*_amd64.deb
```

On other Linuxes with glibc 2.35 or newer, unpack the archive, for example into your home:

```sh
tar -xzf pramen-*-x86_64-linux.tar.gz -C ~/.local --strip-components=1
```

pramen never contacts a server by itself, so it does not tell you about new versions. `pramen --version` says which one you have; watch the releases on GitHub to hear of the next. Installing it over the old one is enough: project files are upgraded when they are opened, after a backup.

From source, it needs Rust (the version in `rust-toolchain.toml` installs itself) and, for the web UI, [trunk](https://trunkrs.dev) 0.22:

```sh
scripts/build.sh                      # one binary with the web UI inside: target/release/pramen
```

## Quick start

```sh
mkdir novak && cd novak
pramen init --title "Novák family"
pramen serve                          # prints a link that opens the project in your browser
```

Give an agent access, from inside the project folder:

```sh
claude mcp add pramen -- pramen mcp
```

In Claude Code, a plugin adds a skill that knows when to use pramen and how to start a project. Install pramen first, the plugin does not bring it along:

```
/plugin install pramen --marketplace starvy/pramen
```

Several agents can research side by side, under one that hands out the work or each on its own. They reserve a question or some scans so that nobody does the same twice, every change says which of them made it, and nobody overwrites what another changed in the meantime if they send its revision along. The instructions they get from pramen say how.

Programs use the HTTP API of `pramen serve`, described by `/api/v1/openapi.json`, and agents without a shell the same server's `/mcp`. Both need a token:

```sh
pramen token add "My script" --scope suggest   # or read, write
```

The same operations work in a shell. Changes are batches that succeed or fail as a whole:

```sh
pramen apply --reason "Baptism of Karel" - <<'JSON'
[
  {"op": "create", "kind": "source", "ref": "$book", "data": {"title": "Births, Lhota 1730-1760", "call_number": "12-3"}},
  {"op": "create", "kind": "record", "ref": "$entry", "data": {"source": "$book", "kind": "birth", "title": "Baptism of Karel Novák", "parts": [{"scan": 41, "region": "0,0.3,1,0.1"}]}},
  {"op": "create", "kind": "person", "ref": "$karel", "data": {"name": "Karel Novák", "sex": "male"}},
  {"op": "create", "kind": "place", "ref": "$lhota", "data": {"name": "Lhota", "kind": "village"}},
  {"op": "create", "kind": "claim", "data": {"person": "$karel", "kind": "birth", "date": "1740-03-01", "place": "$lhota", "certainty": "certain", "records": ["$entry"]}}
]
JSON
pramen find nowak        # finds Novák: spelling does not matter
pramen show P1
pramen brief             # where the research stands
pramen fetch S1 41 https://images.example.org/12-3/41.jpg   # politely, and none twice
pramen view S1 40-55 -o pages.jpg                         # leaf through a volume on one sheet
pramen view S1 40-43,47 --region 0.1,0,0.25,1 --region 0.58,0,0.25,1 -o names.jpg   # names, left and right
pramen view R1 -o entry.jpg                                # just the entry, not the page
pramen add portrait.jpg --title "Karel in 1790"
pramen import tree.ged --dry-run                           # what another program knows, and what would not fit
pramen export --gedcom tree.gdz                            # for other programs, without the living
```

Take something back:

```sh
pramen history                        # who changed what, and why
pramen undo 12                        # one change set; later ones stay
pramen restore                        # copies of the last days, to go back to as a whole
```

Publish the result as a website that names nobody who may be alive:

```sh
pramen site new ../novak-web          # says first whom and what it leaves out; needs Node to build
pramen site update ../novak-web       # new data and pictures, your changes to the design stay
```

`pramen --project DIR …` works from anywhere; `pramen help` lists every command.

## Languages

The browser app speaks English and Czech and starts in the language of the browser. For any other language, run `pramen language de`: it puts one file with all texts into the folder `languages` of the project. You or an agent translate it, and the app offers it in its menu. What is not translated yet stays English. The website has its texts in its [template](crates/pramen-site/templates/default/README.md).

## Crates

| Crate | Does |
|---|---|
| `pramen-core` | Model, dates, names, page-to-scan calibration, changes, checks. No I/O; also runs in the browser. |
| `pramen-store` | SQLite file, change log, upgrades, backups. The only place with SQL. |
| `pramen-engine` | Use cases shared by all interfaces. |
| `pramen-media` | Files and scans on disk, and views of them. |
| `pramen-archive` | Polite downloads from online archives. |
| `pramen-map` | The land under the places: hills, rivers and towns, downloaded once. |
| `pramen-gedcom` | GEDCOM 5.5.1 and 7.0, in and out, with a list of [what does not fit](docs/gedcom.md). |
| `pramen-mcp` | MCP server for agents. |
| `pramen-server` | Local web server: HTTP API, MCP over HTTP, media, UI. |
| `pramen-site` | Static website: data for the public, pictures, and the [template](crates/pramen-site/templates/default/README.md). |
| `pramen-cli` | The `pramen` command. |
| `pramen-web` | Web UI, compiled to WebAssembly. |

## Status

Young, but in use. Projects of every released version stay readable, commands and the HTTP API may still change before 1.0. It runs on Linux and on one computer; hosting for a whole family comes later. See the [design](docs/design.md), the [roadmap](docs/roadmap.md), the [decisions](docs/adr) and the [changes](CHANGELOG.md). To help, read [CONTRIBUTING.md](CONTRIBUTING.md); for security problems, [SECURITY.md](SECURITY.md).

## Licence

[Apache-2.0](LICENSE). Parts of `pramen-archive` are ported from an MIT project, see its [NOTICE](crates/pramen-archive/NOTICE).
