# 9. The public is a viewer, and the living are private

Accepted, 2026-12-29

## Context

A published website cannot be taken back. It must not name people who are alive, and a family project is full of them: in claims, in records of the dead, in captions, in remarks. Photographs and scans may also belong to somebody else.

## Decision

`Viewer::Public` reads through the same door as everybody else (ADR 7). There is one switch: the reserved group `public` in `visible_to`. It means that everybody may see the entity, and only a person can set it; an agent's attempt waits as a suggestion.

Without it, the public gets everything except:

- **Whoever may be alive**: no death or burial that is at least probable, and not born 110 years ago or more, judged by their own dates or those of their family. `living` on the person overrules this. They are left out with everything that depends on them or names them. Where visible people descend from them, a person without a name or anything else takes their place, so that the tree holds together. Links to parents stay, without certainty or reasoning.
- **What is limited to groups.** Nothing takes its place, not even a gap in the tree.
- **Files and letters**, which have to be allowed one by one, and searches that belong to no question. Scans count as part of a record: the text of a record is shown, a picture of the entry only if the record itself is `public`.

Nothing overrides a hidden person. A `public` photograph with somebody living on it stays hidden until they are `public` too.

Names of hidden people are looked for in all texts, also declined and married ones. A remark that names one is left out; anything else that does is hidden. If a dead relative has the same name, a text counts as theirs when it is linked to them or is too old to concern the living.

## Consequences

- One rule for people, photographs and scans, and no list of permissions beside the data.
- It hides too much rather than too little. An obituary that names the grandchildren is left out, and so is a story that cites it. `Project::hidden_from` says what is hidden and why, so that the owner can act.
- Allowing the images of a whole register means setting `public` on each of its records, in one batch.
- Free text remains the limit: "his grandson in Prague" is not noticed, nor is a first name alone. The owner has to read what is published.
