# 3. All writes are atomic batches of operations

Accepted, 2026-12-28

## Context

One register entry leads to a record, several people and a dozen claims that refer to each other. With one call per object, an agent needs many round trips, and an interruption leaves half a family behind.

## Decision

The only way to change a project is a list of create, update and delete operations with a reason. It is applied completely or not at all. Inside a batch, `$names` stand for ids that do not exist yet. An update names only the fields it changes, can append to lists, and can demand a revision.

## Consequences

- One call stores everything learned from one entry. History, review and undo share the same unit.
- Dry runs and imports need no extra code.
- One mistake refuses a large batch. Error messages therefore name the operation and the fix.
- MCP clients see one general tool instead of a typed form per entity, so its description has to teach the format and must be tested against the code.
- Without a revision, the last writer of a field wins. The history shows it, but nobody is warned.
