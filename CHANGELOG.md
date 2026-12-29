# Changelog

What changes for people who use pramen. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org). Before 1.0.0, a new minor version may change commands and the HTTP API; project files of released versions are always upgraded, after a backup.

## [Unreleased]

### Added

- Follow a fact to its source: a light runs up the family's line to the person, the page of the old book rises where it stops, and the view goes down to the entry, with what it says beside it. A click or a key skips it, and whoever asked their computer for less movement gets to the entry at once.
- A poster of the family, to print or to save as a picture: every ancestor adds to a stream, and the lines of the grandparents run side by side into one person. For everybody it leaves out the names of the living and what the family keeps for itself; there is one for the family with all of them.
- Look over the shoulder of agents: beside the tree is the page each of them has open, with the light on the part it reads. A click opens it, and it can be put away.
- A choice for each record and picture in the app: whether a website shows nothing of it, only the text, or text and picture. If something keeps it from the website all the same, that is said there.
- A website says of a fact whose proof stays in the family that the family keeps the record of it, and nothing else about it.

### Changed

- The tree shows exact dates of birth and death; a switch beside the zoom goes back to years.
- Pictures are kept by the browser and only drawn again when they changed, which makes the gallery and records faster.
- The close look at a page has the paper colours of the rest of the app.
- `pramen serve` opens in the browser at its plain address. The link with a key is there for shared computers, with `pramen serve --key`.
- Whatever was read from a document that is limited with `visible_to` is left out of a website together with the document. Before, only its picture was.
- Photographs and documents that a person adds in the browser start limited to the `family`.

## [0.1.0] - 2026-12-29

The first release.

### Added

- Projects of people, sources, records, claims with their certainty, places, questions, searches, stories and letters, in a folder with one file and its images.
- Every change with author and reason, undo, daily backups with `restore`, and `erase` for what has to disappear for good.
- An MCP server and a command line with the same operations. Agents only suggest changes to what a person wrote.
- A browser app: a tree with faces, people, stories in chapters with cut-outs of the records, a gallery, the sources with everything read from them, a close look at every page, questions, editing behind a switch, and a history in which anything can be taken back.
- A map that plays through time: who lived where, and how the family moved. `pramen map` downloads hills, rivers and towns of the region once; a family scattered over countries gets a sheet for each region. The website has the map too, without anything about those who may be alive.
- The browser app in English and Czech, by the language of the browser or as chosen in its menu. `pramen language de` puts all texts into the project to be translated into another one, and says what a translation lacks.
- An HTTP API and MCP over HTTP, for programs with a token.
- Search in any spelling of a name and in all texts, in the browser too, and checks for contradictions.
- Polite downloads of scans, page numbers turned into scans, views of a single entry, and many scans, or the same parts of them, on one sheet.
- Several agents at once: each reserves its question or its scans, has a name of its own in the history even on a shared connection, and is told when it adds something that is there already.
- A skill for genealogical research, for Claude Code as a plugin and for other agents with `npx skills add starvy/pramen`, and an invented family in `examples/novak` to try everything with.
- Help with old handwriting: scans reserved for one reader at a time, second readings that do not know the first, and examples of similar words from the same book.
- Import and export of GEDCOM 5.5.1, 7.0 and GEDZIP, with a list of what does not fit.
- `pramen site`: a static website of the family that names nobody who may be alive, and says which texts to read before publishing. With `--images` it shows the cut-out entries of all old records, also together in a gallery.
- Installation with one line, a Debian package, and an archive for other Linuxes, with man pages and completions for bash, zsh and fish.
