# 10. One HTTP API, with tokens for programs

Accepted, 2026-12-29

## Context

Programs, scripts and agents on other machines need a way in besides the command line and MCP on standard input. The web UI already spoke HTTP, but trusted whoever reached the port: another user of the same computer, or an agent that found it, would have been taken for the owner, whose edits no agent may touch.

## Decision

There is one API, `/api/v1`, used by the browser and by programs, and described by `openapi.json`. It calls the same use cases as MCP and the command line. All changes go through `POST /changes`, so there is no second way to write next to batches. `/mcp` speaks MCP over HTTP.

Every request belongs to a `Session`: who acts, what they see, and a scope of `read`, `suggest` or `write`. The engine checks it, not the interface.

- **Programs** send a token as `Authorization: Bearer`. The owner makes it with `pramen token add`; it has 256 random bits, is shown once and stored as a hash. Whatever a token is called, its changes are those of an agent.
- **The owner's browser** gets a cookie (`HttpOnly`, `SameSite=Strict`) when it opens the start page. Only a visit counts: not a picture or script that another website asks for, not a request for another host, and not one that a proxy passed on. Writes with a cookie need a header that no other website can send.
- **`pramen serve --key`** is for a computer that others use too: a browser then signs in with the link it prints. An agent that starts it does not get the link.

The key was the rule at first. It guarded against other accounts and programs on the same computer, which few people have reason to fear, and everybody paid for it at every new browser.

The server listens on the loopback interface only.

## Consequences

- Within `/api/v1` fields and endpoints are added, never changed or removed.
- Restoring a backup brings back tokens that were revoked since; look at `pramen token list` afterwards.
- Cookies do not know ports: another web server on this computer that the owner opens as `localhost` receives the cookie too. The name of the cookie has the port in it, so that two projects do not sign each other out.
- Without `--key`, any account on this computer can open the project. A proxy that hides that it is one, such as nginx with its default settings, would let in whoever reaches it.
- An agent that runs as the owner's own user can still read the project file, and could pass for a browser. Tokens protect against others, not against that.
- Listening on a network needs TLS, limits on failed attempts and accounts. That comes with hosting.
