# Releasing

One version covers everything: `version` in the workspace manifest. Nothing goes to crates.io.

1. **Keep the project format readable.** If `VERSION` in `crates/pramen-store/src/upgrade.rs` is one that no release had yet, its files are now in the hands of people. Make a small invented project with the program about to be released, commit the `pramen.db` as `crates/pramen-store/tests/formats/<VERSION>.db` (`git add --force`, because databases are ignored), and add it to a test that opens a copy of every file there and reads it. From then on, neither the fixture nor its upgrade step is changed. See [ADR 8](adr/0008-upgrades-and-backups.md).
2. Set the version in `Cargo.toml` and run `cargo check`, so that `Cargo.lock` follows.
3. In `CHANGELOG.md`, rename `Unreleased` to `[0.2.0] - 2027-01-31` and put an empty `Unreleased` above. `scripts/release-notes.sh v0.2.0` prints what the release will say.
4. Run `scripts/check.sh`, commit as `chore: release 0.2.0`, and merge to `main`.
5. Tag that commit and push the tag: `git tag -a v0.2.0 -m "pramen 0.2.0" && git push origin v0.2.0`.
6. The release workflow checks tag, version and changelog, runs CI, builds and tries the packages for amd64 and arm64, and attaches them with their checksums to a **draft**. Install one, open a real project (a copy), and publish the draft by hand.

If something is wrong, delete the draft and the tag, and start again. Once published, a version is never replaced; release the next one.

## Packages

`scripts/package.sh` builds the package and the archive for the computer it runs on, into `target/package`. It needs `trunk`, Python and `dpkg-dev`. The packages run where glibc is at least as new as where they were built. That is Ubuntu 22.04 (glibc 2.35), which covers Debian 12 and everything newer. When GitHub retires that runner, build in a container of the oldest Debian worth supporting. A static binary with musl would run anywhere, but nothing is tested that way.

Whoever has the GitHub command line can check where a file of a public release comes from: `gh attestation verify FILE --repo starvy/pramen`.
