//! What a project consists of.
//!
//! Evidence and conclusions are separate. A [`Source`] is a volume, website or witness; a [`Record`] is one
//! entry in it, as written, with the people it names. A [`Claim`] is what we conclude about a [`Person`] and cites records. Family
//! links are claims too, so each has its own certainty. A [`Lookup`] remembers where somebody looked, above
//! all when nothing was there, and a [`Question`] collects what speaks for and against an open problem. A
//! [`Request`] is a letter somebody has to answer. [`File`]s are pictures and documents, and a [`Story`] is
//! text that cites all of this.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::{
    HistoricalDate, Id, Kind, Region, cite,
    name::fold,
    paging::{Anchor, Location, Mark, PageLabel},
};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Person {
    /// Name to show, normalised to one spelling.
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub given: String,
    /// Empty when unknown, for example a wife recorded only by her given name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub surname: String,
    #[serde(skip_serializing_if = "Sex::is_unknown")]
    pub sex: Sex,
    /// Other spellings found in records. Another name, such as a married one, is a `name` claim.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Set where it is known; otherwise it is concluded from the dates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub living: Option<bool>,
    /// Groups that may see this besides the owner. Missing: everybody with access; empty: only the owner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible_to: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sex {
    Male,
    Female,
    #[default]
    Unknown,
}

impl Sex {
    // Serde passes references, so the signature is given.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    fn is_unknown(&self) -> bool {
        *self == Self::Unknown
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Source {
    pub title: String,
    pub quality: Quality,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub repository: String,
    /// Call number in the repository, such as `12-7`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub call_number: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// Places covered, for example the villages of a parish.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<Id>,
    /// What may be done with its images, such as "publication needs a permit".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rights: String,
    /// Years covered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<HistoricalDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scans: Option<u32>,
    /// Pages whose scan is known; the rest is computed from them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub anchors: Vec<Anchor>,
    /// Letters, dates or headings whose scan is known, for volumes without page numbers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// How close a source is to the event. A property of the source, not our opinion of a claim.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    /// Told by somebody, never written down at the time.
    Oral,
    /// Somebody else's work: a report, a transcription, another family tree.
    Secondary,
    /// Made at the time by somebody whose job it was, seen as original or scan.
    #[default]
    Original,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub source: Id,
    pub kind: RecordKind,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<HistoricalDate>,
    /// The date as written, if `date` had to be worked out: a feast day, another calendar.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date_text: String,
    /// Page as cited, free text: `fol. 214`, `p. 192-193`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub page: String,
    /// Where the entry can be seen; several if it runs over the edge of a scan.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
    /// Link to this very entry, if it has one of its own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// Language of the transcription, such as `la`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub language: String,
    /// Word for word in the original language; `(?)` marks doubt and `[…]` what cannot be read.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub transcription: String,
    /// What others read without having seen the transcription.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub readings: Vec<Reading>,
    /// Translations of the transcription by language.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub translations: BTreeMap<String, String>,
    /// What it says, in plain words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
    /// Everybody named in it, also godparents, witnesses and neighbours nobody has identified yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<Mention>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub doubts: String,
    /// Groups that may see this besides the owner. Missing: everybody with access; empty: only the owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_to: Option<Vec<String>>,
}

/// Part of a record: a region of a scan of its source, or of a file. The whole image if there is no region.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Part {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scan: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<Id>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<Region>,
}

/// The same entry read once more, independently.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Reading {
    /// Who read it.
    pub by: String,
    pub text: String,
    /// Somebody looked again where it differs, and the transcription says what they decided.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub settled: bool,
}

/// Somebody a record names.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mention {
    /// As written.
    pub name: String,
    /// What they are in the record: `godfather`, `witness`, `head of household`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub role: String,
    /// Who it is, once that is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person: Option<Id>,
    /// What else is said about them: age, trade, where they live.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    Birth,
    Marriage,
    Death,
    Census,
    Land,
    Military,
    Tax,
    Court,
    Probate,
    Migration,
    Directory,
    Newspaper,
    Index,
    Photo,
    Letter,
    Testimony,
    Report,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub person: Id,
    pub kind: ClaimKind,
    /// The other person: the parent for `parent`, otherwise the spouse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<Id>,
    /// What is claimed where date and place do not say it all: a trade, a regiment, a cause of death, a
    /// name, or for `event` what happened.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<HistoricalDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Id>,
    /// House number or name, or a street address.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub house: String,
    /// For `parent`; by birth if missing.
    #[serde(default, skip_serializing_if = "Parentage::is_birth")]
    pub parentage: Parentage,
    /// For `name`: when or how the person used the name in `value`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_type: Option<NameType>,
    pub certainty: Certainty,
    /// Records the claim rests on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<Id>,
    /// The reasoning, wherever the records do not simply say it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Groups that may see this besides the owner. Missing: everybody with access; empty: only the owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_to: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Parentage {
    #[default]
    Birth,
    Adoptive,
    Step,
    Foster,
}

impl Parentage {
    // Serde passes references, so the signature is given.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub const fn is_birth(&self) -> bool {
        matches!(self, Self::Birth)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Birth => "birth",
            Self::Adoptive => "adoptive",
            Self::Step => "step",
            Self::Foster => "foster",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameType {
    Birth,
    Married,
    /// Taken from a farm or house rather than from the father.
    Farm,
    Religious,
    /// Changed officially or on emigration.
    Changed,
    Nickname,
    /// The same name in another script.
    Script,
}

impl NameType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Birth => "birth",
            Self::Married => "married",
            Self::Farm => "farm",
            Self::Religious => "religious",
            Self::Changed => "changed",
            Self::Nickname => "nickname",
            Self::Script => "script",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaimKind {
    Birth,
    Baptism,
    Name,
    Marriage,
    Divorce,
    Death,
    Burial,
    Parent,
    Partner,
    Origin,
    Residence,
    Occupation,
    Military,
    Event,
}

impl ClaimKind {
    /// Whether the claim links two people.
    pub const fn is_link(self) -> bool {
        matches!(
            self,
            Self::Parent | Self::Partner | Self::Marriage | Self::Divorce
        )
    }

    /// Whether a person can have only one, so that two different ones contradict each other.
    pub const fn is_unique(self) -> bool {
        matches!(
            self,
            Self::Birth | Self::Baptism | Self::Death | Self::Burial
        )
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Birth => "birth",
            Self::Baptism => "baptism",
            Self::Name => "name",
            Self::Marriage => "marriage",
            Self::Divorce => "divorce",
            Self::Death => "death",
            Self::Burial => "burial",
            Self::Parent => "parent",
            Self::Partner => "partner",
            Self::Origin => "origin",
            Self::Residence => "residence",
            Self::Occupation => "occupation",
            Self::Military => "military",
            Self::Event => "event",
        }
    }
}

/// The researcher's judgement of a claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Certainty {
    /// Contradicted by better evidence. Kept, so nobody believes it again.
    Refuted,
    Possible,
    Probable,
    /// Read in a record that leaves no reasonable doubt about whom it concerns.
    Certain,
}

impl Certainty {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Refuted => "refuted",
            Self::Possible => "possible",
            Self::Probable => "probable",
            Self::Certain => "certain",
        }
    }
}

/// One search, whatever it found. Without these, the next session reads the same pages again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lookup {
    /// What was looked for: names, event, years.
    pub sought: String,
    pub outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Id>,
    /// Scans that were really read, as inclusive `[first, last]` ranges.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scans: Vec<[u32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<Id>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Found,
    /// Read completely and it is not there.
    NotFound,
    /// Damaged, illegible or only partly read.
    Inconclusive,
}

impl Outcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Found => "found",
            Self::NotFound => "not found",
            Self::Inconclusive => "inconclusive",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Question {
    pub title: String,
    pub status: Status,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub persons: Vec<Id>,
    /// Records that support the hypothesis in the title.
    #[serde(rename = "for", skip_serializing_if = "Vec::is_empty")]
    pub supporting: Vec<Id>,
    #[serde(rename = "against", skip_serializing_if = "Vec::is_empty")]
    pub opposing: Vec<Id>,
    /// Where to look next, best first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<String>,
    /// The answer, once there is one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub answer: String,
    /// Groups that may see this besides the owner. Missing: everybody with access; empty: only the owner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible_to: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Open,
    Resolved,
    Abandoned,
}

/// A village, town, parish or country. Written once, so that it has one spelling and one point on a map.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Place {
    pub name: String,
    /// What it is or was: `village`, `parish`, `county`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// The place it belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub within: Option<Id>,
    /// Older names and names in other languages.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<String>,
    /// Latitude and longitude in degrees.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// A photograph, document or cut-out in the project's folder.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct File {
    pub title: String,
    /// SHA-256 of the content in hexadecimal; also its name on disk, so a file is kept once and unaltered.
    pub hash: String,
    /// `jpg`, `png`, `pdf`, …
    pub extension: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<HistoricalDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<Id>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<Depicted>,
    /// Where it came from, if it came from a source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Id>,
    /// Who took it and what may be done with it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rights: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Groups that may see this besides the owner. Missing: everybody with access; empty: only the owner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible_to: Option<Vec<String>>,
}

/// Somebody in a picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Depicted {
    pub person: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<Region>,
}

/// Text for readers. Markdown that cites what it rests on: `[R12]`, `[R12, S3]`, `[the miller](P4)`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Story {
    pub title: String,
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub language: String,
    /// Whom it is about, beyond those it cites.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<Id>,
    /// Last change to the project after which somebody found the text still right.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<u32>,
    /// Groups that may see this besides the owner. Missing: everybody with access; empty: only the owner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible_to: Option<Vec<String>>,
}

/// A letter to an archive, office or relative, and what came of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Request {
    /// What it is about.
    pub title: String,
    pub to: String,
    pub status: RequestStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent: Option<HistoricalDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answered: Option<HistoricalDate>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub answer: String,
    /// The question it should help to answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<Id>,
    /// Records and files that came with the answer.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<Id>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<Id>,
    /// Groups that may see this besides the owner. Missing: everybody with access; empty: only the owner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible_to: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestStatus {
    #[default]
    Draft,
    Waiting,
    Answered,
    /// Refused, or no answer to be expected any more.
    Closed,
}

impl RequestStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Waiting => "waiting",
            Self::Answered => "answered",
            Self::Closed => "closed",
        }
    }
}

/// Any object of a project.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Entity {
    Person(Person),
    Source(Source),
    Record(Record),
    Claim(Claim),
    Lookup(Lookup),
    Question(Question),
    Place(Place),
    File(File),
    Story(Story),
    Request(Request),
}

/// One entity pointing to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reference {
    pub field: &'static str,
    /// The kind the field requires.
    pub kind: Kind,
    pub id: Id,
    /// Supports the entity rather than being part of what it says, so it can be left out.
    pub evidence: bool,
}

impl Entity {
    pub fn from_json(kind: Kind, body: Value) -> Result<Self, serde_json::Error> {
        Self::deserialize(kind, body)
    }

    /// Like [`Self::from_json`], straight from text and much faster.
    pub fn parse(kind: Kind, body: &str) -> Result<Self, serde_json::Error> {
        let mut body = serde_json::Deserializer::from_str(body);
        let entity = Self::deserialize(kind, &mut body)?;
        body.end()?;
        Ok(entity)
    }

    fn deserialize<'de, D: Deserializer<'de>>(kind: Kind, body: D) -> Result<Self, D::Error> {
        Ok(match kind {
            Kind::Person => Self::Person(Person::deserialize(body)?),
            Kind::Source => Self::Source(Source::deserialize(body)?),
            Kind::Record => Self::Record(Record::deserialize(body)?),
            Kind::Claim => Self::Claim(Claim::deserialize(body)?),
            Kind::Lookup => Self::Lookup(Lookup::deserialize(body)?),
            Kind::Question => Self::Question(Question::deserialize(body)?),
            Kind::Place => Self::Place(Place::deserialize(body)?),
            Kind::File => Self::File(File::deserialize(body)?),
            Kind::Story => Self::Story(Story::deserialize(body)?),
            Kind::Request => Self::Request(Request::deserialize(body)?),
        })
    }

    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).expect("entities have string keys and no failing serializers")
    }

    /// Everything written in it, folded for a plain search; one field on each line.
    pub fn searchable(&self) -> String {
        fn collect(value: &Value, out: &mut String) {
            match value {
                Value::String(s) => {
                    out.push_str(&fold(s));
                    out.push('\n');
                }
                Value::Array(items) => items.iter().for_each(|v| collect(v, out)),
                Value::Object(fields) => fields.values().for_each(|v| collect(v, out)),
                _ => {}
            }
        }
        let mut out = String::new();
        collect(&self.to_json(), &mut out);
        out
    }

    pub const fn kind(&self) -> Kind {
        match self {
            Self::Person(_) => Kind::Person,
            Self::Source(_) => Kind::Source,
            Self::Record(_) => Kind::Record,
            Self::Claim(_) => Kind::Claim,
            Self::Lookup(_) => Kind::Lookup,
            Self::Question(_) => Kind::Question,
            Self::Place(_) => Kind::Place,
            Self::File(_) => Kind::File,
            Self::Story(_) => Kind::Story,
            Self::Request(_) => Kind::Request,
        }
    }

    /// Groups the entity is limited to; `None` if it is not limited. Sources, places and lookups never are.
    pub fn visible_to(&self) -> Option<&[String]> {
        match self {
            Self::Person(e) => e.visible_to.as_deref(),
            Self::Record(e) => e.visible_to.as_deref(),
            Self::Claim(e) => e.visible_to.as_deref(),
            Self::Question(e) => e.visible_to.as_deref(),
            Self::File(e) => e.visible_to.as_deref(),
            Self::Story(e) => e.visible_to.as_deref(),
            Self::Request(e) => e.visible_to.as_deref(),
            Self::Source(_) | Self::Lookup(_) | Self::Place(_) => None,
        }
    }

    /// Everything the entity points to.
    pub fn references(&self) -> Vec<Reference> {
        let mut found = Vec::new();
        let mut add = |field, kind, ids: &mut dyn Iterator<Item = Id>, evidence| {
            found.extend(ids.map(|id| Reference {
                field,
                kind,
                id,
                evidence,
            }));
        };
        match self {
            Self::Person(_) => {}
            Self::Source(s) => add("places", Kind::Place, &mut s.places.iter().copied(), true),
            Self::Record(r) => {
                add("source", Kind::Source, &mut [r.source].into_iter(), false);
                let files = &mut r.parts.iter().filter_map(|p| p.file);
                add("parts", Kind::File, files, true);
                let people = &mut r.people.iter().filter_map(|m| m.person);
                add("people", Kind::Person, people, false);
            }
            Self::Claim(c) => {
                add("person", Kind::Person, &mut [c.person].into_iter(), false);
                add("other", Kind::Person, &mut c.other.into_iter(), false);
                add("place", Kind::Place, &mut c.place.into_iter(), true);
                add(
                    "records",
                    Kind::Record,
                    &mut c.records.iter().copied(),
                    true,
                );
            }
            Self::Lookup(l) => {
                add("source", Kind::Source, &mut l.source.into_iter(), false);
                add(
                    "question",
                    Kind::Question,
                    &mut l.question.into_iter(),
                    false,
                );
                add(
                    "records",
                    Kind::Record,
                    &mut l.records.iter().copied(),
                    true,
                );
            }
            Self::Question(q) => {
                add(
                    "persons",
                    Kind::Person,
                    &mut q.persons.iter().copied(),
                    false,
                );
                add("for", Kind::Record, &mut q.supporting.iter().copied(), true);
                add(
                    "against",
                    Kind::Record,
                    &mut q.opposing.iter().copied(),
                    true,
                );
            }
            Self::Place(p) => add("within", Kind::Place, &mut p.within.into_iter(), true),
            Self::File(f) => {
                add("place", Kind::Place, &mut f.place.into_iter(), true);
                add("source", Kind::Source, &mut f.source.into_iter(), true);
                let people = &mut f.people.iter().map(|d| d.person);
                add("people", Kind::Person, people, false);
            }
            Self::Story(s) => {
                add("people", Kind::Person, &mut s.people.iter().copied(), false);
                for (_, id) in cite::citations(&s.text) {
                    add("text", id.kind, &mut [id].into_iter(), false);
                }
            }
            Self::Request(r) => {
                add(
                    "question",
                    Kind::Question,
                    &mut r.question.into_iter(),
                    false,
                );
                add(
                    "records",
                    Kind::Record,
                    &mut r.records.iter().copied(),
                    true,
                );
                add("files", Kind::File, &mut r.files.iter().copied(), true);
            }
        }
        found
    }

    /// Drops the evidence that is in `hidden`.
    pub(crate) fn forget(&mut self, hidden: &BTreeMap<Id, Id>) {
        let gone = |id: &Id| hidden.contains_key(id);
        let keep = |ids: &mut Vec<Id>| ids.retain(|id| !gone(id));
        let drop = |id: &mut Option<Id>| *id = id.filter(|id| !gone(id));
        match self {
            Self::Record(r) => r.parts.retain(|p| p.file.is_none_or(|file| !gone(&file))),
            Self::Claim(c) => {
                keep(&mut c.records);
                drop(&mut c.place);
            }
            Self::Lookup(l) => keep(&mut l.records),
            Self::Question(q) => {
                keep(&mut q.supporting);
                keep(&mut q.opposing);
            }
            Self::Request(r) => {
                keep(&mut r.records);
                keep(&mut r.files);
            }
            Self::Source(s) => keep(&mut s.places),
            Self::Place(p) => drop(&mut p.within),
            Self::File(f) => {
                drop(&mut f.place);
                drop(&mut f.source);
            }
            Self::Person(_) | Self::Story(_) => {}
        }
    }

    /// Remarks beside what the entity says, which can be left out without changing it.
    pub fn note(&self) -> Option<&str> {
        match self {
            Self::Person(e) => Some(&e.note),
            Self::Source(e) => Some(&e.note),
            Self::Claim(e) => Some(&e.note),
            Self::Lookup(e) => Some(&e.note),
            Self::Place(e) => Some(&e.note),
            Self::File(e) => Some(&e.note),
            Self::Record(_) | Self::Question(_) | Self::Story(_) | Self::Request(_) => None,
        }
    }

    pub(crate) fn clear_note(&mut self) {
        match self {
            Self::Person(e) => e.note.clear(),
            Self::Source(e) => e.note.clear(),
            Self::Claim(e) => e.note.clear(),
            Self::Lookup(e) => e.note.clear(),
            Self::Place(e) => e.note.clear(),
            Self::File(e) => e.note.clear(),
            Self::Record(_) | Self::Question(_) | Self::Story(_) | Self::Request(_) => {}
        }
    }

    /// Rules one entity must satisfy on its own. Violations are refused, not reported.
    pub fn problem(&self) -> Option<String> {
        let required = |field: &str, text: &str| {
            text.trim()
                .is_empty()
                .then(|| format!("`{field}` must not be empty"))
        };
        match self {
            Self::Person(p) => required("name", &p.name),
            Self::Source(s) => required("title", &s.title),
            Self::Record(r) => required("title", &r.title).or_else(|| r.problem()),
            Self::Claim(c) => c.problem(),
            Self::Lookup(l) => required("sought", &l.sought).or_else(|| {
                l.scans
                    .iter()
                    .any(|[first, last]| first > last)
                    .then(|| "`scans` ranges are [first, last]".to_owned())
            }),
            Self::Question(q) => required("title", &q.title).or_else(|| {
                (q.status == Status::Resolved && q.answer.trim().is_empty())
                    .then(|| "a resolved question needs an `answer`".to_owned())
            }),
            Self::Place(p) => required("name", &p.name).or_else(|| {
                let [latitude, longitude] = p.at?;
                let valid = latitude.abs() <= 90.0 && longitude.abs() <= 180.0;
                (!valid).then(|| "`at` is [latitude, longitude] in degrees".to_owned())
            }),
            Self::File(f) => f.problem(),
            Self::Story(s) => required("title", &s.title),
            Self::Request(r) => required("title", &r.title).or_else(|| required("to", &r.to)),
        }
    }
}

impl Record {
    fn problem(&self) -> Option<String> {
        if self
            .parts
            .iter()
            .any(|p| p.scan.is_some() == p.file.is_some())
        {
            return Some("each of `parts` needs either `scan` or `file`".to_owned());
        }
        if self.readings.iter().any(|r| r.text.trim().is_empty()) {
            return Some("each of `readings` needs a `text`".to_owned());
        }
        self.people
            .iter()
            .any(|m| m.name.trim().is_empty())
            .then(|| "each of `people` needs the `name` as written".to_owned())
    }
}

impl File {
    fn problem(&self) -> Option<String> {
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        if self.hash.len() != 64 || !self.hash.bytes().all(hex) {
            return Some("`hash` comes from adding the file; do not write it by hand".to_owned());
        }
        let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
        (!(1..=5).contains(&self.extension.len()) || !self.extension.bytes().all(plain))
            .then(|| "`extension` must be like `jpg`".to_owned())
    }
}

impl Claim {
    fn problem(&self) -> Option<String> {
        let kind = self.kind.as_str();
        if self.kind.is_link() != self.other.is_some() {
            return Some(if self.kind.is_link() {
                format!("a `{kind}` claim needs `other`, the second person")
            } else {
                format!("a `{kind}` claim is about one person and cannot have `other`")
            });
        }
        if !self.parentage.is_birth() && self.kind != ClaimKind::Parent {
            return Some("only a `parent` claim has a `parentage`".to_owned());
        }
        if self.name_type.is_some() && self.kind != ClaimKind::Name {
            return Some("only a `name` claim has a `name_type`".to_owned());
        }
        let says_what = matches!(self.kind, ClaimKind::Name | ClaimKind::Event);
        if says_what && self.value.trim().is_empty() {
            return Some(format!("a `{kind}` claim needs a `value`"));
        }
        if self.other == Some(self.person) {
            return Some(format!(
                "a `{kind}` claim cannot link a person to themselves"
            ));
        }
        if self.records.is_empty() {
            if self.certainty == Certainty::Certain {
                return Some("a `certain` claim must cite `records`".to_owned());
            }
            if self.note.trim().is_empty() {
                return Some("a claim needs `records`, or a `note` with the reasoning".to_owned());
            }
        }
        None
    }
}

impl Source {
    /// The scan showing `place`: a page number, computed from the pages seen so far, or a mark.
    pub fn locate(&self, section: &str, place: &str) -> Option<Location> {
        let wanted = fold(place.trim());
        let mark = self
            .marks
            .iter()
            .find(|m| m.section == section && fold(&m.label) == wanted);
        if let Some(mark) = mark {
            return Some(Location {
                scan: mark.scan,
                margin: 0,
            });
        }
        let page: PageLabel = place.parse().ok()?;
        let mut found = crate::paging::locate(&self.anchors, section, page).or_else(|| {
            // Indexes often write just "214" for a leaf, and the entry may be on either side of it.
            let PageLabel::Page(leaf) = page else {
                return None;
            };
            let front = crate::paging::locate(&self.anchors, section, PageLabel::Recto(leaf))?;
            Some(Location {
                margin: front.margin.max(1),
                ..front
            })
        })?;
        if let Some(last) = self.scans {
            found.scan = found.scan.min(last);
        }
        Some(found)
    }
}
