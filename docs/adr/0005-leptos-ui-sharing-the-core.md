# 5. The web UI is Leptos in the browser and shares the core

Accepted, 2026-12-28

## Context

The UI needs the same understanding of dates, names, certainty and family relations as the engine. A UI in another language would need a second implementation. The project is meant to be Rust throughout.

## Decision

`pramen-web` is a client-side Leptos application built by trunk. It loads the project as JSON, computes with `pramen-core` compiled to WebAssembly, and reloads on server events. The release binary contains the built files. Leptos 0.8 is used, as 0.9 is not released yet.

## Consequences

- One definition of "about 1768" and of a contradiction. No list of endpoints for every view.
- Local and hosted versions use the same UI and API.
- The Rust UI ecosystem is small: deep zoom, maps and tree layout are ours to write or to bind from JavaScript.
- Builds are slower, and a second toolchain target and trunk are needed.
- The first load transfers the whole project. That suits a family, not a national database.
- There is no server rendering. The public family site will be a separate static export.
