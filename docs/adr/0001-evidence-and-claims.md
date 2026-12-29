# 1. Records and claims are separate, and family links are claims

Accepted, 2026-12-28

## Context

Most genealogy programs store facts on a person and attach sources to them. The hard part is rarely the fact but whether a record concerns *this* Karel Novák. With one set of sources for a whole family, a guess about one child is invisible.

## Decision

A record holds what a source says. A claim holds one conclusion about a person and cites records. Parent, partner and marriage links are claims like any other, each with its own certainty and reasoning. Refuted claims are kept. A claim needs a record or a written reason; a certain one needs a record.

## Consequences

- "How do we know?" has an answer for every statement, down to a single link in a line of descent.
- Contradicting claims can stand side by side until one is refuted.
- Entering data takes more steps: a baptism is one record and several claims. Batches make this bearable for agents; the UI will need a form that does the same for people.
- There is no family object. Families are derived from links, and a childless couple needs a `partner` claim.
- GEDCOM hangs citations on facts and families, so an export loses some of the reasoning.
