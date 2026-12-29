//! Sentences of the interface that something is filled into. The words are in the files of `locales`.

use pramen_core::{
    Actor, ActorKind, FAMILY, HistoricalDate, Id, Kind, PUBLIC,
    date::PartialDate,
    model::{
        Certainty, ClaimKind, NameType, Outcome, Parentage, Quality, RecordKind, RequestStatus,
        Sex, Status,
    },
    reading::Difference,
};

use crate::{
    api::Act,
    chart::Relation,
    edit::Role,
    gallery::Part,
    language::{both, code, count, fill, filled, get, list, lookup, of},
    word,
};

/// A sentence with one gap or more, by its name in the file.
macro_rules! phrase {
    ($path:literal $(, $gap:ident)*) => {
        fill(concat!("phrases.", $path), &[$((stringify!($gap), &$gap)),*])
    };
}

pub fn read_differently(who: &str) -> String {
    match who {
        "" => phrase!("read_differently_by_second"),
        who => phrase!("read_differently", who),
    }
}

/// Where two readings differ, as a question.
pub fn after_word(word: &str) -> String {
    match word {
        "" => phrase!("at_beginning"),
        word => phrase!("after_word", word),
    }
}

/// The two answers: what the text says, and what the other reader saw.
pub fn readings(d: &Difference) -> [String; 2] {
    let choice = |path: &str, words: &str| match words {
        "" => phrase!("leave_out"),
        words => fill(path, &[("words", &words)]),
    };
    [
        choice("phrases.keep_words", &d.first),
        choice("phrases.take_words", &d.second),
    ]
}

pub fn settled(title: &str) -> String {
    phrase!("settled", title)
}

/// One place where two readings of an entry differ.
pub fn difference(d: &Difference) -> String {
    let shown = |words: &str| match words {
        "" => word::nothing().to_owned(),
        words => phrase!("quoted", words),
    };
    let (first, second) = (shown(&d.first), shown(&d.second));
    match d.after.as_str() {
        "" => phrase!("differ", first, second),
        word => phrase!("differ_after", first, second, word),
    }
}

/// Fields that say something to a reader, in the order they are read.
pub const FIELDS: [&str; 52] = [
    "title",
    "name",
    "given",
    "surname",
    "variants",
    "sought",
    "outcome",
    "sex",
    "living",
    "person",
    "kind",
    "other",
    "parentage",
    "name_type",
    "value",
    "date",
    "date_text",
    "place",
    "places",
    "within",
    "at",
    "house",
    "certainty",
    "status",
    "to",
    "sent",
    "answered",
    "text",
    "answer",
    "next",
    "question",
    "source",
    "quality",
    "repository",
    "call_number",
    "page",
    "parts",
    "scans",
    "url",
    "transcription",
    "readings",
    "translations",
    "summary",
    "people",
    "persons",
    "for",
    "against",
    "doubts",
    "records",
    "files",
    "rights",
    "note",
];

pub fn field(name: &str) -> &'static str {
    get(&format!("field.{name}"))
}

/// In the order of `edit::family`.
pub fn me_and_mine(n: usize) -> &'static str {
    list("me_and_mine").nth(n).unwrap_or_default()
}

/// A month by its name or the beginning of it, also in English.
pub fn month(word: &str) -> Option<u8> {
    let word = word.to_lowercase();
    if word.chars().count() < 3 {
        return None;
    }
    let of = |path: &str| {
        let mut months = both(path);
        months.position(|month| month.to_lowercase().starts_with(&word))
    };
    // The lists of two languages, one after the other.
    let found = of("dates.months").or_else(|| of("dates.months_also"))?;
    u8::try_from(found % 12 + 1).ok()
}

fn partial(d: PartialDate, short: bool) -> String {
    let named = |path: &str| {
        let n = usize::from(d.month?);
        list(path).nth(n - 1)
    };
    let (Some(month), Some(mon)) = (named("dates.months"), named("dates.months_short")) else {
        return d.year.to_string();
    };
    let gaps = (d.day.unwrap_or_default(), d.month.unwrap_or_default());
    let path = match (d.day.is_some(), short) {
        (true, false) => "dates.day",
        (true, true) => "dates.short_day",
        (false, false) => "dates.month",
        (false, true) => "dates.short_month",
    };
    fill(
        path,
        &[
            ("day", &gaps.0),
            ("number", &gaps.1),
            ("month", &month),
            ("mon", &mon),
            ("year", &d.year),
        ],
    )
}

/// `19 October 1812`, `about 1768`, `between 1567 and 1840`.
pub fn date(d: HistoricalDate) -> String {
    let with = |path: &str, d| fill(path, &[("date", &partial(d, false))]);
    match d {
        HistoricalDate::On(d) => partial(d, false),
        HistoricalDate::About(d) => with("dates.about", d),
        HistoricalDate::Before(d) => with("dates.before", d),
        HistoricalDate::After(d) => with("dates.after", d),
        HistoricalDate::Between(a, b) => {
            let (from, to) = (partial(a, false), partial(b, false));
            fill("dates.between", &[("from", &from), ("to", &to)])
        }
    }
}

fn date_short(d: HistoricalDate) -> String {
    let with = |path: &str, d| fill(path, &[("date", &partial(d, true))]);
    match d {
        HistoricalDate::On(d) => partial(d, true),
        HistoricalDate::About(d) => with("dates.short_about", d),
        HistoricalDate::Before(d) => with("dates.before", d),
        HistoricalDate::After(d) => with("dates.after", d),
        HistoricalDate::Between(a, b) => format!("{}/{}", a.year, b.year),
    }
}

/// Birth and death on one line; empty if neither is known.
pub fn lifespan(born: Option<HistoricalDate>, died: Option<HistoricalDate>) -> String {
    match (born, died) {
        (None, None) => String::new(),
        (Some(b), None) => fill("dates.born", &[("date", &date_short(b))]),
        (None, Some(d)) => fill("dates.died", &[("date", &date_short(d))]),
        (Some(b), Some(d)) => format!("{} – {}", date_short(b), date_short(d)),
    }
}

fn year(d: HistoricalDate) -> String {
    let with = |path: &str, year: i32| fill(path, &[("date", &year)]);
    match d {
        HistoricalDate::On(d) => d.year.to_string(),
        HistoricalDate::About(d) => with("dates.short_about", d.year),
        HistoricalDate::Before(d) => with("dates.before", d.year),
        HistoricalDate::After(d) => with("dates.after", d.year),
        HistoricalDate::Between(a, b) if a.year == b.year => a.year.to_string(),
        HistoricalDate::Between(a, b) => format!("{}/{}", a.year, b.year),
    }
}

/// The years a book covers: from one to the other, not somewhere between them.
pub fn covers(d: HistoricalDate) -> String {
    match d {
        HistoricalDate::Between(a, b) if a.year != b.year => format!("{}–{}", a.year, b.year),
        d => year(d),
    }
}

/// The same in years alone, for places where the days would be noise.
pub fn years(born: Option<HistoricalDate>, died: Option<HistoricalDate>) -> String {
    match (born.map(year), died.map(year)) {
        (None, None) => String::new(),
        (Some(b), None) => fill("dates.born", &[("date", &b)]),
        (None, Some(d)) => fill("dates.died", &[("date", &d)]),
        (Some(b), Some(d)) => format!("{b} – {d}"),
    }
}

/// The nth word of a list, whose last one stands for all that follow and counts the steps from the second.
fn step(path: &str, n: usize) -> String {
    let words = list(path);
    let last = words.len().max(1);
    let word = words.into_iter().nth(n.min(last) - 1).unwrap_or_default();
    filled(word, &[("n", &(n - n.min(2)))])
}

/// Heading of a generation; the root is 0.
pub fn generation(n: usize) -> String {
    if n == 0 {
        String::new()
    } else {
        step("generation", n)
    }
}

/// What an ancestor of the given generation is to the root.
pub fn ancestor(n: u32, sex: Sex) -> String {
    let n = usize::try_from(n).unwrap_or(1).max(1);
    step(&format!("ancestor.{}", code(sex)), n)
}

/// What a relative listed under somebody is to them.
pub fn relative(relation: Relation, sex: Sex) -> &'static str {
    match relation {
        Relation::Sibling => of("sibling", sex),
        Relation::Partner => of("partner", sex),
        Relation::Child(parentage) => of(&format!("child.{}", code(parentage)), sex),
    }
}

/// How somebody is a parent or child; empty by birth.
pub fn parentage(p: Parentage) -> &'static str {
    of("parentage", p)
}

pub fn unfold(open: bool, inside: usize, name: &str) -> String {
    if open {
        phrase!("fold", name)
    } else {
        count("phrases.unfold", inside, &[("name", &name)])
    }
}

pub fn centred_on(name: &str) -> String {
    phrase!("centred_on", name)
}

pub fn back_to(name: &str) -> String {
    phrase!("back_to", name)
}

/// `grandfather of Jan Novák`.
pub fn relation(what: &str, root: &str) -> String {
    phrase!("relation", what, root)
}

pub fn certainty(c: Certainty) -> &'static str {
    of("certainty", c)
}

pub fn uncertain_link(c: Certainty) -> String {
    let certainty = certainty(c);
    phrase!("uncertain_link", certainty)
}

pub fn certainty_help(c: Certainty) -> &'static str {
    of("certainty_help", c)
}

pub fn claim(kind: ClaimKind) -> &'static str {
    of("claim", kind)
}

pub fn record(kind: RecordKind) -> &'static str {
    of("record", kind)
}

pub fn quality(q: Quality) -> &'static str {
    of("quality", q)
}

pub fn outcome(o: Outcome) -> &'static str {
    of("outcome", o)
}

pub fn status(s: Status) -> &'static str {
    of("status", s)
}

/// What somebody is in a record. Agents write it in English words; what is not in the file stays as it is.
pub fn role_in_record(role: &str) -> String {
    if let Some(known) = lookup("roles", role) {
        return known.to_owned();
    }
    // `godmother's husband`
    let both = role.split_once("'s ").and_then(|(whose, who)| {
        let (whose, who) = (lookup("roles_of", whose)?, lookup("roles", who)?);
        Some(phrase!("role_of", whose, who))
    });
    both.unwrap_or_else(|| role.to_owned())
}

/// Where a letter stands, with the dates.
pub fn letter(
    status: RequestStatus,
    sent: Option<HistoricalDate>,
    answered: Option<HistoricalDate>,
) -> String {
    let on = |bare: &str, dated: &str, day: Option<HistoricalDate>| match day {
        Some(day) => fill(dated, &[("date", &date(day))]),
        None => get(bare).to_owned(),
    };
    match status {
        RequestStatus::Draft => get("letter.draft").to_owned(),
        RequestStatus::Waiting => on("letter.waiting", "letter.waiting_since", sent),
        RequestStatus::Answered => on("letter.answered", "letter.answered_on", answered),
        RequestStatus::Closed => on("letter.closed", "letter.closed_since", sent),
    }
}

/// `Anna Malá (married name)`.
pub fn named(name: &str, kind: NameType) -> String {
    format!("{name} ({})", name_type(kind))
}

/// `no. 14`; names of houses and streets as they are.
pub fn house(house: &str) -> String {
    if house.starts_with(|c: char| c.is_ascii_digit()) {
        phrase!("house", house)
    } else {
        house.to_owned()
    }
}

/// Who may see something; `None` if everybody may.
pub fn audience(groups: Option<&[String]>) -> Option<String> {
    Some(match groups? {
        [] => phrase!("only_owner"),
        [group] if group == FAMILY => phrase!("only_family"),
        [group] if group == PUBLIC => phrase!("for_everybody"),
        groups => {
            let groups = groups.join(", ");
            phrase!("only_for", groups)
        }
    })
}

/// What was chosen for the website.
pub fn published(title: &str, choice: &str) -> String {
    phrase!("published", title, choice)
}

/// What stands before and after the name of whatever keeps something from the website.
pub fn hidden_with() -> [String; 2] {
    let what = '\0';
    let text = phrase!("hidden_with", what);
    let (before, after) = text.split_once(what).unwrap_or((&text, ""));
    [before.to_owned(), after.to_owned()]
}

/// Name of a language by its code; the code itself if it is a rare one.
pub fn language(code: &str) -> &str {
    lookup("languages", code).unwrap_or(code)
}

pub fn in_language(what: &str, code: &str) -> String {
    if code.is_empty() {
        what.to_owned()
    } else {
        format!("{what}, {}", language(code))
    }
}

pub fn translation(code: &str) -> String {
    let language = language(code);
    phrase!("translation", language)
}

/// The date as written, when it had to be worked out.
pub fn as_written(date: &str) -> String {
    phrase!("as_written", date)
}

/// `Jan Novák: born`.
pub fn claim_of(name: &str, kind: ClaimKind) -> String {
    format!("{name}: {}", claim(kind).to_lowercase())
}

/// `scans 209–221, 225`.
pub fn scans(ranges: &[[u32; 2]]) -> String {
    let one = |[a, b]: &[u32; 2]| {
        if a == b {
            a.to_string()
        } else {
            format!("{a}–{b}")
        }
    };
    let list = ranges.iter().map(one).collect::<Vec<_>>().join(", ");
    let several = ranges.len() > 1 || ranges.iter().any(|[a, b]| a != b);
    count(
        "phrases.scans",
        if several { 2 } else { 1 },
        &[("list", &list)],
    )
}

/// Under the list of a search that shows only some of what it found.
pub fn found(shown: usize, all: usize) -> String {
    match all {
        0 => word::no_match().to_owned(),
        _ if shown < all => phrase!("some_found", shown, all),
        _ => count("phrases.all_found", all, &[]),
    }
}

pub fn more(n: usize) -> String {
    count("phrases.more", n, &[])
}

pub fn kind(kind: Kind) -> &'static str {
    of("kind", kind)
}

pub fn removed(id: Id) -> String {
    let kind = kind(id.kind);
    phrase!("removed", kind)
}

pub fn searched_for(what: &str) -> String {
    phrase!("searched_for", what)
}

/// Before the name of whom it happened to.
pub fn happened(kind: ClaimKind) -> &'static str {
    of("happened", kind)
}

pub fn kilometres(n: f64) -> String {
    phrase!("kilometres", n)
}

pub fn gallery_part(part: Part) -> &'static str {
    get(match part {
        Part::Photos => "gallery.photos",
        Part::Births => "gallery.births",
        Part::Marriages => "gallery.marriages",
        Part::Deaths => "gallery.deaths",
        Part::OtherRecords => "gallery.other_records",
        Part::Documents => "gallery.documents",
    })
}

pub fn sources_that_are(q: Quality) -> &'static str {
    of("sources_that_are", q)
}

/// How many people the poster shows, how far back they go, and the years they lived in.
pub fn family_in_numbers(
    ancestors: usize,
    generations: usize,
    years: Option<(i32, i32)>,
) -> String {
    let ancestors = count("phrases.poster_ancestors", ancestors, &[]);
    let generations = count("phrases.poster_generations", generations, &[]);
    let numbers = phrase!("family_in_numbers", ancestors, generations);
    match years {
        Some((first, last)) if first != last => format!("{numbers}, {first}–{last}"),
        _ => numbers,
    }
}

/// The smallest paper on which everything can be read, as the 3 of A3.
pub fn reads_well(sheet: u32) -> String {
    phrase!("reads_well", sheet)
}

pub fn records_read(n: usize) -> String {
    count("phrases.records_read", n, &[])
}

pub fn scans_kept(n: usize) -> String {
    count("phrases.scans_kept", n, &[])
}

/// Searches that found nothing.
pub fn in_vain(n: usize) -> String {
    count("phrases.in_vain", n, &[])
}

pub fn show_all(n: usize) -> String {
    phrase!("show_all", n)
}

pub fn open_questions(n: usize) -> String {
    count("phrases.open_questions", n, &[])
}

pub fn suggestions(n: usize) -> String {
    count("phrases.suggestions", n, &[])
}

/// Said before the reason.
pub fn suggests(who: &Actor) -> String {
    let who = actor(who);
    phrase!("suggests", who)
}

/// Said after the name of an agent; the thing it works on follows if it is known.
pub fn doing(act: Act, scans: Option<(u32, u32)>, about: bool) -> String {
    let path = match (act, scans, about) {
        (Act::Reading, Some(_), _) => "doing.reading_scan",
        (Act::Fetching, Some(_), _) => "doing.fetching_scan",
        (Act::Reading, ..) => "doing.reading",
        (Act::Fetching, ..) => "doing.fetching",
        (Act::Searching, ..) => "doing.searching",
        (Act::Writing, _, true) => "doing.writing_about",
        (Act::Writing, _, false) => "doing.writing",
    };
    let scan = match scans {
        Some((first, last)) if first != last => format!("{first}–{last}"),
        Some((scan, _)) => scan.to_string(),
        None => String::new(),
    };
    fill(path, &[("scan", &scan)])
}

pub fn just_changed(who: &str, reason: &str) -> String {
    format!("{who}: {reason}")
}

/// Who did something, as people say it.
pub fn actor(actor: &Actor) -> String {
    if actor.kind == ActorKind::Human && actor.name == ActorKind::Human.as_str() {
        phrase!("you")
    } else {
        actor.name.clone()
    }
}

pub fn conflict(who: &str, reason: &str) -> String {
    phrase!("conflict", who, reason)
}

pub fn edit(name: &str) -> String {
    phrase!("edit", name)
}

pub fn edit_link(name: &str) -> String {
    phrase!("edit_link", name)
}

pub fn sex(sex: Sex) -> &'static str {
    of("sex", sex)
}

pub fn living(living: Option<bool>) -> &'static str {
    get(match living {
        None => "living.unknown",
        Some(true) => "living.yes",
        Some(false) => "living.no",
    })
}

pub fn parentage_option(p: Parentage) -> &'static str {
    of("parentage_option", p)
}

pub fn married(married: bool) -> &'static str {
    get(if married { "married.yes" } else { "married.no" })
}

/// What the free text of a fact is called; `None` where there is usually nothing more to say.
pub fn value_label(kind: ClaimKind, filled: bool) -> Option<&'static str> {
    Some(match kind {
        ClaimKind::Name
        | ClaimKind::Occupation
        | ClaimKind::Military
        | ClaimKind::Event
        | ClaimKind::Death => of("value", kind),
        _ if filled => get("value.other"),
        _ => return None,
    })
}

pub fn name_type(kind: NameType) -> &'static str {
    of("name_type", kind)
}

/// `Birth of Jan Novák`.
pub fn fact_of(kind: ClaimKind, name: &str) -> String {
    fill(&format!("fact.{}", code(kind)), &[("name", &name)])
}

/// The command that connects an agent, which works as it is wherever it is typed; without the places of
/// program and project, the one for the folder of the project.
pub fn connect_command(places: Option<(&str, &str)>) -> String {
    places.map_or_else(
        || "claude mcp add pramen -- pramen mcp".to_owned(),
        |(program, project)| {
            format!(
                "claude mcp add pramen -- {} --project {} mcp",
                quoted(program),
                quoted(project)
            )
        },
    )
}

/// A path as one word for the shell.
fn quoted(path: &str) -> String {
    let harmless = |c: char| c.is_alphanumeric() || "/._-".contains(c);
    if !path.is_empty() && path.chars().all(harmless) {
        path.to_owned()
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

pub fn entered(people: usize) -> String {
    count("phrases.entered", people, &[])
}

pub fn first_question(name: &str) -> String {
    phrase!("first_question", name)
}

pub fn asked(question: &str) -> String {
    phrase!("asked", question)
}

pub fn answered(question: &str) -> String {
    phrase!("answered", question)
}

pub fn given_up(question: &str) -> String {
    phrase!("given_up", question)
}

pub fn opened_again(question: &str) -> String {
    phrase!("opened_again", question)
}

pub fn photo_of(name: &str) -> String {
    phrase!("photo_of", name)
}

pub fn described(title: &str) -> String {
    phrase!("described", title)
}

pub fn marked(title: &str) -> String {
    phrase!("marked", title)
}

pub fn wrote(title: &str) -> String {
    phrase!("wrote", title)
}

pub fn read_again(title: &str) -> String {
    phrase!("read_again", title)
}

pub fn added(what: &str) -> String {
    phrase!("added", what)
}

pub fn corrected(what: &str) -> String {
    phrase!("corrected", what)
}

pub fn removed_fact(what: &str) -> String {
    phrase!("removed_fact", what)
}

pub fn undo_refused(why: &str) -> String {
    phrase!("undo_refused", why)
}

pub fn delete_person(name: &str) -> String {
    phrase!("delete_person", name)
}

pub fn deleted(name: &str) -> String {
    phrase!("deleted", name)
}

pub fn start_here(name: &str) -> String {
    phrase!("start_here", name)
}

pub fn sibling_needs_parent(name: &str) -> String {
    phrase!("sibling_needs_parent", name)
}

pub fn new_place(name: &str) -> String {
    phrase!("new_place", name)
}

pub fn new_source(title: &str) -> String {
    phrase!("new_source", title)
}

pub fn new_person(name: &str) -> String {
    phrase!("new_person", name)
}

pub fn title_left_empty(title: &str) -> String {
    phrase!("title_left_empty", title)
}

pub fn take_out(what: &str) -> String {
    phrase!("take_out", what)
}

pub fn same_as(name: &str) -> String {
    phrase!("same_as", name)
}

pub fn uploading(left: usize) -> String {
    count("phrases.uploading", left, &[])
}

pub fn uploaded(n: usize) -> String {
    count("phrases.uploaded", n, &[])
}

/// A sentence about a new relative, see `relative` in the files.
fn about_relative(role: Role, what: &str, gaps: &[(&str, &dyn std::fmt::Display)]) -> String {
    let role = match role {
        Role::Father => "father",
        Role::Mother => "mother",
        Role::Partner => "partner",
        Role::Child => "child",
        Role::Sibling => "sibling",
    };
    fill(&format!("relative.{role}.{what}"), gaps)
}

/// On a button; whose is clear from where it stands.
pub fn add_role(role: Role) -> String {
    about_relative(role, "button", &[])
}

pub fn add_relative(role: Role, name: &str) -> String {
    about_relative(role, "add", &[("name", &name)])
}

pub fn added_relative(who: &str, role: Role, of: &str) -> String {
    about_relative(role, "added", &[("who", &who), ("of", &of)])
}

pub fn already_parent(parent: &str, role: Role) -> String {
    about_relative(role, "already", &[("parent", &parent)])
}

pub fn joined(from: &str, into: &str) -> String {
    phrase!("joined", from, into)
}

/// `later` is the change that stands on top.
pub fn cannot_undo(later: Option<&str>) -> String {
    match later {
        Some(later) => phrase!("cannot_undo_before", later),
        None => phrase!("cannot_undo"),
    }
}

/// What disappears together with a person.
pub fn goes_too(facts: usize, relatives: &str) -> String {
    let mut goes = Vec::new();
    if facts > 0 {
        goes.push(count("phrases.facts", facts, &[]));
    }
    if !relatives.is_empty() {
        goes.push(phrase!("links_to", relatives));
    }
    if goes.is_empty() {
        return phrase!("nothing_goes");
    }
    let what = goes.join(word::and());
    phrase!("goes_too", what)
}

/// Entries that only point to a deleted person.
pub fn stays(n: usize) -> String {
    count("phrases.stays", n, &[])
}

pub fn starts_the_tree(name: &str) -> String {
    let start_here = word::start_here();
    phrase!("starts_the_tree", name, start_here)
}

pub fn named_in_stories(name: &str, stories: &str) -> String {
    phrase!("named_in_stories", name, stories)
}

/// `Birth of Jan Novák`, for a record nobody gave a title.
pub fn record_about(kind: RecordKind, name: &str) -> String {
    let path = match kind {
        RecordKind::Birth => "record_about.birth",
        RecordKind::Marriage => "record_about.marriage",
        RecordKind::Death => "record_about.death",
        _ => "record_about.other",
    };
    fill(path, &[("name", &name), ("record", &record(kind))])
}

pub fn add_record_for(fact: &str) -> String {
    let no_record = word::no_record();
    phrase!("add_record_for", fact, no_record)
}

/// Beside how sure something is, on the fold that hides the rest.
pub fn rests_on(records: usize, note: &str) -> String {
    match records {
        0 => note.trim().to_owned(),
        n => count("phrases.rests_on", n, &[]),
    }
}

/// Both as name, dates and number of facts.
pub fn same_person(from: &(String, String, usize), into: &(String, String, usize)) -> String {
    let one = |(name, dates, facts): &(String, String, usize)| {
        let who = if dates.is_empty() {
            name.clone()
        } else {
            format!("{name}, {dates}")
        };
        count("phrases.one_person", *facts, &[("who", &who)])
    };
    let (from, into) = (one(from), one(into));
    phrase!("same_person", from, into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_stays_one_word_in_the_shell() {
        assert_eq!(
            connect_command(Some(("/usr/bin/pramen", "/home/a/our family; it's"))),
            r"claude mcp add pramen -- /usr/bin/pramen --project '/home/a/our family; it'\''s' mcp"
        );
    }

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
        assert_eq!(
            years(day("about 1740-03"), day("1801-05-02")).replace('\u{a0}', " "),
            "c. 1740 – 1801"
        );
    }

    #[test]
    fn dates_follow_the_language() {
        crate::language::speak(crate::language::known("cs").unwrap());
        let shown = |s: &str| date(s.parse().unwrap()).replace('\u{a0}', " ");
        assert_eq!(shown("1812-10-19"), "19. 10. 1812");
        assert_eq!(shown("about 1706-09"), "asi září 1706");
        assert_eq!(ancestor(3, Sex::Female), "prababička");
        assert_eq!(role_in_record("bride"), "nevěsta");
        assert_eq!(role_in_record("godmother's husband"), "manžel kmotry");
        assert_eq!(role_in_record("miller"), "miller");
    }

    #[test]
    fn distant_ancestors_are_counted() {
        assert_eq!(ancestor(2, Sex::Female), "grandmother");
        assert_eq!(ancestor(5, Sex::Male), "3× great-grandfather");
        assert_eq!(generation(5), "3× great-grandparents");
    }
}
