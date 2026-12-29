# 10. One HTTP API, and nobody in without a token

Accepted, 2026-12-29

## Context

Programs, scripts and agents on other machines need a way in besides the command line and MCP on standard input. The web UI already spoke HTTP, but trusted whoever reached the port: another user of the same computer, or an agent that found it, would have been taken for the owner, whose edits no agent may touch.

## Decision

There is one API, `/api/v1`, used by the browser and by programs, and described by `openapi.json`. It calls the same use cases as MCP and the command line. All changes go through `POST /changes`, so there is no second way to write next to batches. `/mcp` speaks MCP over HTTP.

Every request belongs to a `Session`: who acts, what they see, and a scope of `read`, `suggest` or `write`. The engine checks it, not the interface.

- **Programs** send a token as `Authorization: Bearer`. The owner makes it with `pramen token add`; it has 256 random bits, is shown once and stored as a hash. Whatever a token is called, its changes are those of an agent.
- **The owner's browser** signs in with the link that `pramen serve` prints and keeps a cookie (`HttpOnly`, `SameSite=Strict`). An agent that starts the server does not get the link. Writes with a cookie need a header that no other website can send.

The server listens on the loopback interface only.

## Consequences

- Within `/api/v1` fields and endpoints are added, never changed or removed.
- Restoring a backup brings back tokens that were revoked since; look at `pramen token list` afterwards.
- Cookies do not know ports: another web server on this computer that the owner opens as `localhost` receives the cookie too. The name of the cookie has the port in it, so that two projects do not sign each other out.
- An agent that runs as the owner's own user can still read the project file. Tokens protect against others, not against that.
- Listening on a network needs TLS, limits on failed attempts and accounts. That comes with hosting.
