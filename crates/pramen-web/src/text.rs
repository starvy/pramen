//! Every word the interface says, in one place, so that it can be translated.

use pramen_core::{
    Actor, ActorKind, HistoricalDate, Id, Kind,
    date::PartialDate,
    model::{
        Certainty, ClaimKind, NameType, Outcome, Parentage, Quality, RecordKind, RequestStatus,
        Sex, Status,
    },
    reading::Difference,
};

use crate::{api::Act, chart::Relation, edit::Role, gallery::Part};

pub const LOADING: &str = "Opening the project…";
pub const LOAD_FAILED: &str = "The project could not be loaded. Is `pramen serve` running?";
pub const RETRY: &str = "Try again";
pub const OFFLINE: &str = "Not connected. Changes will appear once the server is back.";

pub const TREE: &str = "Tree";
pub const STORIES: &str = "Stories";
pub const GALLERY: &str = "Gallery";
pub const MAP: &str = "Map";
pub const MAP_LABEL: &str = "Where the family lived. Drag to move, scroll to zoom, space to play.";
pub const NO_WAYS: &str = "Nobody is on the map yet";
pub const NO_WAYS_HELP: &str =
    "People appear here once something about them has a year and a place with a point on the map.";
pub const NO_LAND: &str = "Put the land under the map";
pub const LAND_TOO_SMALL: &str = "Some places lie outside the land";
pub const NO_LAND_HELP: &str = "Hills, rivers and towns are downloaded once and stay in the folder of the project. Two public services learn the region, but no names and no places.";
pub const DRAW_LAND: &str = "Download the land";
pub const DRAWING_LAND: &str = "Drawing, this takes a minute or two…";
pub const NO_RIVERS: &str =
    "The hills are here, but the service for rivers and towns did not answer. Try again later.";
pub const MAP_CREDIT: &str = "Heights: Terrain Tiles. Rivers and towns: ";
pub const FOLLOW: &str = "Follow the family";
pub const WHOLE_MAP: &str = "All places";
pub const UNPLACED: &str = "Without a point on the map";
pub const PLAY: &str = "Play";
pub const PAUSE: &str = "Pause";
pub const YEAR: &str = "Year";
pub const AND: &str = " and ";
pub const QUESTIONS: &str = "Questions";
pub const RESEARCH: &str = "Research";
pub const HISTORY: &str = "History";
pub const SECTIONS: &str = "Sections";

pub const SEARCH: &str = "Find";
pub const SEARCH_HINT: &str =
    "A name in any spelling, a year, or words from a record, source, place or story";
pub const NO_MATCH: &str = "Nothing with these words.";

pub const TREE_LABEL: &str = "Ancestors. Drag to move, scroll to zoom.";
pub const NO_ROOT: &str = "No starting person yet";
pub const NO_ROOT_HELP: &str =
    "Find somebody by name above, open them, and choose “Always start the tree here”.";
pub const ZOOM_IN: &str = "Zoom in";
pub const ZOOM_OUT: &str = "Zoom out";
pub const SHOW_GAPS: &str = "Show where parents are missing";
pub const RESET: &str = "Back to the start";
pub const CENTRE: &str = "Put in the centre of the tree";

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
pub const NO_RECORD: &str = "no record yet";
pub const NO_RECORD_HELP: &str = "Nothing proves this so far";
pub const TO_CHECK: &str = "Worth checking";

pub const NO_PICTURES: &str = "No photographs, documents or images of records yet. A photograph is added on the page of a person.";
pub const SHOW: &str = "Show";
pub const EVERYTHING: &str = "Everything";
pub const NARROW: &str = "Words in the title";
pub const CHAPTERS: &str = "Chapters";
pub const LOOK_CLOSER: &str = "Look closer";
pub const PAGE_LABEL: &str = "The page. Drag to move, scroll to zoom.";
pub const THE_ENTRY: &str = "The entry";
pub const WORDS_BESIDE: &str = "What it says";
pub const PREVIOUS: &str = "Previous";
pub const NEXT_ONE: &str = "Next";
pub const TRANSCRIPTION: &str = "As written";
pub const SUMMARY: &str = "In plain words";
pub const DOUBTS: &str = "Doubts";
pub const READ_DIFFERENTLY: &str = "Two readings differ";
pub const DECIDE: &str = "Look again and decide";
pub const WHICH_IS_RIGHT: &str = "Which reading is right?";
pub const KEEP_ALL: &str = "Keep the first everywhere";
pub const TAKE_ALL: &str = "Take the other everywhere";
pub const DECIDE_ALL: &str = "There is still a place to decide.";
pub const WILL_READ: &str = "Then it reads";
pub const WRITE_IT: &str = "Neither: correct the text";
pub const LOOKED_AGAIN: &str = "I looked again: the text is right as it stands here";

pub fn read_differently(by: &str) -> String {
    match by {
        "" => "Read differently by a second reader".to_owned(),
        by => format!("Read differently by {by}"),
    }
}

/// Where two readings differ, as a question.
pub fn after_word(word: &str) -> String {
    match word {
        "" => "At the beginning".to_owned(),
        word => format!("After “{word}”"),
    }
}

/// The two answers: what the text says, and what the other reader saw.
pub fn readings(d: &Difference) -> [String; 2] {
    let choice = |what: &str, words: &str| match words {
        "" => "Leave it out".to_owned(),
        words => format!("{what} “{words}”"),
    };
    [choice("Keep", &d.first), choice("Take", &d.second)]
}

pub fn settled(title: &str) -> String {
    format!("Readings of “{title}” compared")
}

/// One place where two readings of an entry differ.
pub fn difference(d: &Difference) -> String {
    let shown = |words: &str| match words {
        "" => "nothing".to_owned(),
        words => format!("“{words}”"),
    };
    let place = match d.after.as_str() {
        "" => String::new(),
        word => format!(", after “{word}”"),
    };
    format!("{} or {}{place}", shown(&d.first), shown(&d.second))
}
pub const OPEN_SOURCE: &str = "Open in the archive";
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
pub const ASK: &str = "Ask a question";
pub const WHAT_TO_FIND: &str = "What do you want to find out?";
pub const WHAT_TO_FIND_HELP: &str =
    "One thing at a time, such as “Who were the parents of Petr Novák?”";
pub const NEEDS_QUESTION: &str = "Write the question first.";
pub const ABOUT_WHOM: &str = "About whom?";
pub const WHAT_IS_KNOWN: &str = "What is known, and what does not fit?";
pub const RECORDS_FOR: &str = "Records that speak for it";
pub const RECORDS_AGAINST: &str = "Records that speak against it";
pub const NEXT_HELP: &str = "One step on each line, the best one first.";
pub const ANSWER_IT: &str = "Answer it";
pub const ANSWER_HELP: &str = "What you found, and why you are sure enough to stop looking.";
pub const NEEDS_ANSWER: &str = "Write the answer first.";
pub const OLD_ANSWER: &str = "Earlier answer";
pub const GIVE_UP: &str = "Give up";
pub const OPEN_AGAIN: &str = "Open again";
pub const NOTHING_YET: &str = "Nothing yet";
pub const LETTERS: &str = "Letters";
pub const LETTER: &str = "The letter";
pub const REPLY: &str = "The answer";
pub const ABOUT: &str = "About";

pub const NO_HISTORY: &str = "Nothing has been changed yet.";
pub const AT_WORK: &str = "Agents at work";
pub const HISTORY_HELP: &str =
    "Everything that was changed, by whom and why. All of it can be taken back.";
pub const SUGGESTIONS: &str = "Suggested by agents";
pub const SUGGESTIONS_HELP: &str = "These would change what a person wrote, so nothing has happened yet. Each stands beside the words it is about.";
pub const SHOW_MORE: &str = "What exactly?";
pub const SHOW_LESS: &str = "Less";
pub const TAKEN_BACK: &str = "taken back";
pub const ACCEPT: &str = "Use this";
pub const DECLINE: &str = "Keep mine";
pub const ACCEPTED: &str = "Changed as suggested.";
pub const DECLINED: &str = "Kept as it was.";
pub const DOES_NOT_FIT: &str =
    "What this wanted to change is different or gone now, so it can only be put away.";
pub const SUGGESTION_MOVED: &str =
    "This has just been changed by somebody else. Look at the suggestion again.";
pub const NEW: &str = "new";
pub const REMOVED: &str = "removed";
pub const NOTHING: &str = "nothing";

pub const EDIT: &str = "Edit";
pub const SAVE: &str = "Save";
pub const ADD: &str = "Add";
pub const CANCEL: &str = "Cancel";
pub const REMOVE: &str = "Remove";
pub const UNDO: &str = "Undo";
pub const UNDONE: &str = "Taken back.";
pub const NOT_SENT: &str =
    "Not saved, because there is no connection. What you typed is still here.";
pub const NOT_SIGNED_IN: &str =
    "This browser is not signed in. Open the link that `pramen serve` printed when it started.";
pub const SIGNED_OUT: &str = "This browser is no longer signed in. Open the link that `pramen serve` printed; what you typed is still here.";
pub const CONFLICT: &str = "Somebody else changed this while you were editing it.";
pub const CONFLICT_HELP: &str =
    "Nothing of yours is lost. You can still save it; the other change stays in the history.";
pub const KEEP_MINE: &str = "Save mine";
pub const TAKE_THEIRS: &str = "Keep theirs";

pub const NAME: &str = "Name";
pub const NAME_HELP: &str =
    "The usual spelling. Other spellings found in records are kept beside it.";
pub const GIVEN: &str = "First names";
pub const SURNAME: &str = "Surname";
pub const SEX: &str = "Sex";
pub const LIVING: &str = "Living";
pub const NOTE: &str = "Note";
pub const NOT_KNOWN: &str = "not known";
pub const NEEDS_NAME: &str = "Write a name first.";
pub const PARENTAGE: &str = "Parent and child";

pub const WHAT: &str = "What";
pub const WITH: &str = "With";
pub const DATE: &str = "Date";
pub const DATE_EXAMPLE: &str = "12 March 1931";
/// Where the field is narrow.
pub const YEAR_EXAMPLE: &str = "1931";
pub const DATE_FORMS: &str =
    "Write 12 March 1931, March 1931, 1931, about 1768, before 1650, after 1700 or 1910-1915.";
pub const DATE_UNREADABLE: &str = "The date cannot be read yet. See the examples under it.";
pub const HOUSE: &str = "House";
pub const NAME_KIND: &str = "Kind of name";
pub const ADD_FACT: &str = "Add a fact";
pub const NEEDS_VALUE: &str = "Say what it is first.";
pub const NEEDS_PARTNER: &str =
    "Choose whom. Somebody who is not in the tree yet can be added as a partner.";

pub const TITLE: &str = "Title";
pub const NEEDS_TITLE: &str = "Give it a title first.";
pub const RIGHTS_FROM: &str = "Where it comes from and who may use it";
pub const ADD_PHOTOS: &str = "Drop photographs or documents here, or choose them";
pub const WHO_IS_ON_IT: &str = "Who is on it?";
pub const WHO_IS_THIS: &str = "Who is this?";
pub const DRAW_HELP: &str =
    "Draw a box around a face, then say who it is. Without a box, somebody is just on the picture.";
pub const NAME_THE_BOX: &str =
    "Say who is in the box you have drawn, or click the picture to drop it.";

pub const WRITE_STORY: &str = "Write a story";
pub const STORY_TEXT: &str = "Story";
pub const NEEDS_STORY: &str = "A story needs a title and some text.";
pub const MARKDOWN_HELP: &str =
    "An empty line starts a paragraph, ## a heading, **bold**, *italic*, - a list.";
pub const CITE: &str = "Name a person, a record or a picture (or type @ in the text)";
pub const PREVIEW: &str = "How it will read";
pub const DRAFT_BACK: &str = "This is what you wrote before and had not saved.";
pub const STILL_RIGHT: &str = "The story is still right";
pub const LEAVE: &str = "What you typed is not saved yet. Leave it?";

pub const WELCOME: &str = "Start with what you know";
pub const WELCOME_HELP: &str = "You, your parents and your grandparents. Names are enough, a year of birth helps, and whatever you do not know stays empty.";
pub const FIRST_FAMILY: &str = "Your family";
/// In the order of `edit::family`.
pub const ME_AND_MINE: [&str; 7] = [
    "You",
    "Father",
    "Mother",
    "Father’s father",
    "Father’s mother",
    "Mother’s father",
    "Mother’s mother",
];
pub const FIRST_ENTRY: &str = "The family I know by heart";
pub const NAME_THE_DATE: &str = "There is a date without a name.";
pub const FAMILY_HAS_GAP: &str =
    "Start with yourself. For grandparents, write the parent between you and them as well.";
pub const INTERVIEW: &str = "Or let your agent ask you";
pub const INTERVIEW_HELP: &str = "An AI agent can ask you question by question and write down your answers. You see here what it enters, and can take back any of it.";
pub const CONNECT: &str = "Once, for Claude Code, in a terminal in the folder of this project:";
pub const THEN_SAY: &str = "Then start the agent there and tell it:";
pub const INTERVIEW_ME: &str = "Interview me about my family with pramen. Ask one question at a time, begin with me, my parents and grandparents, and write down what I say as from memory.";
pub const COPY: &str = "Copy";
pub const COPIED: &str = "Copied";
pub const QUESTION_HELP: &str =
    "Here is a question to start with. Keep it, and agents find it under Questions.";
pub const KEEP_QUESTION: &str = "Ask this";
pub const SHOW_TREE: &str = "Not now, show the tree";

pub const HOW_SURE: &str = "How sure are you?";
pub const CERTAIN_NEEDS_RECORD: &str =
    "“Certain” needs a record. Until there is one, this stays marked as unproven.";
pub const HOW_KNOWN: &str = "How do you know?";
pub const FROM_MEMORY: &str = "From memory";
pub const NEEDS_REASON: &str =
    "Say how you know it, even if it is only “from memory”, or choose a record.";
pub const ADD_RECORD: &str = "Records it rests on";
pub const ALREADY_HERE: &str = "Already in the project";

pub const RECORD: &str = "Add a record";
pub const WHERE_WRITTEN: &str = "Where is it written?";
pub const WHERE_WRITTEN_HELP: &str = "The register, book, newspaper or box of letters it comes from, such as “Births in Lhota 1890–1910”. Somebody who tells you something is a source too.";
pub const NEEDS_SOURCE: &str = "Say where it is written first.";
pub const ARCHIVE: &str = "Archive or owner";
pub const SHELF_MARK: &str = "Shelf mark";
pub const QUALITY: &str = "How close is it?";
pub const YEARS_COVERED: &str = "Years it covers";
pub const YEARS_EXAMPLE: &str = "1890-1910";
pub const PLACES_COVERED: &str = "Places it covers";
pub const ADDRESS: &str = "Address on the web";
pub const WHO_MAY_USE: &str = "Who may use its pictures";
pub const KIND_OF_RECORD: &str = "Kind of record";
pub const DATE_WRITTEN: &str = "Date as written there";
pub const PAGE: &str = "Page";
pub const ENTRY_PICTURE: &str = "Picture of the entry";
pub const MARK_ENTRY: &str = "Mark the entry on the page";
pub const MARK_ENTRY_HELP: &str =
    "Draw a box around the entry. Only that part is then shown with the record.";
pub const MARK_DONE: &str = "Done";
pub const SHOW_ALL_OF_IT: &str = "Show the whole page instead";
pub const ADD_PICTURE: &str = "Drop a picture or document here, or choose it";
pub const WORD_FOR_WORD: &str = "Text, word for word";
pub const WORD_FOR_WORD_HELP: &str =
    "In its own spelling. (?) after a doubtful word, […] for what cannot be read.";
pub const LANGUAGE: &str = "Language";
pub const NAMED_HELP: &str =
    "Also witnesses, godparents and neighbours, even if you do not know them yet.";
pub const NAME_WRITTEN: &str = "Name as written";
pub const ROLE_WRITTEN: &str = "Role, such as father";
pub const WHO_IN_TREE: &str = "Who that is in the tree";
pub const DETAIL_WRITTEN: &str = "Age, work, home";
pub const TAKE_OUT: &str = "Take out";
pub const NAME_ANOTHER: &str = "Name somebody else";
pub const NEEDS_WRITTEN_NAME: &str =
    "Somebody named in it has no name yet. Write it, or take them out.";
pub const PROVES: &str = "What does it prove?";
pub const HOW_SURE_NOW: &str = "How sure is that now?";
pub const LEAVE_AS_IS: &str = "as before";
pub const MORE_FIELDS: &str = "Language, plain words, doubts, address";

pub const BORN: &str = "Born";
pub const BORN_IN: &str = "Born in";
pub const DIED: &str = "Died";
pub const OTHER_PARENT: &str = "Other parent";
pub const SHARED_PARENTS: &str = "Parents they share";
pub const NEEDS_SHARED_PARENT: &str = "Choose at least one parent they share.";
pub const TOGETHER: &str = "Together";
pub const WEDDING: &str = "Married on";
pub const ADD_RELATIVE: &str = "Add a relative";

pub const SAME: &str = "This is the same person as…";
pub const JOIN: &str = "Join them";
pub const OTHER_ENTRY: &str = "The other entry";
pub const SAME_ENTRY: &str = "That is this very entry.";
pub const RELATED: &str = "These two are entered as relatives of each other. If they are one person, remove that link first.";
pub const CHOOSE_PERSON: &str = "Choose somebody from the list.";
pub const DELETE: &str = "Delete";
pub const DELETE_PERSON: &str = "Delete this person";
pub const DELETE_HELP: &str = "Undo brings everything back.";
pub const ERASE_HELP: &str = "What is deleted stays in the history. To erase somebody for good, use `pramen erase` in a terminal.";
pub const CHOOSE_OR_CLEAR: &str = "Something was typed into a search field but not chosen from its list. Choose it, or clear the field.";
pub const START_HERE: &str = "Always start the tree here";

/// Fields that say something to a reader, in the order they are read.
pub const FIELDS: [(&str, &str); 52] = [
    ("title", "Title"),
    ("name", "Name"),
    ("given", GIVEN),
    ("surname", SURNAME),
    ("variants", "Other spellings"),
    ("sought", "Looked for"),
    ("outcome", "Result"),
    ("sex", SEX),
    ("living", LIVING),
    ("person", "Person"),
    ("kind", "Kind"),
    ("other", WITH),
    ("parentage", PARENTAGE),
    ("name_type", NAME_KIND),
    ("value", "Text"),
    ("date", DATE),
    ("date_text", "Date as written"),
    ("place", PLACE),
    ("places", "Places"),
    ("within", "Part of"),
    ("at", "On the map"),
    ("house", HOUSE),
    ("certainty", "How sure"),
    ("status", "State"),
    ("to", "To"),
    ("sent", "Sent"),
    ("answered", "Answered"),
    ("text", "Text"),
    ("answer", "Answer"),
    ("next", "Next steps"),
    ("question", "Question"),
    ("source", "Source"),
    ("quality", "Quality"),
    ("repository", "Archive"),
    ("call_number", "Shelf mark"),
    ("page", "Page"),
    ("parts", "Pictures"),
    ("scans", "Scans"),
    ("url", "Address"),
    ("transcription", "Transcription"),
    ("readings", "Second reading"),
    ("translations", "Translation"),
    ("summary", "Summary"),
    ("people", "People"),
    ("persons", "People"),
    ("for", FOR),
    ("against", AGAINST),
    ("doubts", "Doubts"),
    ("records", "Records"),
    ("files", "Files"),
    ("rights", "Rights"),
    ("note", NOTE),
];

/// Words before a date and the form of the core they stand for, longer ones first.
pub const DATE_WORDS: [(&str, &str); 14] = [
    ("about", "about "),
    ("around", "about "),
    ("circa", "about "),
    ("abt", "about "),
    ("ca", "about "),
    ("c", "about "),
    ("~", "about "),
    ("before", "before "),
    ("until", "before "),
    ("<", "before "),
    ("after", "after "),
    ("since", "after "),
    (">", "after "),
    ("in", ""),
];
/// `between … and …`
pub const BETWEEN: (&str, &str) = ("between ", " and ");

/// A month by its name or the beginning of it.
pub fn month(word: &str) -> Option<u8> {
    let word = word.to_lowercase();
    let found = MONTHS
        .iter()
        .position(|m| word.len() > 2 && m.to_lowercase().starts_with(&word))
        .or_else(|| (word == "sept").then_some(8))?;
    u8::try_from(found + 1).ok()
}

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

pub fn uncertain_link(c: Certainty) -> String {
    format!("Link not certain: {}", certainty(c))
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
    format!("{name} ({})", name_type(kind))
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

/// Under the list of a search that shows only some of what it found.
pub fn found(shown: usize, all: usize) -> String {
    match all {
        0 => NO_MATCH.into(),
        _ if shown < all => format!("{shown} of {all}"),
        _ => format!("{all} found"),
    }
}

pub fn more(n: usize) -> String {
    format!("and {n} more")
}

pub const fn kind(kind: Kind) -> &'static str {
    match kind {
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
    }
}

pub fn removed(id: Id) -> String {
    format!("removed {}", kind(id.kind))
}

pub fn searched_for(what: &str) -> String {
    format!("Search for {what}")
}

/// Before the name of whom it happened to.
pub const fn happened(kind: ClaimKind) -> &'static str {
    match kind {
        ClaimKind::Birth => "Born:",
        ClaimKind::Marriage => "Married:",
        _ => "Died:",
    }
}

pub fn kilometres(n: f64) -> String {
    format!("{n} km")
}

pub const fn gallery_part(part: Part) -> &'static str {
    match part {
        Part::Photos => "Pictures",
        Part::Births => "Births and baptisms",
        Part::Marriages => "Marriages",
        Part::Deaths => "Deaths",
        Part::OtherRecords => "Other records",
        Part::Documents => "Documents",
    }
}

pub fn open_questions(n: usize) -> String {
    format!("{n} open")
}

pub fn suggestions(n: usize) -> String {
    match n {
        1 => "one suggestion".to_owned(),
        n => format!("{n} suggestions"),
    }
}

/// Said before the reason.
pub fn suggests(who: &Actor) -> String {
    format!("{} suggests:", actor(who))
}

/// Said after the name of an agent; the thing it works on follows if it is known.
pub fn doing(act: Act, scan: Option<u32>, about: bool) -> String {
    match (act, scan, about) {
        (Act::Reading, Some(scan), _) => format!("is reading scan {scan} of"),
        (Act::Fetching, Some(scan), _) => format!("is downloading scan {scan} of"),
        (Act::Reading, _, _) => "is reading".to_owned(),
        (Act::Fetching, _, _) => "is downloading scans".to_owned(),
        (Act::Searching, _, _) => "is searching the project".to_owned(),
        (Act::Writing, _, true) => "has just written about".to_owned(),
        (Act::Writing, _, false) => "has just written something".to_owned(),
    }
}

pub fn just_changed(who: &str, reason: &str) -> String {
    format!("{who}: {reason}")
}

/// Who did something, as people say it.
pub fn actor(actor: &Actor) -> String {
    if actor.kind == ActorKind::Human && actor.name == ActorKind::Human.as_str() {
        "You".to_owned()
    } else {
        actor.name.clone()
    }
}

pub fn conflict(who: &str, reason: &str) -> String {
    format!("Meanwhile this was changed. {who}: “{reason}”.")
}

pub fn edit(name: &str) -> String {
    format!("Edit {name}")
}

pub fn edit_link(name: &str) -> String {
    format!("Edit the link to {name}")
}

pub const fn sex(sex: Sex) -> &'static str {
    match sex {
        Sex::Female => "woman",
        Sex::Male => "man",
        Sex::Unknown => NOT_KNOWN,
    }
}

pub const fn living(living: Option<bool>) -> &'static str {
    match living {
        None => "work it out from the dates",
        Some(true) => "yes",
        Some(false) => "no",
    }
}

pub const fn parentage_option(p: Parentage) -> &'static str {
    match p {
        Parentage::Birth => "by birth",
        Parentage::Adoptive => "by adoption",
        Parentage::Step => "step",
        Parentage::Foster => "foster",
    }
}

pub const fn married(married: bool) -> &'static str {
    if married {
        "married"
    } else {
        "not married, or not known"
    }
}

/// What the free text of a fact is called; `None` where there is usually nothing more to say.
pub const fn value_label(kind: ClaimKind, filled: bool) -> Option<&'static str> {
    Some(match kind {
        ClaimKind::Name => NAME,
        ClaimKind::Occupation => "What work",
        ClaimKind::Military => "Unit or service",
        ClaimKind::Event => "What happened",
        ClaimKind::Death => "Cause",
        _ if filled => "Details",
        _ => return None,
    })
}

pub const fn name_type(kind: NameType) -> &'static str {
    match kind {
        NameType::Birth => "name at birth",
        NameType::Married => "married name",
        NameType::Farm => "name of the farm",
        NameType::Religious => "religious name",
        NameType::Changed => "changed name",
        NameType::Nickname => "nickname",
        NameType::Script => "in another script",
    }
}

/// `birth of Jan Novák`.
pub fn fact_of(kind: ClaimKind, name: &str) -> String {
    let what = match kind {
        ClaimKind::Birth => "birth",
        ClaimKind::Baptism => "baptism",
        ClaimKind::Name => "other name",
        ClaimKind::Marriage => "marriage",
        ClaimKind::Divorce => "divorce",
        ClaimKind::Death => "death",
        ClaimKind::Burial => "burial",
        ClaimKind::Parent => "parent",
        ClaimKind::Partner => "partner",
        ClaimKind::Origin => "origin",
        ClaimKind::Residence => "home",
        ClaimKind::Occupation => "work",
        ClaimKind::Military => "service",
        ClaimKind::Event => "event in the life",
    };
    capital(&format!("{what} of {name}"))
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

// Reasons under which changes of a person are kept in the history.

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
    match people {
        1 => "The first person is in".to_owned(),
        n => format!("{n} people are in"),
    }
}

pub fn first_question(name: &str) -> String {
    format!("Where and when was {name} born, and who were the parents?")
}

pub fn asked(question: &str) -> String {
    format!("Asked: {question}")
}

pub fn answered(question: &str) -> String {
    format!("Answered: {question}")
}

pub fn given_up(question: &str) -> String {
    format!("Given up: {question}")
}

pub fn opened_again(question: &str) -> String {
    format!("Open again: {question}")
}

pub fn photo_of(name: &str) -> String {
    format!("Photograph of {name}")
}

pub fn uploading(left: usize) -> String {
    match left {
        1 => "Storing the last one…".to_owned(),
        n => format!("Storing, {n} to go…"),
    }
}

pub fn uploaded(n: usize) -> String {
    match n {
        1 => "One file added".to_owned(),
        n => format!("{n} files added"),
    }
}

pub fn described(title: &str) -> String {
    format!("“{title}” described")
}

pub fn marked(title: &str) -> String {
    format!("People marked on “{title}”")
}

pub fn wrote(title: &str) -> String {
    format!("Story “{title}” written")
}

pub fn read_again(title: &str) -> String {
    format!("Story “{title}” read again, still right")
}

pub fn added(what: &str) -> String {
    format!("{what} added")
}

pub fn corrected(what: &str) -> String {
    format!("{what} corrected")
}

pub fn removed_fact(what: &str) -> String {
    format!("{what} removed")
}

pub fn added_relative(who: &str, role: Role, of: &str) -> String {
    format!("{who} added as {} of {of}", self::role(role))
}

pub fn joined(from: &str, into: &str) -> String {
    format!("{from} and {into} are one person")
}

/// `later` is the change that stands on top.
pub fn cannot_undo(later: Option<&str>) -> String {
    match later {
        Some(later) => format!(
            "This cannot be taken back alone, because something newer builds on it: “{later}”. Take that back first."
        ),
        None => "This cannot be taken back alone, because something newer builds on it.".to_owned(),
    }
}

pub fn undo_refused(why: &str) -> String {
    format!("This cannot be taken back: {why}")
}

pub fn delete_person(name: &str) -> String {
    format!("Delete {name}?")
}

pub fn deleted(name: &str) -> String {
    format!("{name} deleted")
}

/// What disappears together with a person.
pub fn goes_too(facts: usize, relatives: &str) -> String {
    let facts = match facts {
        0 => None,
        1 => Some("one fact".to_owned()),
        n => Some(format!("{n} facts")),
    };
    let links = (!relatives.is_empty()).then(|| format!("the links to {relatives}"));
    match (facts, links) {
        (None, None) => "Nothing else is known about them.".to_owned(),
        (Some(one), None) | (None, Some(one)) => format!("This goes too: {one}."),
        (Some(facts), Some(links)) => format!("This goes too: {facts} and {links}."),
    }
}

/// Entries that only point to a deleted person.
pub fn stays(n: usize) -> String {
    match n {
        1 => {
            "One record, picture, question or story about them stays, without the link.".to_owned()
        }
        n => format!(
            "{n} records, pictures, questions or stories about them stay, without the link."
        ),
    }
}

pub fn starts_the_tree(name: &str) -> String {
    format!(
        "The tree starts with {name}. Open somebody else and choose “{START_HERE}”, then {name} can be deleted."
    )
}

pub fn named_in_stories(name: &str, stories: &str) -> String {
    format!("{name} is named in a story: {stories}. Change the text there first.")
}

pub fn start_here(name: &str) -> String {
    format!("The tree starts with {name} now.")
}

pub const fn role(role: Role) -> &'static str {
    match role {
        Role::Father => "father",
        Role::Mother => "mother",
        Role::Partner => "partner",
        Role::Child => "child",
        Role::Sibling => "brother or sister",
    }
}

/// On a button; whose is clear from where it stands.
pub const fn add_role(role: Role) -> &'static str {
    match role {
        Role::Father => "Father",
        Role::Mother => "Mother",
        Role::Partner => "Partner",
        Role::Child => "Child",
        Role::Sibling => "Brother or sister",
    }
}

pub fn add_relative(role: Role, name: &str) -> String {
    format!("Add a {} of {name}", self::role(role))
}

pub fn already_parent(parent: &str, role: Role) -> String {
    format!(
        "{parent} is the {} already. A second one by birth is a contradiction.",
        self::role(role)
    )
}

pub fn sibling_needs_parent(name: &str) -> String {
    format!("Brothers and sisters are people who share a parent. Add a parent of {name} first.")
}

pub fn new_place(name: &str) -> String {
    format!("{name} will be added as a new place.")
}

pub fn new_source(title: &str) -> String {
    format!("“{title}” will be added as a new source.")
}

/// `Birth of Jan Novák`, for a record nobody gave a title.
pub fn record_about(kind: RecordKind, name: &str) -> String {
    let what = match kind {
        RecordKind::Birth => "Birth of",
        RecordKind::Marriage => "Marriage of",
        RecordKind::Death => "Death of",
        kind => return format!("{}: {name}", record(kind)),
    };
    format!("{what} {name}")
}

pub fn title_left_empty(title: &str) -> String {
    format!("Left empty, it will be called “{title}”.")
}

pub fn add_record_for(fact: &str) -> String {
    format!("{fact}: {NO_RECORD}. Add one")
}

pub fn new_person(name: &str) -> String {
    format!("{name} will be added as a new person.")
}

pub fn take_out(what: &str) -> String {
    format!("Take out {what}")
}

/// `probable · From memory`, on the fold that hides the rest.
pub fn basis(sure: Certainty, note: &str) -> String {
    let note = note.trim();
    let sure = capital(certainty(sure));
    if note.is_empty() {
        sure
    } else {
        format!("{sure} · {note}")
    }
}

pub fn same_as(name: &str) -> String {
    format!("Who is the same person as {name}?")
}

/// Both as name, dates and number of facts.
pub fn same_person(from: &(String, String, usize), into: &(String, String, usize)) -> String {
    let one = |(name, dates, facts): &(String, String, usize)| {
        let dates = if dates.is_empty() {
            String::new()
        } else {
            format!(", {dates}")
        };
        format!(
            "{name}{dates} ({facts} {})",
            if *facts == 1 { "fact" } else { "facts" }
        )
    };
    format!(
        "Everything known about {} moves to {}. The other name stays as another spelling.",
        one(from),
        one(into)
    )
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
    }

    #[test]
    fn distant_ancestors_are_counted() {
        assert_eq!(ancestor(2, Sex::Female), "grandmother");
        assert_eq!(ancestor(5, Sex::Male), "3× great-grandfather");
        assert_eq!(generation(5), "3× great-grandparents");
    }
}
