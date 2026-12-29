# 8. Files are upgraded on opening, after a backup

Accepted, 2026-12-29

## Context

A family tree outlives many versions of the program. Old files must open, and an upgrade must not cost anybody their research.

## Decision

The file carries a format number. Upgrades are numbered steps in `pramen-store`, forward only, run in one transaction after a checked copy of the file was made. A released step is never edited. A step changes bodies in the history and in suggestions as well as current ones, otherwise older changes could not be undone. The number is checked on every read and write, so a program that kept running while another one upgraded the file stops.

A copy is also made before the first change of a day. The last seven are kept, in `backups` inside the project.

A new optional field with a default needs no step.

## Consequences

- Going back to an older version means restoring the copy: `pramen restore`, with the older version. It works without opening the project, so it also helps when the file is damaged. What it replaces becomes a copy itself.
- Every release that changes the format leaves a small invented project behind as a test.
- Backups in the same folder protect against mistakes, not against a lost disk.
