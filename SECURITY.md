# Security

A family's research is private, and much of it is about people who are alive. Please report problems privately: on GitHub, **Security → Report a vulnerability**. Do not open an issue, and do not send real family data; an invented case is enough. Fixes are made for the newest release only.

## What pramen promises

- `pramen serve` listens on 127.0.0.1 only. It refuses requests for other hosts, from other websites, and from programs without a token. A browser on the same computer is taken for the owner; where others have accounts too, `pramen serve --key` asks for a key. Making it reachable from elsewhere, for example through a proxy, is not supported yet.
- pramen contacts a server only when somebody asks for a download: scans with `pramen fetch`, or the land under the map with `pramen map` or its button in the app. It does not look for updates, collect statistics or call AI models.
- Agents are recorded as agents, and only suggest changes to what a person wrote.
- What a website or a GEDCOM export leaves out about the living and the hidden is not in it anywhere.
- `pramen erase` removes a person from the project, its history and its backups.

A way around any of these is a vulnerability. So is a file, picture or text that makes pramen run code, read outside the project, or act in the browser of whoever opens it.

## What it does not promise

- Protection from programs that run under your own account. They can read the project folder as you can.
- That an agent with access to a shell admits to being one. The separation is there to keep the record honest, not to hold a hostile program.
- That names nobody wrote out, as in "his grandson in Prague", are noticed before a website is published.
