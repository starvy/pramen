# Contributing

Thank you for helping. For anything larger than a fix, open an issue first, so that nobody works in vain.

- **Read** [CLAUDE.md](CLAUDE.md). Its boundaries between crates and its conventions hold for people as well as agents. Decisions are in [docs/adr](docs/adr); to reverse one, write a new one.
- **Never use real families.** No names, records, scans, databases or GEDCOM files of anybody, in code, tests, issues or commits. Use the Nováks of Lhota, who do not exist. If a bug only shows with your data, make up a small case that shows it too.
- **Run** `scripts/check.sh` before you commit. It does what CI does and lists what it had to skip.
- **Test** through public functions. A fixed bug gets a test.
- **Commit** in small steps that each compile, with [Conventional Commits](https://www.conventionalcommits.org) such as `fix(core): read dates before 1000`. Add a line to `Unreleased` in [CHANGELOG.md](CHANGELOG.md) if people who use pramen will notice.
- **Say so** if an agent wrote it, with a `Co-Authored-By` line. You answer for it all the same.

Contributions are under the [Apache-2.0](LICENSE) licence of the project. Report security problems [privately](SECURITY.md).
