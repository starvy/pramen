<div align="center">

<img src="docs/logo.svg" alt="" width="88" />

# pramen

**The family tree your AI agent can research, and you can trust.**

[Install](#install) · [Quick start](#quick-start) · [Guide](docs/guide.md) · [Design](docs/design.md) · [Roadmap](docs/roadmap.md)

[![CI](https://github.com/starvy/pramen/actions/workflows/ci.yml/badge.svg)](https://github.com/starvy/pramen/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/starvy/pramen?label=release&color=2a5f8f)](https://github.com/starvy/pramen/releases)
[![Licence](https://img.shields.io/badge/licence-Apache--2.0-8c3a68)](LICENSE)

<a href="https://github.com/starvy/pramen/releases/latest"><img src="docs/demo.webp" alt="An invented family in pramen: the tree with portraits, a person with the record of a baptism, the map as one branch crosses the ocean, and an agent adding two ancestors while you watch" width="900" /></a>

</div>

Ask an agent about your great-grandfather and you get a story. Ask where it comes from, and it is gone with the context window. pramen gives the agent a place to work: what each record says, what follows from it and how surely, and where somebody already looked in vain. You watch the tree grow in your browser, and can check or take back every step.

*Pramen* is Czech for both a historical source and a spring of water.

- **Every fact leads to its record.** Down to the lines on the scan, with the transcription beside them.
- **Doubt is visible.** Certain, probable, possible, refuted, each with the reasoning. Same name is not same person.
- **Nothing is searched twice.** Failed searches are kept too, so the next agent starts where the last one stopped.
- **Many agents at once.** They reserve questions and pages, and the history says who did what and why.
- **You have the last word.** Agents only suggest changes to what a person wrote. Anything can be undone.
- **Yours.** One folder on your computer. No account, no cloud, no API key: pramen never calls a model, your agent uses it.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/starvy/pramen/main/install.sh | sh
```

For Linux on x86-64 and ARM, into `~/.local`, after checking the checksum. Or take the `.deb` from the [releases](https://github.com/starvy/pramen/releases) (Debian 12, Ubuntu 22.04 and newer), or [build it](docs/guide.md#from-source). macOS is next on the [roadmap](docs/roadmap.md).

## Quick start

**With Claude Code**, add the plugin and tell it what you know:

```
/plugin install pramen --marketplace starvy/pramen
> My grandfather Josef was born about 1920 in Kunov, his father was a miller. Start my family tree here.
```

**With Codex, Cursor and other agents that read skills**, add the same skill in the folder of your research and ask the same:

```sh
npx skills add starvy/pramen
```

**With anything that speaks MCP**, the server is `pramen mcp`, started in the folder of a project (`pramen init --title "Novák family"` makes one).

**Watch and edit** in your browser:

```sh
pramen serve
```

You already have a tree? `pramen import tree.ged` reads GEDCOM, which Gramps, Ancestry, MyHeritage and most others can write, and says what does not fit.

<details>
<summary>Try it with a family that never lived</summary>

```sh
git clone https://github.com/starvy/pramen && cd pramen
python3 examples/novak/make.py /tmp/novak     # needs Pillow; draws its own old registers and portraits
pramen -C /tmp/novak map                      # hills, rivers and towns for the map, once
pramen -C /tmp/novak serve
```

</details>

## What is in it

| | |
|---|---|
| **Tree, map, stories, gallery, sources** | In the browser, in English and Czech, and in [any language](docs/guide.md#languages) you or an agent translate one file into. |
| **Old handwriting** | Many pages on one sheet, single entries enlarged, similar words from the same book, and second readings that do not know the first. |
| **Archives** | Polite downloads, page numbers turned into scans, letters to archives and their answers. |
| **Website** | `pramen site` makes a static site of the family. It names nobody who may be alive, and tells you what to check first. |
| **Exchange** | GEDCOM 5.5.1 and 7.0 in and out, an HTTP API, everything as JSON. |

![The family on the map in 1932, after one branch crossed the ocean](docs/map.jpg)

## For AI agents

If somebody asks you to research a family, read [`skills/genealogy/SKILL.md`](skills/genealogy/SKILL.md) and then run `pramen guide`. If you work on this repository, read [`AGENTS.md`](AGENTS.md).

## Status

Young. Projects of every released version stay readable; commands and the HTTP API may still change before 1.0. It runs on one computer; [hosting for a whole family](docs/roadmap.md) comes later. Everything shown here is an invented family.

Help is welcome, above all from people who research their own family with it: [what was confusing](https://github.com/starvy/pramen/issues) is worth as much as code. See [CONTRIBUTING.md](CONTRIBUTING.md), and [SECURITY.md](SECURITY.md) for problems with privacy or security.

[Apache-2.0](LICENSE). Parts of `pramen-archive` are ported from an MIT project, see its [NOTICE](crates/pramen-archive/NOTICE).
