//! Every word the interface says, in one place, so that it can be translated.

use pramen_core::{
    HistoricalDate, Id, Kind,
    date::PartialDate,
    model::{
        Certainty, ClaimKind, NameType, Outcome, Parentage, Quality, RecordKind, RequestStatus,
        Sex, Status,
    },
};

use crate::chart::Relation;

pub const LOADING: &str = "Opening the project…";
pub const LOAD_FAILED: &str = "The project could not be loaded. Is `pramen serve` running?";
pub const RETRY: &str = "Try again";
pub const OFFLINE: &str = "Not connected. Changes will appear once the server is back.";

pub const TREE: &str = "Tree";
pub const STORIES: &str = "Stories";
pub const QUESTIONS: &str = "Questions";
pub const ACTIVITY: &str = "Activity";
pub const SECTIONS: &str = "Sections";

pub const SEARCH: &str = "Find a person";
pub const SEARCH_HINT: &str = "Name in any spelling, or a year";
pub const NO_MATCH: &str = "Nobody by that name or year.";

pub const TREE_LABEL: &str = "Ancestors. Drag to move, scroll to zoom.";
pub const NO_ROOT: &str = "No starting person yet";
pub const NO_ROOT_HELP: &str = "Find somebody by name above and put them in the centre, or choose for good whose ancestors to show with `pramen root P1`.";
pub const ZOOM_IN: &str = "Zoom in";
pub const ZOOM_OUT: &str = "Zoom out";
pub const RESET: &str = "Back to the start";
pub const CENTRE: &str = "Put in the centre of the tree";
pub const LEGEND_UNCERTAIN: &str = "link not certain";

pub const CLOSE: &str = "Close";
pub const GONE: &str = "This entry no longer exists.";
pub const ALSO_WRITTEN: &str = "Also written";
pub const PARENTS: &str = "Parents";
pub const PARTNERS: &str = "Partners";
pub const CHILDREN: &str = "Children";
pub const FAMILY: &str = "Family";
pub const LIFE: &str = "Life";
pub const WORK_AND_PLACES: &str = "Work and places";
pub const NOTHING_KNOWN: &str = "Nothing recorded yet.";
pub const NO_RECORD: &str = "No record cited; see the reasoning.";
pub const TO_CHECK: &str = "Worth checking";

pub const TRANSCRIPTION: &str = "As written";
pub const SUMMARY: &str = "In plain words";
pub const DOUBTS: &str = "Doubts";
pub const OPEN_SOURCE: &str = "Open in the archive";
pub const OPEN_IMAGE: &str = "Open the image at full size";
pub const WHOLE_PAGE: &str = "See the whole page";
pub const NO_IMAGE: &str = "image not stored here";
pub const NAMED: &str = "People named in it";
pub const PHOTOS: &str = "Pictures and documents";
pub const OPEN_FILE: &str = "Open the file";
pub const RIGHTS: &str = "Rights";
pub const ON_MAP: &str = "Show on OpenStreetMap";
pub const PLACE: &str = "Place";
pub const PLACES_INSIDE: &str = "Places in it";
pub const PEOPLE: &str = "People";
pub const SOURCES: &str = "Sources";

pub const NO_STORIES: &str = "No stories yet. An agent can draft one from what the records say.";
pub const CHECK_AGAIN: &str = "Check again";
pub const CHECK_AGAIN_HELP: &str = "Changed since this was written or last checked:";
pub const RESTS_ON: &str = "What this rests on";
pub const ALL_STORIES: &str = "All stories";
pub const CONCERNS: &str = "Used for";
pub const RECORDS: &str = "Records";
pub const SEARCHED: &str = "Already searched";

pub const NO_QUESTIONS: &str =
    "No open questions. When something does not add up, it is kept here.";
pub const ANSWERED: &str = "Answered";
pub const FOR: &str = "For";
pub const AGAINST: &str = "Against";
pub const NEXT: &str = "Where to look next";
pub const ANSWER: &str = "Answer";
pub const NOTHING_YET: &str = "Nothing yet";
pub const LETTERS: &str = "Letters";
pub const LETTER: &str = "The letter";
pub const REPLY: &str = "The answer";
pub const ABOUT: &str = "About";

pub const NO_ACTIVITY: &str = "Nothing has been changed yet.";
pub const REVIEW: &str = "Mark as reviewed";
pub const REVIEW_FAILED: &str = "Could not be saved. Try again.";
pub const UNREVIEWED: &str = "Not reviewed";
pub const REVIEWED: &str = "Reviewed";

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn partial(d: PartialDate, short: bool) -> String {
    let month = d.month.and_then(|m| MONTHS.get(usize::from(m) - 1));
    let month = month.map(|m| if short { &m[..3] } else { m });
    match (d.day, month) {
        (Some(day), Some(month)) => format!("{day}\u{a0}{month}\u{a0}{}", d.year),
        (None, Some(month)) => format!("{month}\u{a0}{}", d.year),
        _ => d.year.to_string(),
    }
}

/// `19 October 1812`, `about 1768`, `between 1567 and 1840`.
pub fn date(d: HistoricalDate) -> String {
    match d {
        HistoricalDate::On(d) => partial(d, false),
        HistoricalDate::About(d) => format!("about {}", partial(d, false)),
        HistoricalDate::Before(d) => format!("before {}", partial(d, false)),
        HistoricalDate::After(d) => format!("after {}", partial(d, false)),
        HistoricalDate::Between(a, b) => {
            format!("between {} and {}", partial(a, false), partial(b, false))
        }
    }
}

fn date_short(d: HistoricalDate) -> String {
    match d {
        HistoricalDate::On(d) => partial(d, true),
        HistoricalDate::About(d) => format!("c.\u{a0}{}", partial(d, true)),
        HistoricalDate::Before(d) => format!("before {}", partial(d, true)),
        HistoricalDate::After(d) => format!("after {}", partial(d, true)),
        HistoricalDate::Between(a, b) => format!("{}/{}", a.year, b.year),
    }
}

/// Birth and death on one line; empty if neither is known.
pub fn lifespan(born: Option<HistoricalDate>, died: Option<HistoricalDate>) -> String {
    match (born, died) {
        (None, None) => String::new(),
        (Some(b), None) => format!("born {}", date_short(b)),
        (None, Some(d)) => format!("died {}", date_short(d)),
        (Some(b), Some(d)) => format!("{} – {}", date_short(b), date_short(d)),
    }
}

/// Heading of a generation; the root is 0.
pub fn generation(n: usize) -> String {
    match n {
        0 => String::new(),
        1 => "Parents".into(),
        2 => "Grandparents".into(),
        3 => "Great-grandparents".into(),
        n => format!("{}× great-grandparents", n - 2),
    }
}

/// What an ancestor of the given generation is to the root.
pub fn ancestor(n: u32, sex: Sex) -> String {
    let parent = match sex {
        Sex::Male => "father",
        Sex::Female => "mother",
        Sex::Unknown => "parent",
    };
    match n {
        1 => parent.to_owned(),
        2 => format!("grand{parent}"),
        3 => format!("great-grand{parent}"),
        n => format!("{}× great-grand{parent}", n - 2),
    }
}

/// What a relative listed under somebody is to them.
pub fn relative(relation: Relation, sex: Sex) -> String {
    let by_sex = |male, female, unknown| match sex {
        Sex::Male => male,
        Sex::Female => female,
        Sex::Unknown => unknown,
    };
    match relation {
        Relation::Sibling => by_sex("brother", "sister", "sibling").to_owned(),
        Relation::Partner => by_sex("husband", "wife", "partner").to_owned(),
        Relation::Child(parentage) => {
            let child = by_sex("son", "daughter", "child");
            match child_by(parentage) {
                "" => child.to_owned(),
                how => format!("{how} {child}"),
            }
        }
    }
}

const fn child_by(parentage: Parentage) -> &'static str {
    match parentage {
        Parentage::Birth => "",
        Parentage::Adoptive => "adopted",
        Parentage::Step => "step",
        Parentage::Foster => "foster",
    }
}

/// How somebody is a parent or child; empty by birth.
pub const fn parentage(p: Parentage) -> &'static str {
    match p {
        Parentage::Birth => "",
        Parentage::Adoptive => "by adoption",
        Parentage::Step => "step",
        Parentage::Foster => "foster",
    }
}

pub fn unfold(open: bool, inside: usize, name: &str) -> String {
    if open {
        format!("Hide the relatives of {name}")
    } else {
        format!("Show {inside} relatives of {name}")
    }
}

pub fn centred_on(name: &str) -> String {
    format!("Ancestors of {name}")
}

pub fn back_to(name: &str) -> String {
    format!("Back to {name}")
}

/// `grandfather of Jan Novák`.
pub fn relation(what: &str, root: &str) -> String {
    format!("{what} of {root}")
}

pub const fn certainty(c: Certainty) -> &'static str {
    match c {
        Certainty::Certain => "certain",
        Certainty::Probable => "probable",
        Certainty::Possible => "possible",
        Certainty::Refuted => "refuted",
    }
}

pub const fn certainty_help(c: Certainty) -> &'static str {
    match c {
        Certainty::Certain => "Read in a record that leaves no reasonable doubt",
        Certainty::Probable => "Likely, but not proven by an original record",
        Certainty::Possible => "An inference or a guess",
        Certainty::Refuted => "Contradicted by better evidence; kept so nobody believes it again",
    }
}

pub const fn claim(kind: ClaimKind) -> &'static str {
    match kind {
        ClaimKind::Birth => "Born",
        ClaimKind::Baptism => "Baptised",
        ClaimKind::Name => "Name",
        ClaimKind::Marriage => "Married",
        ClaimKind::Divorce => "Divorced",
        ClaimKind::Death => "Died",
        ClaimKind::Burial => "Buried",
        ClaimKind::Parent => "Parent",
        ClaimKind::Partner => "Partner",
        ClaimKind::Origin => "From",
        ClaimKind::Residence => "Lived",
        ClaimKind::Occupation => "Work",
        ClaimKind::Military => "Service",
        ClaimKind::Event => "Event",
    }
}

pub const fn record(kind: RecordKind) -> &'static str {
    match kind {
        RecordKind::Birth => "Birth register",
        RecordKind::Marriage => "Marriage register",
        RecordKind::Death => "Death register",
        RecordKind::Census => "Census",
        RecordKind::Land => "Land book",
        RecordKind::Military => "Military record",
        RecordKind::Tax => "Tax list",
        RecordKind::Court => "Court record",
        RecordKind::Probate => "Will or probate",
        RecordKind::Migration => "Migration record",
        RecordKind::Directory => "Directory",
        RecordKind::Newspaper => "Newspaper",
        RecordKind::Index => "Index",
        RecordKind::Photo => "Photograph",
        RecordKind::Letter => "Letter",
        RecordKind::Testimony => "Family memory",
        RecordKind::Report => "Report",
        RecordKind::Other => "Record",
    }
}

pub const fn quality(q: Quality) -> &'static str {
    match q {
        Quality::Original => "original record",
        Quality::Secondary => "somebody else's work",
        Quality::Oral => "told, not written down",
    }
}

pub const fn outcome(o: Outcome) -> &'static str {
    match o {
        Outcome::Found => "found",
        Outcome::NotFound => "not there",
        Outcome::Inconclusive => "unclear",
    }
}

pub const fn status(s: Status) -> &'static str {
    match s {
        Status::Open => "open",
        Status::Resolved => "answered",
        Status::Abandoned => "given up",
    }
}

/// Where a letter stands, with the dates.
pub fn letter(
    status: RequestStatus,
    sent: Option<HistoricalDate>,
    answered: Option<HistoricalDate>,
) -> String {
    let on = |what: &str, day: Option<HistoricalDate>| match day {
        Some(day) => format!("{what} {}", date(day)),
        None => what.to_owned(),
    };
    match status {
        RequestStatus::Draft => "draft, not sent yet".to_owned(),
        RequestStatus::Waiting => format!("{}, waiting for an answer", on("sent", sent)),
        RequestStatus::Answered => on("answered", answered),
        RequestStatus::Closed => format!("{}, closed without an answer", on("sent", sent)),
    }
}

/// `Anna Malá (married name)`.
pub fn named(name: &str, kind: NameType) -> String {
    let kind = match kind {
        NameType::Birth => "name at birth",
        NameType::Married => "married name",
        NameType::Farm => "name of the farm",
        NameType::Religious => "religious name",
        NameType::Changed => "changed name",
        NameType::Nickname => "nickname",
        NameType::Script => "in another script",
    };
    format!("{name} ({kind})")
}

/// `no. 14`; names of houses and streets as they are.
pub fn house(house: &str) -> String {
    if house.starts_with(|c: char| c.is_ascii_digit()) {
        format!("no.\u{a0}{house}")
    } else {
        house.to_owned()
    }
}

/// Who may see something; `None` if everybody may.
pub fn audience(groups: Option<&[String]>) -> Option<String> {
    Some(match groups? {
        [] => "only for the owner".to_owned(),
        groups => format!("only for {}", groups.join(", ")),
    })
}

/// Name of a language by its code; the code itself if it is a rare one.
pub fn language(code: &str) -> &str {
    match code {
        "cs" => "Czech",
        "da" => "Danish",
        "de" => "German",
        "en" => "English",
        "es" => "Spanish",
        "fr" => "French",
        "he" => "Hebrew",
        "hr" => "Croatian",
        "hu" => "Hungarian",
        "it" => "Italian",
        "la" => "Latin",
        "nl" => "Dutch",
        "no" => "Norwegian",
        "pl" => "Polish",
        "pt" => "Portuguese",
        "ru" => "Russian",
        "sk" => "Slovak",
        "sl" => "Slovenian",
        "sv" => "Swedish",
        "uk" => "Ukrainian",
        "yi" => "Yiddish",
        other => other,
    }
}

pub fn in_language(what: &str, code: &str) -> String {
    if code.is_empty() {
        what.to_owned()
    } else {
        format!("{what}, {}", language(code))
    }
}

pub fn translation(code: &str) -> String {
    format!("In {}", language(code))
}

/// The date as written, when it had to be worked out.
pub fn as_written(date: &str) -> String {
    format!("written “{date}”")
}

/// `Jan Novák: born`.
pub fn claim_of(name: &str, kind: ClaimKind) -> String {
    format!("{name}: {}", claim(kind).to_lowercase())
}

/// `scans 209–221, 225`.
pub fn scans(ranges: &[[u32; 2]]) -> String {
    let list: Vec<String> = ranges
        .iter()
        .map(|[a, b]| {
            if a == b {
                a.to_string()
            } else {
                format!("{a}–{b}")
            }
        })
        .collect();
    let word = if ranges.len() == 1 && ranges[0][0] == ranges[0][1] {
        "scan"
    } else {
        "scans"
    };
    format!("{word} {}", list.join(", "))
}

pub fn people_found(n: usize) -> String {
    if n == 1 {
        "1 person".into()
    } else {
        format!("{n} people")
    }
}

pub fn more(n: usize) -> String {
    format!("and {n} more")
}

pub fn undoes(n: u32) -> String {
    format!("takes back change {n}")
}

pub fn removed(id: Id) -> String {
    let kind = match id.kind {
        Kind::Person => "person",
        Kind::Source => "source",
        Kind::Record => "record",
        Kind::Claim => "statement",
        Kind::Lookup => "search",
        Kind::Question => "question",
        Kind::Place => "place",
        Kind::File => "file",
        Kind::Story => "story",
        Kind::Request => "letter",
    };
    format!("removed {kind}")
}

pub fn searched_for(what: &str) -> String {
    format!("Search for {what}")
}

pub fn waiting(n: usize) -> String {
    match n {
        0 => "Everything the agents and imports changed has been reviewed.".into(),
        1 => "One change waits for your review.".into(),
        n => format!("{n} changes wait for your review."),
    }
}

/// Announcement of a change that has just arrived.
pub fn just_changed(who: &str, reason: &str) -> String {
    format!("{who}: {reason}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_read_like_a_sentence() {
        for (text, long) in [
            ("1812-10-19", "19 October 1812"),
            ("1706-09", "September 1706"),
            ("about 1768", "about 1768"),
            ("1567/1840", "between 1567 and 1840"),
        ] {
            assert_eq!(date(text.parse().unwrap()).replace('\u{a0}', " "), long);
        }
    }

    #[test]
    fn lifespans_say_what_is_missing() {
        let day = |s: &str| Some(s.parse().unwrap());
        assert_eq!(lifespan(None, None), "");
        assert_eq!(lifespan(day("1740"), None), "born 1740");
        assert_eq!(
            lifespan(day("about 1740"), day("1801-05-02")),
            "c.\u{a0}1740 – 2\u{a0}May\u{a0}1801"
        );
    }

    #[test]
    fn distant_ancestors_are_counted() {
        assert_eq!(ancestor(2, Sex::Female), "grandmother");
        assert_eq!(ancestor(5, Sex::Male), "3× great-grandfather");
        assert_eq!(generation(5), "3× great-grandparents");
    }
}
