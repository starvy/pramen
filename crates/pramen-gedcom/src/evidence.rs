//! What people and families share on import: sources, citations, places, pictures and notes.

use std::collections::{BTreeMap, HashMap, HashSet};

use pramen_core::{HistoricalDate, Id, Kind, Op, Project};
use serde_json::{Map, Value, json};

use crate::{
    DOUBT, Fate, NAMED, Report, date,
    import::StoredFile,
    tree::{Node, line_no},
};

pub type Fields = Map<String, Value>;

/// Bookkeeping of other programs, of no use to anybody else.
const TECHNICAL: [&str; 17] = [
    "CHAN", "CREA", "_CREA", "_UPD", "RIN", "RFN", "UID", "_UID", "_PRIM", "_APID", "_OID", "_TID",
    "_PID", "SUBM", "ANCI", "DESI", "_COLOR",
];
/// More jurisdictions than any address has; the rest stays in one piece.
const PLACE_LEVELS: usize = 8;
const TITLE_LENGTH: usize = 120;

/// An entity on its way into a batch.
struct Draft {
    kind: Kind,
    fields: Fields,
    dropped: bool,
}

/// A citation: the record it became and what it says about this use of it.
#[derive(Debug, Clone)]
pub struct Cited {
    pub record: usize,
    /// GEDCOM's 0 (unreliable) to 3 (direct and primary evidence).
    pub quay: Option<u8>,
    /// What the person is in the record.
    pub role: String,
}

/// What a fact, event or link says beyond its kind.
#[derive(Debug, Clone, Default)]
pub struct Detail {
    pub fields: Fields,
    pub cites: Vec<Cited>,
    /// `TYPE`, whose meaning depends on the fact.
    pub kind: String,
}

/// A picture that was found: new, or already in the project.
#[derive(Debug, Clone)]
pub enum Picture {
    New(usize),
    Known(Id),
}

pub struct Importer<'a, 'm> {
    pub media: &'m mut dyn FnMut(&str) -> Option<StoredFile>,
    pub records: HashMap<&'a str, &'a Node<'a>>,
    /// Records that something pointed to.
    pub used: HashSet<&'a str>,
    pub report: Report,
    pub people: HashMap<&'a str, usize>,
    /// Record for statements that name no source.
    pub fallback: usize,
    /// Names of the jurisdictions in a place, from the header.
    pub place_form: String,
    /// How much more text may be copied from records that are referred to again and again.
    pub budget: usize,
    drafts: Vec<Draft>,
    sources: HashMap<String, usize>,
    citations: HashMap<String, usize>,
    quality: BTreeMap<usize, u8>,
    mentions: HashSet<(usize, usize)>,
    places: HashMap<String, String>,
    pictures: HashMap<String, Option<Picture>>,
    hashes: HashMap<String, Picture>,
    depicted: HashSet<(usize, usize)>,
    /// Citations of pictures. A source may have pictures that cite sources that have pictures, so they wait
    /// instead of nesting.
    later: Vec<(usize, &'a Node<'a>)>,
}

/// Text from a file for a field. A text like `$x` would be taken for a reference inside the batch; a space
/// after it prevents that.
pub fn plain(text: &str) -> String {
    let text = text.trim();
    let handle = text.starts_with('$') && !text.contains(char::is_whitespace);
    if handle {
        format!("{text} ")
    } else {
        text.to_owned()
    }
}

/// Sets a field unless the text is empty.
pub fn set(fields: &mut Fields, field: &str, text: &str) {
    if !text.trim().is_empty() {
        fields.insert(field.to_owned(), plain(text).into());
    }
}

/// Adds a paragraph to a text field.
pub fn append(fields: &mut Fields, field: &str, text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    match fields.get_mut(field) {
        Some(Value::String(old)) => {
            old.push('\n');
            old.push_str(text);
        }
        _ => set(fields, field, text),
    }
}

/// Adds an item to a list field.
pub fn push(fields: &mut Fields, field: &str, item: Value) {
    let list = fields.entry(field).or_insert_with(|| json!([]));
    if let Value::Array(list) = list {
        list.push(item);
    }
}

pub fn short(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default().trim();
    match line.char_indices().nth(TITLE_LENGTH) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.to_owned(),
    }
}

pub fn is_link(text: &str) -> bool {
    let link = text.starts_with("http://") || text.starts_with("https://");
    link && !text.contains(char::is_whitespace)
}

impl<'a, 'm> Importer<'a, 'm> {
    pub fn new(
        project: &'m Project,
        media: &'m mut dyn FnMut(&str) -> Option<StoredFile>,
        roots: &'a [Node<'a>],
        report: Report,
        budget: usize,
    ) -> Self {
        let mut places = HashMap::new();
        for (id, _) in project.places() {
            places
                .entry(project.place_path(id))
                .or_insert_with(|| id.to_string());
        }
        let hashes = project
            .files()
            .map(|(id, f)| (f.hash.clone(), Picture::Known(id)))
            .collect();
        let mut importer = Self {
            media,
            records: HashMap::new(),
            used: HashSet::new(),
            report,
            people: HashMap::new(),
            fallback: 0,
            place_form: String::new(),
            budget,
            drafts: Vec::new(),
            sources: HashMap::new(),
            citations: HashMap::new(),
            quality: BTreeMap::new(),
            mentions: HashSet::new(),
            places,
            pictures: HashMap::new(),
            hashes,
            depicted: HashSet::new(),
            later: Vec::new(),
        };
        for node in roots.iter().filter(|n| !n.xref.is_empty()) {
            if importer.records.insert(node.xref, node).is_some() {
                let what = format!("{} with an id used before", node.tag);
                let why = "references go to the later one";
                importer
                    .report
                    .add(Fate::Changed, &what, why, line_no(node.line));
            }
        }
        importer
    }

    pub fn create(&mut self, kind: Kind, fields: Fields) -> usize {
        self.drafts.push(Draft {
            kind,
            fields,
            dropped: false,
        });
        self.drafts.len() - 1
    }

    /// The name by which the batch refers to a new entity.
    pub fn handle(&self, at: usize) -> String {
        let prefix = self.drafts[at].kind.prefix().to_ascii_lowercase();
        format!("${prefix}{at}")
    }

    pub fn fields(&mut self, at: usize) -> &mut Fields {
        &mut self.drafts[at].fields
    }

    pub fn text_of(&self, at: usize, field: &str) -> &str {
        let value = self.drafts[at].fields.get(field);
        value.and_then(Value::as_str).unwrap_or_default()
    }

    pub fn drop(&mut self, at: usize) {
        self.drafts[at].dropped = true;
    }

    pub fn count(&self, kind: Kind) -> usize {
        let drafts = self.drafts.iter();
        drafts.filter(|d| d.kind == kind && !d.dropped).count()
    }

    pub fn finish(mut self) -> (Vec<Op>, Report) {
        while let Some((file, node)) = self.later.pop() {
            // Without details the citation only names the source.
            let bare = node.children.is_empty() && node.pointer.is_some();
            let source = if bare {
                let target = self.follow("OBJE", node, &["SOUR"]);
                target
                    .map(|target| self.source(target))
                    .map(|at| self.handle(at).into())
            } else {
                let cited = self.cite("OBJE", node);
                cited.map(|cited| self.fields(cited.record)["source"].clone())
            };
            if let Some(source) = source {
                self.fields(file).insert("source".into(), source);
            }
        }
        for (source, quay) in std::mem::take(&mut self.quality) {
            if quay == 3 {
                self.fields(source)
                    .insert("quality".into(), "original".into());
            }
        }
        let handles: Vec<String> = (0..self.drafts.len()).map(|at| self.handle(at)).collect();
        let ops = self
            .drafts
            .into_iter()
            .zip(handles)
            .filter(|(draft, _)| !draft.dropped)
            .map(|(draft, handle)| Op::Create {
                kind: draft.kind,
                handle: Some(handle),
                data: draft.fields,
            })
            .collect();
        (ops, self.report)
    }

    pub fn lost(&mut self, path: &str, node: &Node, why: &str) {
        let what = format!("{path}.{}", short(node.tag));
        self.report.add(Fate::Lost, &what, why, line_no(node.line));
    }

    pub fn changed(&mut self, what: &str, node: &Node, why: &str) {
        let place = format!("line {}: {}", node.line, short(node.text()));
        self.report.add(Fate::Changed, what, why, place);
    }

    /// Keeps a structure nobody knows as a line of text.
    pub fn leftover(&mut self, path: &str, node: &Node, fields: &mut Fields, field: &str) {
        if TECHNICAL.contains(&node.tag) {
            self.lost(path, node, "bookkeeping of the other program");
            return;
        }
        let text = self.flat(node);
        append(fields, field, &text);
        let what = format!("{path}.{}", short(node.tag));
        self.report.add(Fate::Text, &what, "", line_no(node.line));
    }

    /// `TAG value; SUBTAG value`.
    pub fn flat(&self, node: &Node) -> String {
        let value = match node.pointer {
            Some(xref) => self.label(xref),
            None => node.text().to_owned(),
        };
        let mut out = format!("{} {value}", node.tag).trim().to_owned();
        for child in &node.children {
            out.push_str("; ");
            out.push_str(&self.flat(child));
        }
        out
    }

    /// Something readable for a record another one points to.
    fn label(&self, xref: &str) -> String {
        let Some(node) = self.records.get(xref) else {
            return xref.to_owned();
        };
        let name = ["NAME", "TITL", "ABBR"].iter().map(|tag| node.get(tag));
        let name = name.chain([node.text()]).find(|text| !text.is_empty());
        short(name.unwrap_or(xref)).replace('/', "")
    }

    /// The record a pointer means, if it exists and is of the right kind.
    pub fn follow(
        &mut self,
        path: &str,
        node: &'a Node<'a>,
        tags: &[&str],
    ) -> Option<&'a Node<'a>> {
        let xref = node.pointer?;
        let found = self.records.get(xref).copied();
        let found = found.filter(|target| tags.contains(&target.tag));
        if let Some(target) = found {
            self.used.insert(target.xref);
        } else if xref != "VOID" {
            // 7.0 writes @VOID@ for what is known to be missing.
            self.lost(path, node, "points to nothing in the file");
        }
        found
    }

    /// Counts what is copied to more than one place. A small file could otherwise become a huge project.
    fn afford(&mut self, length: usize) -> bool {
        let left = self.budget.checked_sub(length);
        self.budget = left.unwrap_or(self.budget);
        left.is_some()
    }

    /// Citations of a family or a name, for one more claim that rests on them.
    pub fn share(&mut self, path: &str, line: usize, cites: &[Cited]) -> Vec<Cited> {
        // What a list of records needs for each.
        if self.afford(cites.iter().map(|c| 10 + c.role.len()).sum()) {
            return cites.to_vec();
        }
        let why = "too many citations for so many; they stand at the first ones";
        self.report.add(Fate::Lost, path, why, line_no(line));
        Vec::new()
    }

    pub fn note(&mut self, path: &str, node: &'a Node<'a>) -> String {
        let mut target = node;
        if node.pointer.is_some() {
            match self.follow(path, node, &["NOTE", "SNOTE"]) {
                Some(shared) if self.afford(shared.text().len()) => target = shared,
                Some(_) => {
                    self.lost(
                        path,
                        node,
                        "shared by too many; it stands at the first ones",
                    );
                    return String::new();
                }
                None => return String::new(),
            }
        }
        let mut text = target.text().to_owned();
        for child in &target.children {
            match child.tag {
                "MIME" | "LANG" => {}
                tag if TECHNICAL.contains(&tag) => {}
                _ => {
                    text.push('\n');
                    text.push_str(&self.flat(child));
                    let what = format!("{path}.NOTE.{}", short(child.tag));
                    self.report.add(Fate::Text, &what, "", line_no(child.line));
                }
            }
        }
        text
    }

    /// Reads a date into `date`, and into the note what it cannot express.
    pub fn date(&mut self, node: &Node, lasting: bool, fields: &mut Fields) {
        let reading = date::read(node.text());
        let mut text = reading.text;
        if let Some(date) = reading.date {
            fields.insert("date".into(), date.to_string().into());
            let range = matches!(date, HistoricalDate::Between(..));
            if text.is_empty() && range && reading.period != lasting {
                node.text().clone_into(&mut text);
            }
            // A phrase beside the date only adds to it.
            if text == node.text() {
                self.changed("date", node, "converted; the original text is beside it");
            }
        } else if !text.is_empty() {
            let place = format!("line {}: {}", node.line, short(&text));
            self.report.add(Fate::Text, "date", "not understood", place);
        }
        for child in &node.children {
            if !text.is_empty() {
                text.push_str("; ");
            }
            if child.tag == "PHRASE" {
                text.push_str(child.text());
            } else {
                text.push_str(&self.flat(child));
            }
        }
        if !text.is_empty() {
            append(fields, "note", &format!("Date as given: {text}"));
        }
    }

    /// What events, facts and links have in common.
    pub fn detail(
        &mut self,
        path: &str,
        node: &'a Node<'a>,
        lasting: bool,
        people: &[usize],
    ) -> Detail {
        let mut detail = Detail::default();
        let fields = &mut detail.fields;
        for child in &node.children {
            match child.tag {
                "TYPE" if detail.kind.is_empty() => child.text().clone_into(&mut detail.kind),
                "DATE" if !fields.contains_key("date") => self.date(child, lasting, fields),
                "PLAC" if !fields.contains_key("place") => {
                    if let Some(place) = self.place(child) {
                        fields.insert("place".into(), place.into());
                    }
                }
                "ADDR" => set(fields, "house", &address(child)),
                "SOUR" => detail.cites.extend(self.cite(path, child)),
                "NOTE" | "SNOTE" => {
                    let text = self.note(path, child);
                    append(fields, "note", &text);
                }
                "OBJE" => {
                    let text = self.depict(path, child, people);
                    append(fields, "note", &text);
                }
                "RESN" => self.restrict(path, child, fields),
                // Which family it is about is handled where links are.
                "FAMC" => {}
                "CAUS" if node.tag == "DEAT" => {}
                "AGE" => append(fields, "note", &format!("Age: {}", child.text())),
                "SDATE" | "_SDATE" => self.lost(path, child, "only for sorting"),
                "ASSO" if child.pointer.is_some() => {
                    let text = self.associate(path, child).0;
                    append(fields, "note", &text);
                }
                _ => self.leftover(path, child, fields, "note"),
            }
        }
        detail
    }

    /// Who may see it: whatever the file calls private is for the owner only.
    pub fn restrict(&mut self, path: &str, node: &Node, fields: &mut Fields) {
        let text = node.text().to_lowercase();
        if text.contains("confidential") || text.contains("privacy") {
            fields.insert("visible_to".into(), json!([]));
        } else {
            self.lost(
                path,
                node,
                "only says that the other program should not change it",
            );
        }
    }

    /// `godfather: [Petr Dvořák]($p7)`, and the person meant.
    pub fn associate(&mut self, path: &str, node: &'a Node<'a>) -> (String, Option<usize>) {
        let role = node.child("ROLE").or_else(|| node.child("RELA"));
        let phrase = role.map_or("", |role| role.get("PHRASE"));
        let role = match (phrase, role.map_or("", |r| r.text())) {
            ("", tag) => role_words(tag),
            (phrase, _) => phrase.to_owned(),
        };
        let role = if role.is_empty() {
            "associated with".to_owned()
        } else {
            role
        };
        let person = node.pointer.and_then(|xref| self.people.get(xref).copied());
        let Some(person) = person else {
            if node.pointer != Some("VOID") {
                self.lost(path, node, "points to nobody in the file");
            }
            return (format!("{role}: {}", node.get("PHRASE")), None);
        };
        let name = short(self.text_of(person, "name")).replace(['[', ']'], "");
        (
            format!("{role}: [{name}]({})", self.handle(person)),
            Some(person),
        )
    }

    // Sources

    pub fn source(&mut self, node: &'a Node<'a>) -> usize {
        if let Some(&at) = self.sources.get(node.xref) {
            return at;
        }
        let mut fields = Fields::new();
        let title = [
            node.get("TITL"),
            node.get("ABBR"),
            node.get("AUTH"),
            node.xref,
        ];
        let title = title
            .into_iter()
            .find(|t| !t.is_empty())
            .unwrap_or("Source");
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        set(&mut fields, "title", &title);
        fields.insert("quality".into(), "secondary".into());
        // Taken before the rest, which may point back to it.
        let at = self.create(Kind::Source, fields);
        self.sources.insert(node.xref.to_owned(), at);
        let mut fields = std::mem::take(self.fields(at));
        for child in &node.children {
            let text = child.text();
            match child.tag {
                "TITL" => {}
                "ABBR" if text == title => {}
                "ABBR" => append(&mut fields, "note", &format!("Short title: {text}")),
                "AUTH" => append(&mut fields, "note", &format!("Author: {text}")),
                "PUBL" | "WWW" | "_URL" | "_LINK"
                    if is_link(text) && !fields.contains_key("url") =>
                {
                    set(&mut fields, "url", text);
                }
                "PUBL" => append(&mut fields, "note", &format!("Published: {text}")),
                "TEXT" => append(&mut fields, "note", text),
                "NOTE" | "SNOTE" => {
                    let text = self.note("SOUR", child);
                    append(&mut fields, "note", &text);
                }
                "REPO" => self.repository(child, &mut fields),
                "DATA" => self.coverage(child, &mut fields),
                "OBJE" => {
                    let (pictures, text) = self.pictures("SOUR", child);
                    append(&mut fields, "note", &text);
                    let source = self.handle(at);
                    for picture in pictures {
                        if let Picture::New(file) = picture {
                            self.fields(file)
                                .insert("source".into(), source.clone().into());
                        }
                    }
                }
                _ => self.leftover("SOUR", child, &mut fields, "note"),
            }
        }
        *self.fields(at) = fields;
        at
    }

    fn repository(&mut self, node: &'a Node<'a>, fields: &mut Fields) {
        let target = self.follow("SOUR", node, &["REPO"]);
        let name = target.map_or_else(|| short(node.text()), |t| short(t.get("NAME")));
        if node.pointer.is_some() && target.is_none() {
            return;
        }
        if fields.contains_key("repository") {
            append(fields, "note", &format!("Also in: {name}"));
        } else {
            set(fields, "repository", &name);
        }
        for child in &node.children {
            match child.tag {
                "CALN" if !fields.contains_key("call_number") => {
                    set(fields, "call_number", child.text());
                    for child in &child.children {
                        self.leftover("SOUR.REPO.CALN", child, fields, "note");
                    }
                }
                "NOTE" | "SNOTE" => {
                    let text = self.note("SOUR.REPO", child);
                    append(fields, "note", &text);
                }
                _ => self.leftover("SOUR.REPO", child, fields, "note"),
            }
        }
        for child in target
            .iter()
            .flat_map(|t| &t.children)
            .filter(|c| c.tag != "NAME")
        {
            let length = self.flat(child).len();
            if self.afford(length) {
                self.leftover("REPO", child, fields, "note");
            } else {
                self.lost(
                    "REPO",
                    child,
                    "shared by too many; it stands at the first ones",
                );
            }
        }
    }

    fn coverage(&mut self, node: &'a Node<'a>, fields: &mut Fields) {
        for child in &node.children {
            match child.tag {
                "EVEN" => {
                    for part in &child.children {
                        match part.tag {
                            "DATE" if !fields.contains_key("date") => self.date(part, true, fields),
                            "PLAC" => {
                                if let Some(place) = self.place(part) {
                                    push(fields, "places", place.into());
                                }
                            }
                            _ => self.leftover("SOUR.DATA.EVEN", part, fields, "note"),
                        }
                    }
                    if !child.text().is_empty() && child.text() != "EVEN" {
                        append(fields, "note", &format!("Records: {}", child.text()));
                    }
                }
                "AGNC" => append(fields, "note", &format!("Kept by: {}", child.text())),
                "NOTE" | "SNOTE" => {
                    let text = self.note("SOUR.DATA", child);
                    append(fields, "note", &text);
                }
                _ => self.leftover("SOUR.DATA", child, fields, "note"),
            }
        }
    }

    /// A citation becomes a record. Equal citations are one record, whoever they are about.
    pub fn cite(&mut self, path: &str, node: &'a Node<'a>) -> Option<Cited> {
        let path = format!("{path}.SOUR");
        let source = if node.pointer.is_some() {
            let target = self.follow(&path, node, &["SOUR"])?;
            self.source(target)
        } else {
            self.inline_source(node)?
        };
        let mut fields = Fields::new();
        let mut kind = "other";
        let mut quay = None;
        let mut role = String::new();
        let mut title = String::new();
        for child in &node.children {
            match child.tag {
                "PAGE" => {
                    set(&mut fields, "page", child.text());
                    if is_link(child.text()) {
                        set(&mut fields, "url", child.text());
                    }
                }
                "DATA" => {
                    for part in &child.children {
                        self.cited_part(&path, part, &mut fields);
                    }
                }
                "EVEN" => {
                    kind = record_kind(child.text());
                    if let Some(node) = child.child("ROLE") {
                        role = match node.get("PHRASE") {
                            "" => role_words(node.text()),
                            phrase => phrase.to_owned(),
                        };
                    }
                }
                "QUAY" => quay = child.text().parse().ok().filter(|q| *q <= 3),
                "NOTE" | "SNOTE" => {
                    let text = self.note(&path, child);
                    if is_link(&text) {
                        set(&mut fields, "url", &text);
                    } else if let Some(doubts) = text.strip_prefix("Doubts: ") {
                        append(&mut fields, "doubts", doubts);
                    } else if let Some(people) = text.strip_prefix(NAMED) {
                        for line in people.lines().filter(|line| !line.trim().is_empty()) {
                            let (name, role) = line.rsplit_once(" – ").unwrap_or((line, ""));
                            let mut mention = json!({"name": plain(name)});
                            if !role.is_empty() {
                                mention["role"] = plain(role).into();
                            }
                            push(&mut fields, "people", mention);
                        }
                    } else if title.is_empty() && short(&text) == text {
                        title = text;
                    } else {
                        append(&mut fields, "summary", &text);
                    }
                }
                "OBJE" => {
                    let (pictures, text) = self.pictures(&path, child);
                    append(&mut fields, "summary", &text);
                    for picture in pictures {
                        let file = match picture {
                            Picture::New(at) => self.handle(at),
                            Picture::Known(id) => id.to_string(),
                        };
                        push(&mut fields, "parts", json!({"file": file}));
                    }
                }
                _ => self.cited_part(&path, child, &mut fields),
            }
        }
        if let Some(quay) = quay {
            let best = self.quality.entry(source).or_default();
            *best = (*best).max(quay);
        }
        if title.is_empty() {
            let page = fields.get("page").and_then(Value::as_str);
            title = short(page.unwrap_or_else(|| self.text_of(source, "title")));
        }
        set(&mut fields, "title", &title);
        fields.insert("source".into(), self.handle(source).into());
        fields.insert("kind".into(), kind.into());
        let key = serde_json::to_string(&fields).expect("text and lists");
        let record = if let Some(&at) = self.citations.get(&key) {
            at
        } else {
            let at = self.create(Kind::Record, fields);
            self.citations.insert(key, at);
            at
        };
        Some(Cited { record, quay, role })
    }

    /// What a citation quotes: in `DATA`, or directly below it as older files have it.
    fn cited_part(&mut self, path: &str, node: &'a Node<'a>, fields: &mut Fields) {
        match node.tag {
            "TEXT" => {
                append(fields, "transcription", node.text());
                set(fields, "language", node.get("LANG"));
            }
            "DATE" if !fields.contains_key("date") => {
                let mut read = Fields::new();
                self.date(node, false, &mut read);
                if let Some(date) = read.remove("date") {
                    fields.insert("date".into(), date);
                }
                let text = read.get("note").and_then(Value::as_str).unwrap_or_default();
                set(
                    fields,
                    "date_text",
                    text.trim_start_matches("Date as given: "),
                );
            }
            "WWW" | "_LINK" | "_URL" if is_link(node.text()) => set(fields, "url", node.text()),
            _ => self.leftover(path, node, fields, "summary"),
        }
    }

    /// A source described where it is cited, without a record of its own.
    fn inline_source(&mut self, node: &Node) -> Option<usize> {
        let text = node.text();
        if text.is_empty() {
            return None;
        }
        // An id cannot contain a line break, so this never meets one.
        let key = format!("\n{text}");
        if let Some(&at) = self.sources.get(&key) {
            return Some(at);
        }
        let mut fields = Fields::new();
        let title = short(text);
        set(&mut fields, "title", &title);
        fields.insert("quality".into(), "secondary".into());
        if title != text {
            set(&mut fields, "note", text);
        }
        let at = self.create(Kind::Source, fields);
        self.sources.insert(key, at);
        Some(at)
    }

    /// Notes in a record that it is about this person, where a citation supports nothing in particular.
    pub fn mention(&mut self, cited: &Cited, person: usize) {
        if !self.mentions.insert((cited.record, person)) {
            return;
        }
        let mut mention = json!({
            "name": short(self.text_of(person, "name")),
            "person": self.handle(person),
        });
        if !cited.role.is_empty() {
            mention["role"] = plain(&cited.role).into();
        }
        push(self.fields(cited.record), "people", mention);
    }

    // Places

    /// `Lhota, Kunov, Bohemia` is Lhota in Kunov in Bohemia; each exists once.
    pub fn place(&mut self, node: &'a Node<'a>) -> Option<String> {
        let own_form = node.get("FORM");
        let form = if own_form.is_empty() {
            &self.place_form
        } else {
            own_form
        };
        let kinds: Vec<String> = form.split(',').map(|k| k.trim().to_lowercase()).collect();
        let all: Vec<&str> = node.text().split(',').map(str::trim).collect();
        let fits = kinds.len() == all.len();
        let mut parts: Vec<(String, &str)> = Vec::new();
        for (n, part) in all.iter().enumerate().filter(|(_, part)| !part.is_empty()) {
            if parts.len() == PLACE_LEVELS {
                let rest: Vec<&str> = all[n..].iter().copied().filter(|p| !p.is_empty()).collect();
                parts.push((rest.join(" "), ""));
                break;
            }
            parts.push(((*part).to_owned(), if fits { &kinds[n] } else { "" }));
        }
        let mut within: Option<String> = None;
        let mut path = String::new();
        for (name, kind) in parts.iter().rev() {
            path = if path.is_empty() {
                name.clone()
            } else {
                format!("{name}, {path}")
            };
            let place = if let Some(known) = self.places.get(&path) {
                known.clone()
            } else {
                let mut fields = Fields::new();
                set(&mut fields, "name", name);
                set(&mut fields, "kind", kind);
                if let Some(within) = within {
                    fields.insert("within".into(), within.into());
                }
                let at = self.create(Kind::Place, fields);
                let handle = self.handle(at);
                self.places.insert(path.clone(), handle.clone());
                handle
            };
            within = Some(place);
        }
        let place = within?;
        self.place_detail(node, &place);
        Some(place)
    }

    fn place_detail(&mut self, node: &'a Node<'a>, place: &str) {
        let new = place.strip_prefix("$g").and_then(|at| at.parse().ok());
        let Some(at) = new else {
            for child in node.children.iter().filter(|c| c.tag != "FORM") {
                self.lost(
                    "PLAC",
                    child,
                    "the place is already in the project; compare it there",
                );
            }
            return;
        };
        let mut fields = std::mem::take(self.fields(at));
        for child in &node.children {
            let mut text = match child.tag {
                "FORM" => continue,
                "MAP" => {
                    let point = coordinate(child.get("LATI"), 90.0)
                        .zip(coordinate(child.get("LONG"), 180.0));
                    match point {
                        Some((latitude, longitude)) => {
                            fields.entry("at").or_insert(json!([latitude, longitude]));
                        }
                        None => self.lost("PLAC", child, "coordinates look like N50.123 and E14.5"),
                    }
                    continue;
                }
                "TRAN" | "FONE" | "ROMN" => {
                    let name = child.text().split(',').next().unwrap_or_default().trim();
                    let known = fields.get("variants").and_then(Value::as_array);
                    if !name.is_empty() && !known.is_some_and(|v| v.iter().any(|v| v == name)) {
                        push(&mut fields, "variants", plain(name).into());
                    }
                    continue;
                }
                "NOTE" | "SNOTE" => self.note("PLAC", child),
                _ => self.flat(child),
            };
            // The same note usually follows the place wherever it is used.
            let known = fields
                .get("note")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if known.contains(&text) {
                text.clear();
            }
            append(&mut fields, "note", &text);
        }
        *self.fields(at) = fields;
    }

    // Pictures

    /// Connects pictures to people. Returns text about those that are only on the web.
    pub fn depict(&mut self, path: &str, node: &'a Node<'a>, people: &[usize]) -> String {
        let (pictures, text) = self.pictures(path, node);
        for picture in pictures {
            match picture {
                Picture::New(file) => {
                    for &person in people {
                        if self.depicted.insert((file, person)) {
                            let person = json!({"person": self.handle(person)});
                            push(self.fields(file), "people", person);
                        }
                    }
                }
                Picture::Known(id) => {
                    let why = format!("already in the project as {id}; add the people there");
                    self.changed("picture", node, &why);
                }
            }
        }
        text
    }

    /// The files of an `OBJE`, whether it is a record or stands here.
    fn pictures(&mut self, path: &str, node: &'a Node<'a>) -> (Vec<Picture>, String) {
        let object = if node.pointer.is_some() {
            match self.follow(path, node, &["OBJE"]) {
                Some(target) => target,
                None => return (Vec::new(), String::new()),
            }
        } else {
            node
        };
        for child in node.children.iter().filter(|_| node.pointer.is_some()) {
            self.lost(
                &format!("{path}.OBJE"),
                child,
                "details of a link to a picture",
            );
        }
        let mut found = Vec::new();
        let mut text = String::new();
        for file in object.all("FILE") {
            let name = file.text();
            let title = [file.get("TITL"), object.get("TITL")];
            let title = title
                .into_iter()
                .find(|t| !t.is_empty())
                .unwrap_or_default();
            if is_link(name) {
                text.push_str(format!("Picture: {title} {name}\n").trim_start());
                self.report.add(
                    Fate::Text,
                    "picture on the web",
                    "not downloaded",
                    line_no(file.line),
                );
            } else if let Some(picture) = self.picture(object, file, name, title) {
                found.push(picture);
            }
        }
        if object.child("FILE").is_none() {
            self.lost(path, node, "a picture without a file");
        }
        (found, text)
    }

    fn picture(
        &mut self,
        object: &'a Node<'a>,
        file: &Node,
        path: &str,
        title: &str,
    ) -> Option<Picture> {
        if let Some(known) = self.pictures.get(path) {
            return known.clone();
        }
        let picture = (self.media)(path).map(|stored| {
            if let Some(known) = self.hashes.get(&stored.hash) {
                return known.clone();
            }
            let mut fields = Fields::new();
            let mut cites = Vec::new();
            let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
            let title = [title, name, "Picture"]
                .into_iter()
                .find(|t| !t.trim().is_empty());
            set(&mut fields, "title", title.unwrap_or_default());
            fields.insert("hash".into(), stored.hash.clone().into());
            fields.insert("extension".into(), stored.extension.into());
            for child in &object.children {
                match child.tag {
                    "FILE" | "FORM" | "TITL" => {}
                    "RESN" => self.restrict("OBJE", child, &mut fields),
                    "NOTE" | "SNOTE" => {
                        let text = self.note("OBJE", child);
                        append(&mut fields, "note", &text);
                    }
                    "SOUR" => cites.push(child),
                    _ => self.leftover("OBJE", child, &mut fields, "note"),
                }
            }
            let at = self.create(Kind::File, fields);
            self.later.extend(cites.into_iter().map(|node| (at, node)));
            let picture = Picture::New(at);
            self.hashes.insert(stored.hash, picture.clone());
            picture
        });
        if picture.is_none() {
            let place = format!("line {}: {}", file.line, short(path));
            let why = "no such picture or document beside the file; `pramen add` it";
            self.report.add(Fate::Lost, "picture", why, place);
        }
        self.pictures.insert(path.to_owned(), picture.clone());
        picture
    }
}

/// How sure we are of something a file says. Its author's word is never proof.
pub fn certainty(cites: &[Cited], fields: &mut Fields) -> &'static str {
    let note = fields
        .get("note")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if let Some(rest) = note.strip_prefix(DOUBT) {
        let rest = rest.trim().to_owned();
        fields.remove("note");
        set(fields, "note", &rest);
        return "possible";
    }
    let best = cites.iter().filter_map(|c| c.quay).max();
    if best.is_some_and(|quay| quay <= 1) {
        "possible"
    } else {
        "probable"
    }
}

/// One line of an address, whether it is given in one piece or in parts.
fn address(node: &Node) -> String {
    let mut parts: Vec<&str> = node.text().lines().map(str::trim).collect();
    for child in &node.children {
        if !parts.contains(&child.text()) {
            parts.push(child.text());
        }
    }
    parts.retain(|p| !p.is_empty());
    parts.join(", ")
}

fn coordinate(text: &str, limit: f64) -> Option<f64> {
    let text = text.trim();
    let negative = text.starts_with(['S', 'W', 's', 'w', '-']);
    let digits = text.trim_start_matches(['N', 'E', 'S', 'W', 'n', 'e', 's', 'w', '-', '+', ' ']);
    let degrees: f64 = digits.trim().parse().ok()?;
    let valid = (0.0..=limit).contains(&degrees);
    valid.then_some(if negative { -degrees } else { degrees })
}

fn record_kind(event: &str) -> &'static str {
    match event {
        "BIRT" | "CHR" | "BAPM" => "birth",
        "MARR" | "MARB" | "MARC" | "MARL" | "MARS" => "marriage",
        "DEAT" | "BURI" | "CREM" => "death",
        "CENS" => "census",
        "PROB" | "WILL" => "probate",
        "EMIG" | "IMMI" | "NATU" => "migration",
        _ => "other",
    }
}

/// The words for a role; 5.5.1 puts free text into parentheses.
fn role_words(role: &str) -> String {
    match role {
        "CHIL" => "child",
        "CLERGY" => "clergy",
        "FATH" => "father",
        "FRIEND" => "friend",
        "GODP" => "godparent",
        "HUSB" => "husband",
        "MOTH" => "mother",
        "MULTIPLE" => "sibling of a multiple birth",
        "NGHBR" => "neighbour",
        "OFFICIATOR" => "officiator",
        "PARENT" => "parent",
        "SPOU" => "spouse",
        "WIFE" => "wife",
        "WITN" => "witness",
        "OTHER" => "",
        other => other.trim_start_matches('(').trim_end_matches(')'),
    }
    .to_owned()
}
