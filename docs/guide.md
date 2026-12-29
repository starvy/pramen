# Using pramen

What the [README](../README.md) leaves out. `pramen help` lists every command, and `pramen guide` prints what agents get to read.

## Changes in a shell

Agents and people use the same operations. Changes are batches that succeed or fail as a whole:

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

## Several agents at once

Start as many as there are open questions. Each reserves a question or some scans, so that nobody does the same twice; the history names each of them, also when they share one connection; and nobody overwrites what another changed in the meantime if they send its revision along. The instructions they get from pramen say how.

```sh
pramen reserve Q4                     # this question is yours for an hour
pramen reserve S1 40-60               # five scans that nobody else is reading
pramen reserve                        # an entry that deserves a second, independent reading
```

## Programs and agents without a shell

`pramen serve` has an HTTP API, described by `/api/v1/openapi.json`, and MCP under `/mcp`. Both need a token:

```sh
pramen token add "My script" --scope suggest   # or read, write
```

## Website

Publish the result as a website that names nobody who may be alive:

```sh
pramen site new ../novak-web          # says first whom and what it leaves out; needs Node to build
pramen site update ../novak-web       # new data and pictures, your changes to the design stay
```

`pramen --project DIR …` works from anywhere; `pramen help` lists every command.

## Languages

The browser app speaks English and Czech and starts in the language of the browser. For any other language, run `pramen language de`: it puts one file with all texts into the folder `languages` of the project. You or an agent translate it, and the app offers it in its menu. What is not translated yet stays English. The website has its texts in its [template](../crates/pramen-site/templates/default/README.md).

## From source

It needs Rust (the version in `rust-toolchain.toml` installs itself) and, for the web UI, [trunk](https://trunkrs.dev) 0.22:

```sh
scripts/build.sh                      # one binary with the web UI inside: target/release/pramen
```

pramen never contacts a server by itself, so it does not tell you about new versions. Installing one over the old is enough: project files are upgraded when they are opened, after a backup.
