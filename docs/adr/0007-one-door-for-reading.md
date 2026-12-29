# 7. One door for reading

Accepted, 2026-12-29

## Context

One person will host a project while relatives see only parts of it. If every list, search, story and export checks permissions itself, one of them will forget. Adding the checks after the interfaces exist would mean touching all of them.

## Decision

Everything is read through `Engine::project` on behalf of a `Viewer`. A viewer who may not see something gets a project in which it does not exist, together with what depends on it: claims about a hidden person, photographs of them, stories that cite them. Entities carry `visible_to`, a list of groups; without it they are open to everybody with access. Media is reached through entities, never by path. An agent has the rights of the person it works for. Only the owner writes.

Until there is hosting, the owner is the only viewer in practice.

## Consequences

- Search, counts, checks and exports are right without knowing about permissions.
- Filtering costs a pass over the project per read. Hosting should keep the result per group.
- Free text is the limit. Text with the full name of a hidden person is hidden too, but a description of them is not noticed.
- Gaps in the numbering show that something exists.
