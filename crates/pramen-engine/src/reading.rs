//! Help for reading old handwriting: who reads what, a second look that does not know the first, and what is
//! known about the names in a book.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    ops::RangeInclusive,
};

use pramen_core::{
    Id, Kind, Op, Project,
    model::{Certainty, Quality, Record, Status},
    name::fold,
    reading::{Difference, compare},
};
use pramen_store::Reservation;
use serde::Serialize;
use serde_json::json;

use crate::{Act, Engine, EngineError, Look, Result, Scope, render};

/// Scans handed out at once. More would only keep others waiting.
const MOST_SCANS: usize = 20;
const MOST_ENTRIES: usize = 5;
const NAMES_SHOWN: usize = 24;
const SIMILAR_SHOWN: usize = 12;
const PLACES_SHOWN: usize = 3;

/// Scans of a source that are the caller's to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reserved {
    pub scans: Vec<u32>,
    /// What others are reading in that part, and who.
    pub busy: Vec<Busy>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Busy {
    pub scan: u32,
    pub by: String,
}

/// A word that was read elsewhere in a source without doubt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hint {
    pub word: String,
    /// How many records have it.
    pub records: usize,
    pub places: Vec<Example>,
}

/// A record in which a word can be seen, and the scan where it begins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Example {
    pub record: Id,
    pub scan: u32,
}

impl Engine {
    /// Gives the caller up to `count` scans that nobody else is reading. They come back when a lookup says
    /// that they were read, or after an hour.
    pub fn reserve(
        &mut self,
        source: Id,
        among: RangeInclusive<u32>,
        count: usize,
    ) -> Result<Reserved> {
        self.may(Scope::Suggest)?;
        match self.project()?.source(source) {
            Some(_) => {}
            None if source.kind == Kind::Source => return Err(EngineError::Missing(source)),
            None => return Err(EngineError::NotSource(source)),
        }
        let by = self.session.actor.name.clone();
        let reserved = self.store.write(|writer| {
            let busy: Vec<Busy> = writer
                .reservations()?
                .into_iter()
                .filter(|r| r.about == source && among.contains(&r.scan))
                .map(|r| Busy {
                    scan: r.scan,
                    by: r.by,
                })
                .collect();
            let taken: BTreeSet<u32> = busy.iter().map(|b| b.scan).collect();
            let scans: Vec<u32> = among
                .filter(|scan| *scan > 0 && !taken.contains(scan))
                .take(count.clamp(1, MOST_SCANS))
                .collect();
            for scan in &scans {
                writer.reserve(&Reservation {
                    about: source,
                    scan: *scan,
                    by: by.clone(),
                })?;
            }
            Ok::<_, EngineError>(Reserved { scans, busy })
        })?;
        let ends = reserved
            .scans
            .first()
            .copied()
            .zip(reserved.scans.last().copied());
        let look = Look {
            scans: ends,
            regions: &[],
        };
        self.note(Act::Reading, &[source], look);
        Ok(reserved)
    }

    pub fn reserve_text(
        &mut self,
        source: Id,
        among: RangeInclusive<u32>,
        count: usize,
    ) -> Result<String> {
        let (first, last) = (*among.start(), *among.end());
        let reserved = self.reserve(source, among, count)?;
        let shown = |scans: &mut dyn Iterator<Item = u32>| {
            render::ranges(&render::merge(scans.map(|scan| [scan, scan])))
        };
        let mut out = if reserved.scans.is_empty() {
            format!("all scans {first}-{last} of {source} are being read\n")
        } else {
            let scans = shown(&mut reserved.scans.iter().copied());
            format!(
                "yours for an hour: {source} scans {scans}. Store a lookup when you have read them\n"
            )
        };
        let mut readers: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
        for Busy { scan, by } in &reserved.busy {
            readers.entry(by).or_default().push(*scan);
        }
        for (by, scans) in readers {
            let _ = writeln!(out, "{by} reads {}", shown(&mut scans.into_iter()));
        }
        // Reading for one name is not reading for another, so these are not left out.
        let mine: BTreeSet<u32> = reserved.scans.into_iter().collect();
        for (id, lookup) in self.project()?.lookups() {
            let read = |[a, b]: &[u32; 2]| mine.range(*a..=(*b).max(*a)).next().is_some();
            if lookup.source == Some(source) && lookup.scans.iter().any(read) {
                let scans = render::ranges(&lookup.scans);
                let outcome = lookup.outcome.as_str();
                let _ = writeln!(
                    out,
                    "read before: {scans} for {} · {outcome} ({id})",
                    lookup.sought
                );
            }
        }
        Ok(out)
    }

    /// Makes an open question the caller's for an hour, or longer if asked again. Tells who has it if that is
    /// somebody else.
    pub fn reserve_question(&mut self, question: Id) -> Result<Option<Busy>> {
        self.may(Scope::Suggest)?;
        match self.project()?.question(question) {
            Some(q) if q.status == Status::Open => {}
            Some(_) => return Err(EngineError::NotOpen(question)),
            None if question.kind == Kind::Question => return Err(EngineError::Missing(question)),
            None => return Err(EngineError::NotQuestion(question)),
        }
        let by = self.session.actor.name.clone();
        let taken = self.store.write(|writer| {
            let holds = |r: &Reservation| r.about == question && r.by != by;
            if let Some(other) = writer.reservations()?.into_iter().find(holds) {
                return Ok::<_, EngineError>(Some(Busy {
                    scan: 0,
                    by: other.by,
                }));
            }
            writer.reserve(&Reservation {
                about: question,
                scan: 0,
                by: by.clone(),
            })?;
            Ok(None)
        })?;
        if taken.is_none() {
            self.note(Act::Reading, &[question], Look::default());
        }
        Ok(taken)
    }

    pub fn reserve_question_text(&mut self, question: Id) -> Result<String> {
        Ok(match self.reserve_question(question)? {
            Some(Busy { by, .. }) => {
                format!("{by} works on {question}. Take another open question, see `brief`\n")
            }
            None => format!(
                "{question} is yours for an hour, as `{}`. Reserve it again to keep it longer; it is free again once its status is no longer open\n",
                self.session.actor.name
            ),
        })
    }

    /// Entries that deserve a second reading: originals before the work of others, and those first on which
    /// most depends. They are the caller's for an hour.
    pub fn reserve_entries(&mut self, count: usize) -> Result<Vec<Id>> {
        self.may(Scope::Suggest)?;
        let mut waiting: Vec<(bool, Reverse<usize>, Id)> = {
            let project = self.project()?;
            let waits = |(id, record): (Id, &Record)| {
                let open = !record.transcription.trim().is_empty()
                    && record.readings.is_empty()
                    && !record.parts.is_empty();
                let copied = project
                    .source(record.source)
                    .is_some_and(|s| s.quality != Quality::Original);
                open.then(|| (copied, Reverse(weight(&project, id, record)), id))
            };
            project.records().filter_map(waits).collect()
        };
        waiting.sort_unstable();
        let by = self.session.actor.name.clone();
        let entries = self.store.write(|writer| {
            let taken: BTreeSet<Id> = writer
                .reservations()?
                .into_iter()
                .map(|r| r.about)
                .collect();
            let free = waiting.iter().map(|(_, _, id)| *id);
            let entries: Vec<Id> = free
                .filter(|id| !taken.contains(id))
                .take(count.clamp(1, MOST_ENTRIES))
                .collect();
            for about in &entries {
                writer.reserve(&Reservation {
                    about: *about,
                    scan: 0,
                    by: by.clone(),
                })?;
            }
            Ok::<_, EngineError>(entries)
        })?;
        self.note(Act::Reading, &entries, Look::default());
        Ok(entries)
    }

    /// Says nothing of what was read there, not even the title.
    pub fn reserve_entries_text(&mut self, count: usize) -> Result<String> {
        let entries = self.reserve_entries(count)?;
        if entries.is_empty() {
            return Ok("no entry waits for a second reading\n".to_owned());
        }
        let mut out = "Read these from the picture only: `view` the record, do not `show` or `find` it, then hand in every word with `compare`. A note of your own goes in brackets, `[Father]`; what stands outside the picture, such as the year above, is not needed.\n".to_owned();
        let project = self.project()?;
        for id in entries {
            let Some(record) = project.record(id) else {
                continue;
            };
            let kind = json!(record.kind);
            let source = render::line(&project, record.source);
            let _ = writeln!(
                out,
                "{id} · {} · {source} · {}",
                kind.as_str().unwrap_or_default(),
                record.language
            );
        }
        Ok(out)
    }

    /// Stores a second reading of an entry and tells where it differs from the first, and under which number
    /// it waits if the caller may only suggest.
    pub fn compare(&mut self, record: Id, text: &str) -> Result<(Vec<Difference>, Option<u32>)> {
        let first = match self.project()?.record(record) {
            Some(r) if r.transcription.trim().is_empty() => {
                return Err(EngineError::NothingToCompare(record));
            }
            Some(r) => r.transcription.clone(),
            None => return Err(EngineError::Missing(record)),
        };
        let differences = compare(&first, text);
        let by = self.session.actor.name.clone();
        let reading = json!({"by": by, "text": text.trim(), "settled": differences.is_empty()});
        let op = json!({"op": "update", "id": record, "add": {"readings": [reading]}});
        let op: Op = serde_json::from_value(op).expect("an operation");
        let applied = self.apply(&[op], &format!("Second reading of {record}"), false)?;
        self.store.write(|w| w.release(record, [0, 0]))?;
        Ok((differences, applied.suggested.map(|(number, _)| number)))
    }

    pub fn compare_text(&mut self, record: Id, text: &str) -> Result<String> {
        let (differences, waiting) = self.compare(record, text)?;
        let mut out = String::new();
        if let Some(number) = waiting {
            let _ = writeln!(
                out,
                "your reading waits for a person as suggestion {number}"
            );
        }
        if differences.is_empty() {
            let _ = writeln!(out, "both readings of {record} agree");
            return Ok(out);
        }
        let _ = writeln!(out, "the readings of {record} differ (first / yours):");
        for difference in &differences {
            let _ = writeln!(out, "  {difference}");
        }
        let _ = writeln!(
            out,
            "Look at just these words again, enlarged, with `hints` for the hand. Then `show` {record}, correct `transcription` where yours is right, and set `readings` with \"settled\":true. If it stays open, say so in `doubts`."
        );
        Ok(out)
    }

    /// Words that were read in a source without doubt, to help with one that is hard to read: those similar
    /// to `like`, the word as far as it can be read, or without it the names. The places nearest to `scan`
    /// come first, because the hand is most likely the same there.
    pub fn hints(&mut self, source: Id, scan: Option<u32>, like: &str) -> Result<Vec<Hint>> {
        let project = self.project()?;
        if project.source(source).is_none() {
            return Err(EngineError::Missing(source));
        }
        let wanted = fold(like.trim());
        let mut found: Vec<(usize, Hint)> = words_of(&project, source)
            .into_iter()
            .filter_map(|(folded, known)| {
                let distance = if wanted.is_empty() {
                    known.is_name.then_some(0)?
                } else {
                    similarity(&wanted, &folded)?
                };
                let mut places: Vec<Example> = known
                    .seen
                    .iter()
                    .filter_map(|(record, at)| {
                        Some(Example {
                            record: *record,
                            scan: (*at)?,
                        })
                    })
                    .collect();
                places.sort_by_key(|p| (scan.unwrap_or(0).abs_diff(p.scan), p.record));
                places.truncate(PLACES_SHOWN);
                let hint = Hint {
                    word: known.word,
                    records: known.seen.len(),
                    places,
                };
                Some((distance, hint))
            })
            .collect();
        found.sort_by(|(a, x), (b, y)| {
            (a, Reverse(x.records), &x.word).cmp(&(b, Reverse(y.records), &y.word))
        });
        found.truncate(if wanted.is_empty() {
            NAMES_SHOWN
        } else {
            SIMILAR_SHOWN
        });
        Ok(found.into_iter().map(|(_, hint)| hint).collect())
    }

    pub fn hints_text(&mut self, source: Id, scan: Option<u32>, like: &str) -> Result<String> {
        let hints = self.hints(source, scan, like)?;
        let counted = |hint: &Hint| format!("{} {}×", hint.word, hint.records);
        let mut out = String::new();
        if hints.is_empty() {
            let _ = writeln!(out, "nothing similar was read in {source} so far");
        } else if like.trim().is_empty() {
            let names: Vec<String> = hints.iter().map(counted).collect();
            let _ = writeln!(out, "names in {source}: {}", names.join(", "));
        } else {
            for hint in &hints {
                let places = hint.places.iter();
                let places: Vec<String> = places
                    .map(|p| format!("{} scan {}", p.record, p.scan))
                    .collect();
                let _ = writeln!(out, "{} · {}", counted(hint), places.join(", "));
            }
        }
        out.push_str("This helps to compare letters with `view`. It is no evidence: what is written may be somebody new.\n");
        Ok(out)
    }
}

/// How much depends on a record: links between people count most, and what is doubted or uncertain more.
fn weight(project: &Project, id: Id, record: &Record) -> usize {
    let claims = project.referrers(id).filter_map(|from| project.claim(from));
    let claims: usize = claims
        .filter(|claim| claim.certainty != Certainty::Refuted)
        .map(|claim| if claim.kind.is_link() { 3 } else { 1 })
        .sum();
    let doubted = !record.doubts.is_empty() || record.transcription.contains("(?)");
    claims * if doubted { 2 } else { 1 }
}

struct Known {
    /// The spelling met first.
    word: String,
    /// Belongs to the name of a person.
    is_name: bool,
    /// Records with it and the scan where each begins.
    seen: BTreeMap<Id, Option<u32>>,
}

/// Words that were read in a source without doubt.
fn words_of(project: &Project, source: Id) -> BTreeMap<String, Known> {
    let mut words: BTreeMap<String, Known> = BTreeMap::new();
    for (id, record) in project.records().filter(|(_, r)| r.source == source) {
        let scan = record.parts.iter().find_map(|part| part.scan);
        // Two readers disagree about these, so they cannot help with others.
        let open: BTreeSet<String> = record
            .unsettled()
            .iter()
            .flat_map(|d| d.first.split_whitespace().map(fold))
            .collect();
        let mut add = |text: &str, is_name: bool| {
            // `Nowak (?)` and `Now[ak]` are guesses, and a guess must not confirm the next one.
            let mut pieces = text.split_whitespace().peekable();
            while let Some(piece) = pieces.next() {
                let doubted = piece.contains(['?', '[', ']'])
                    || pieces.peek().is_some_and(|next| next.starts_with("(?"));
                let word = piece.trim_matches(|c: char| !c.is_alphanumeric());
                let doubted = doubted || open.contains(&fold(word));
                if doubted || word.chars().count() < 3 || !word.chars().all(char::is_alphabetic) {
                    continue;
                }
                let known = words.entry(fold(word)).or_insert_with(|| Known {
                    word: word.to_owned(),
                    is_name: false,
                    seen: BTreeMap::new(),
                });
                known.is_name |= is_name;
                known.seen.insert(id, scan);
            }
        };
        add(&record.transcription, false);
        for person in &record.people {
            add(&person.name, true);
        }
    }
    words
}

/// Letters that have to be changed, added or left out, if they are few enough for a misreading.
fn similarity(a: &str, b: &str) -> Option<usize> {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let most = (a.len() / 3).max(1);
    if a.len().abs_diff(b.len()) > most {
        return None;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let changed = corner + usize::from(x != y);
            corner = row[j + 1];
            row[j + 1] = changed.min(corner + 1).min(row[j] + 1);
        }
    }
    Some(row[b.len()]).filter(|distance| *distance <= most)
}
