---
name: genealogy
description: Research, record and publish a family tree with pramen. Use for genealogy, ancestors, family history, parish registers, civil records, censuses, passenger lists, reading old handwriting, GEDCOM files, or when a folder contains `pramen.db`.
---

# Genealogy with pramen

pramen keeps what records say apart from what is concluded from them, and remembers where somebody already looked. Keep research there rather than in notes of your own: it is still there when your context is not.

1. `pramen --version`. If it is missing, ask the user to install it as https://github.com/starvy/pramen#install says (Linux only so far); do not install it unasked.
2. Find the project: a folder with `pramen.db`. If there is none, ask where it should be, then `pramen init --title "Novák family"` there. A tree from another program comes in with `pramen import tree.ged --dry-run` first.
3. `pramen guide` once: the rules of research and the format of changes. Follow it.
4. `pramen brief` at the start of every session: where lines end, open questions, what changed.

Then work in this loop:

- Take one open question and `pramen reserve Q1` it. `pramen show` its people and sources, so that nothing is searched twice.
- Get images with `pramen fetch`. It is slow on purpose; if an archive refuses, stop and tell the user.
- Look with `pramen view … -o page.jpg` and open the picture. Many pages on one sheet to find the place, one entry enlarged to read it.
- Store each finding as one `pramen apply` with a reason: the record as written, the claims with their certainty, and a lookup for what was searched, above all when nothing was there.
- `pramen check` before you finish, and leave the next step in the question.

Starting from nothing, ask the user for names, years and villages of their grandparents and for papers at home. One certain birth or marriage with a place is enough to begin.

The user follows along in the browser with `pramen serve`. If MCP is preferred, `claude mcp add pramen -- pramen mcp` in the project folder offers the same operations.

With helpers in parallel, give each its own question and its own name: `pramen --actor reader-2 …`.

Never publish a website or send a letter without the user's word. `pramen site new` says who and what would be shown; read that to them first.
