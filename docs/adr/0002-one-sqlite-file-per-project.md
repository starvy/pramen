# 2. One SQLite file per project, entities as JSON, every change logged

Accepted, 2026-12-28

## Context

Needed: atomic changes from several agents at once, full history, zero setup on a laptop, and hosting later. Text files in git are easy to read, but have no transactions, and agents edit them by replacing strings. Postgres needs a server before the first ancestor is entered.

## Decision

A project is a folder with one SQLite file (WAL) and its media. Each entity is one row: id, revision and a JSON body checked by the Rust types. A change log keeps the body before and after. The project is kept in memory with an index of who refers to whom, and read again only when another program changed the file.

## Consequences

- One write path and one undo for all entities. A new optional field needs no migration.
- Backup, sharing and hosting are operations on a folder.
- The database does not enforce references. Only `pramen-core` does, so editing the file by hand can break it.
- SQL over JSON is clumsy, and searching across projects would need a separate index.
- Loading everything stops being comfortable somewhere in the tens of thousands of people. Then the store needs indexes, behind the same interface.
- Git cannot show differences of the file. `pramen export` writes stable JSON for that.
