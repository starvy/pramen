# GEDCOM

`pramen import FILE` reads GEDCOM 5.5.1 and 7.0 (`.ged`) and GEDZIP (`.gdz`); `pramen export --gedcom FILE` writes them. The two models differ, so both commands list what did not fit: what was left out, what now says something else, and what survives only as text. Unknown tags with content become lines of the nearest note.

## Import

A file is somebody else's conclusion. It arrives as one change set of the kind `import`, which can be undone, and agents may correct what it brought.

| GEDCOM | pramen |
|---|---|
| Fact without a citation | Claim citing one record that stands for the file, a secondary source |
| `SOUR` citation | Record of that source; equal citations are one record |
| Citation of a person or name as a whole | The person is named in the record |
| Citation of a family | Record of the couple and its children, where they have none of their own |
| `QUAY` | 0 and 1 make a claim `possible`, everything else is `probable`, nothing is `certain`. A source is `original` only if some citation of it has 3 |
| `FAMC` with `PEDI`, `_FREL`, `_MREL`, `ADOP` | One `parent` claim per parent, with its parentage |
| `FAMC.STAT` | `challenged` is `possible`, `disproven` is `refuted` |
| `BIRT` or `CHR` with `FAMC` | Its citations support the parents too |
| `MARR`, `DIV`; other events of a couple | `marriage`, `divorce`; `partner` with a value |
| Couple without an event or common child | `partner` |
| More `NAME`s | A variant, or a `name` claim if it has a type, note or citation |
| `PLAC` | Nested places, each once, also those already in the project |
| `ASSO` | Event such as `godfather: [Petr Dvořák](P7)`; a step-parent is a `parent` claim |
| `ALIA` pointing to a person | Question whether they are the same |
| `RESN` confidential or privacy, `SSN`, `IDNO` | Visible to the owner only |
| `OBJE` | File, if it is a picture or document in the folder of the `.ged` or in the archive |

Dates in other calendars, dual years, `CAL`, `EST` and open periods are converted, and the original text stays in the note (`date_text` of a record). Julian days before 15 October 1582 stay as they are; later ones become Gregorian. What is not understood is kept as text and never guessed.

The bytes decide about the encoding before the header does. "ANSI" is Windows-1250 or 1252 depending on the letters, which is a guess and reported as one; `--encoding` overrides it.

## Export

An export contains what a published website would ([ADR 9](adr/0009-what-the-public-sees.md)): whoever may be living is left out, or called `Living` where the tree needs them, and pictures need the owner's permission. JPEG photographs in an archive are drawn anew, so that they do not tell where they were taken. With `--everything` it contains all there is.

| pramen | GEDCOM |
|---|---|
| Record | Citation wherever it is used, with text, date, link and the unidentified people in it |
| Certainty | `possible` lowers `QUAY` to 1 and begins the note; `probable` cannot be told from `certain` |
| Refuted claims, questions, searches, letters | Left out and listed |
| Records behind a link to parents | On the birth or baptism if they are the same, otherwise a `BIRT` that only names the family |
| Step-parent | `ASSO`, because 5.5.1 has no other place |
| Dates before 15 October 1582 | Marked as Julian |
| Story about people | Note of each |
| Pages and scans, regions, other names of places, rights of access to records | Left out and listed |

Gramps 6.0 reads such a 5.5.1 file and writes it again without losing people, families, dates, places, citations or pictures. It keeps `STAT challenged` only as a remark, so a parent who was only possible comes back as probable.

## Files from strangers

The depth of the tree is at most 100. Text has at most 512 MB, the files of an archive together at most 50 times its size and 100 MB, and shared notes and citations are not copied beyond a multiple of the size of the file. Paths never lead out of the folder, to hidden files or to anything but pictures and documents.
