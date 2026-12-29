# 4. Agents write directly; people review afterwards

Accepted, 2026-12-28

## Context

Agents may work for hours while nobody watches. Approving every change first would stop them. Letting them write without a trace would make mistakes permanent, and mistakes happen: two people of one name get merged, a guess is marked certain.

## Decision

Changes take effect at once. Each change set stores its author (human or agent, with a name), time and reason. Those by agents count as unreviewed until a person confirms them. Any change set can be undone by a new one.

What a person wrote or corrected is different: the store remembers those fields, and an agent's change to them waits as a suggestion until a person accepts or declines it. The rest of the batch is applied. Adding to a list takes nothing away and needs no approval, unless it lets more people see something. Nor can an agent undo what a person wrote, accepted or reviewed, or review a change itself.

## Consequences

- Research never waits, and other agents can build on results immediately.
- A wrong change can be built upon before anybody looks. Undo then refuses, because later changes depend on it, and somebody has to sort it out.
- Review only helps if it is quick, so the inbox is a core part of the UI.
- On a local machine the author is what the caller says it is: a record, not a security boundary. Hosting must take it from the login.
- Imports count as neither: a person started them, but did not judge every value, so agents may correct them.
- Agents that run the CLI are recognised by their environment variables or `--agent`. This prevents accidents, not intent.
