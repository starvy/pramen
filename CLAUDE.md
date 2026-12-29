# Working on pramen

Evidence-first genealogy engine for AI agents. Read [docs/design.md](docs/design.md) before changing the model and [docs/adr](docs/adr) before reversing a decision.

## Commands

```sh
scripts/check.sh                 # everything CI checks; run before committing
cargo test -p pramen-core        # one crate
cargo run -- --project DIR brief # the CLI from source
cd crates/pramen-web && trunk serve   # web UI with reload
scripts/build.sh                 # release binary with the UI embedded
scripts/package.sh               # .deb and archive in target/package, see docs/releasing.md
```

`default-members` leaves out `pramen-web`, because it targets wasm32. Plain `cargo` commands do not check it; `scripts/check.sh` does.

## Boundaries

```
core <- store <- engine <- mcp, server, site <- cli
core <- web          media, archive, gedcom: used by the interfaces, never the other way round
```

- **core** is pure: no files, database, network, clock or randomness. It must compile to wasm32.
- **store** is the only crate with SQL. **engine** is the only way to a store: MCP, CLI and server contain no rules of their own. If two interfaces need the same logic, it belongs in the engine.
- All reads go through `Engine::project`, which knows who is asking (ADR 7). Never hand out media by path.
- What the public may see is decided in core (ADR 9). `pramen-site` writes down what it gets and filters nothing. A change to its data needs the README of the template and `src/types.ts`; one that old templates cannot read needs a new `FORMAT`.
- All writes are batches of `Op`s. Do not add a second write path, not even for an import.
- **No model calls**, no API keys, no prompts to a provider, in any crate. Agents call pramen.
- Archives are public institutions. Network code goes through the rate limiter, stops at the first refusal and never works around a block.

## Conventions

- An error message is read by an agent that has to fix its call. Say what was wrong, with the value, and what is accepted. See `IdError` and `DateError`.
- Text output costs tokens. Compact lines, id first, no decoration, no repeated labels, nothing the reader did not ask for. Say how to get more when something is cut.
- Refuse what can never be right (`Entity::problem`, `check_references`). Report what is only unlikely (`check`). Historical records are full of the unlikely.
- Certainty is the researcher's judgement of a claim; quality is a property of a source. Keep them apart.
- Changing an entity field: bodies are stored as JSON, so old ones must still load. Give new fields a default; anything else needs a step in `pramen-store/src/upgrade.rs`, see ADR 8.
- Clippy pedantic is on and warnings fail CI. `unwrap` only in tests; `expect` with the reason it cannot fail.
- Test behaviour through public functions. Every fixed bug gets a test.
- Every text of the browser app is in `crates/pramen-web/locales`, in both languages, never in the code. A test compares the files. Avoid sentences that need a name in another case.
- What users notice goes into `CHANGELOG.md` under `Unreleased`.
- Comments explain why. Documents stay short; update them in the commit that makes them wrong.

## Private data

Never commit project data: databases, scans, exports, names, places or records of real families. Tests and examples use invented families (Novák of Lhota). The same goes for commit messages and issues.
