# 11. Second readings are blind, and are kept

Accepted, 2026-12-29

## Context

Old handwriting is read wrongly more often than anything else goes wrong, and a wrong surname sends the research to the wrong family. Asking a second reader to check the first does not help much: whoever has seen `Nowak` sees `Nowak`.

## Decision

A second reader gets the id of an entry, its kind, source and language, and nothing of what was read there. Their text goes into `readings` of the record, and the engine compares it with the transcription word by word, without case, accents and punctuation. Differences are findings until somebody looks again and marks the reading as settled.

Which entries come first is computed from what depends on them: links between people count most, and doubts double it.

Reservations of scans and entries are rows with an expiry, outside the history. They are a courtesy between readers, not a lock: nothing is refused because somebody else reserved it.

## Consequences

- The transcription stays the one text everything else uses. A reading never changes it by itself.
- Blindness rests on the reader. An agent that calls `show` first has seen the answer, and pramen only asks it not to.
- Two readers of the same kind can make the same mistake, so agreement is no proof and does not change the certainty of a claim.
- GEDCOM has no place for a second reading, and the export says so.
