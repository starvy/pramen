//! From the records of a GEDCOM file to a batch of operations.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fmt::Write as _,
};

use pramen_core::{Id, Kind, Op, Project, model::ClaimKind, name::fold};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::{
    Fate, MAX_TEXT, ReadError, Report,
    evidence::{Detail, Fields, Importer, append, certainty, plain, push, set, short},
    labels,
    text::{self, Decoded},
    tree::{self, Node, line_no},
};

/// A picture or document after it was put into the library.
#[derive(Debug, Clone)]
pub struct StoredFile {
    /// SHA-256 in hexadecimal.
    pub hash: String,
    pub extension: String,
}

/// What a file would bring into a project.
#[derive(Debug)]
pub struct Import {
    /// For [`pramen_core::ActorKind::Import`]; the statements in it were judged by nobody here.
    pub ops: Vec<Op>,
    pub report: Report,
    /// Version, program and encoding on one line.
    pub about: String,
    /// The encoding is a guess, so names with accents deserve a look.
    pub guessed: bool,
    pub counts: Vec<(Kind, usize)>,
    /// People with the name and year of birth of somebody who is already in the project.
    pub known: Vec<(String, Id)>,
}

/// How a child belongs to a family, as far as the child says it.
#[derive(Default)]
struct Link<'a> {
    parentage: Option<&'static str>,
    /// `HUSB` or `WIFE` if only one of them adopted the child.
    only: &'a str,
    certainty: Option<&'static str>,
    detail: Detail,
}

struct Families<'a, 'm> {
    all: Importer<'a, 'm>,
    links: BTreeMap<(&'a str, usize), Link<'a>>,
    /// Families that people say they are a partner in.
    partner_in: HashMap<&'a str, Vec<usize>>,
    /// Parent claims by child and parent, with the line that states them.
    parents: BTreeMap<(usize, usize), (usize, usize)>,
}

/// Turns the bytes of a file into operations on `project`.
///
/// `name` is what the file is called. `encoding` overrides what it says about itself. `media` looks for a
/// picture the file refers to and puts it into the library; it gets the path as written.
pub fn import(
    bytes: &[u8],
    name: &str,
    encoding: Option<&str>,
    project: &Project,
    media: &mut dyn FnMut(&str) -> Option<StoredFile>,
) -> Result<Import, ReadError> {
    if bytes.len() > MAX_TEXT {
        return Err(ReadError::TooLarge);
    }
    let digest = Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        });
    let fingerprint = format!("sha256 {digest}");
    let same = project
        .sources()
        .find(|(_, s)| s.note.contains(&fingerprint));
    if let Some((id, _)) = same {
        return Err(ReadError::Again(id));
    }

    let Decoded {
        text,
        encoding,
        guessed,
        broken,
    } = text::decode(bytes, encoding)?;
    let text = text::clean(&text);
    let mut report = Report::default();
    if broken > 0 {
        let why = format!("not {encoding}; try another `--encoding`");
        report.add(
            Fate::Lost,
            "unreadable characters",
            &why,
            format!("{broken} of them"),
        );
    }
    let roots = tree::parse(&text, &mut report);
    let head = roots
        .first()
        .filter(|n| n.tag == "HEAD")
        .ok_or(ReadError::NotGedcom)?;

    let budget = 4 * bytes.len() + (1 << 20);
    let mut all = Importer::new(project, media, &roots, report, budget);
    let version = head.child("GEDC").map_or("", |g| g.get("VERS"));
    let program = head.child("SOUR").map_or(String::new(), |source| {
        let name = Some(source.get("NAME")).filter(|n| !n.is_empty());
        let name = name.unwrap_or_else(|| source.text());
        short(&format!("{name} {}", source.get("VERS")))
    });
    let mut about = format!("GEDCOM {}", short(version));
    if !program.trim().is_empty() {
        let _ = write!(about, " by {program}");
    }
    all.header(head, name, &format!("{about}\n{fingerprint}"));

    let mut import = Families {
        all,
        links: BTreeMap::new(),
        partner_in: HashMap::new(),
        parents: BTreeMap::new(),
    };
    import.records(&roots);
    import.break_circles();
    let all = import.all;
    let counts = Kind::ALL.map(|kind| (kind, all.count(kind)));
    let (ops, report) = all.finish();
    Ok(Import {
        known: known(project, &ops),
        ops,
        report,
        about: format!("{about}, {encoding}"),
        guessed,
        counts: counts.into_iter().filter(|(_, n)| *n > 0).collect(),
    })
}

/// People of the batch who look like people of the project.
fn known(project: &Project, ops: &[Op]) -> Vec<(String, Id)> {
    let mut there = HashMap::new();
    for (id, person) in project.persons() {
        if let Some(born) = project.born(id) {
            there.insert((fold(&person.name), born.year()), id);
        }
    }
    let mut names = HashMap::new();
    let mut found = Vec::new();
    for op in ops {
        let Op::Create {
            kind,
            handle: Some(handle),
            data,
        } = op
        else {
            continue;
        };
        let text = |field: &str| data.get(field).and_then(Value::as_str).unwrap_or_default();
        if *kind == Kind::Person {
            names.insert(handle.as_str(), text("name"));
        } else if *kind == Kind::Claim && matches!(text("kind"), "birth" | "baptism") {
            let date = text("date").parse::<pramen_core::HistoricalDate>();
            if let (Some(name), Ok(date)) = (names.get(text("person")), date)
                && let Some(id) = there.get(&(fold(name), date.year()))
                && !found.iter().any(|(_, known)| known == id)
            {
                found.push(((*name).to_owned(), *id));
            }
        }
    }
    found
}

struct Name {
    full: String,
    given: String,
    surname: String,
}

/// `Jan /Novák/ jr.`: the surname stands between slashes, wherever the language puts it.
fn read_name(node: &Node) -> Name {
    let tidy = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let (before, rest) = node.text().split_once('/').unwrap_or((node.text(), ""));
    let (surname, after) = rest.split_once('/').unwrap_or((rest, ""));
    let piece = |tag| tidy(&node.get(tag).replace(',', " "));
    let or = |first: String, second: String| if first.is_empty() { second } else { first };
    let mut full = tidy(&format!("{before} {surname} {after}").replace('/', " "));
    if full.is_empty() {
        let pieces = ["NPFX", "GIVN", "SPFX", "SURN", "NSFX"].map(piece);
        full = tidy(&pieces.join(" "));
    }
    let prefix = node.get("NPFX");
    let unprefixed = before.trim().strip_prefix(prefix).unwrap_or(before);
    let stated = if unprefixed.trim().is_empty() {
        after
    } else {
        unprefixed
    };
    Name {
        given: or(piece("GIVN"), tidy(stated)),
        surname: if node.get("SPFX").is_empty() {
            or(piece("SURN"), tidy(surname))
        } else {
            or(tidy(surname), piece("SURN"))
        },
        full,
    }
}

impl<'a> Importer<'a, '_> {
    /// The file itself is the source of whatever it states without one.
    fn header(&mut self, head: &'a Node<'a>, name: &str, about: &str) {
        let mut fields = Fields::new();
        set(
            &mut fields,
            "title",
            &format!("GEDCOM file {}", short(name)),
        );
        fields.insert("quality".into(), "secondary".into());
        set(&mut fields, "note", about);
        for child in &head.children {
            match child.tag {
                "GEDC" | "CHAR" | "DEST" | "SCHMA" | "FILE" | "SUBN" | "LANG" | "SOUR" => {}
                "PLAC" => self.place_form = short(child.get("FORM")),
                "DATE" => append(&mut fields, "note", &format!("Written on {}", child.text())),
                "SUBM" => {
                    if let Some(person) = self.follow("HEAD", child, &["SUBM"]) {
                        append(
                            &mut fields,
                            "note",
                            &format!("Compiled by {}", person.get("NAME")),
                        );
                        for contact in person.children.iter().filter(|c| c.tag != "NAME") {
                            self.lost("SUBM", contact, "contact details of whoever made the file");
                        }
                    }
                }
                "NOTE" | "SNOTE" => {
                    let text = self.note("HEAD", child);
                    append(&mut fields, "note", &text);
                }
                _ => self.leftover("HEAD", child, &mut fields, "note"),
            }
        }
        let source = self.create(Kind::Source, fields);
        let mut fields = Fields::new();
        set(
            &mut fields,
            "title",
            &format!("What {} states without a source", short(name)),
        );
        fields.insert("source".into(), self.handle(source).into());
        fields.insert("kind".into(), "report".into());
        self.fallback = self.create(Kind::Record, fields);
    }

    fn claim(&mut self, person: usize, kind: ClaimKind, detail: Detail) -> usize {
        let Detail {
            mut fields, cites, ..
        } = detail;
        let certainty = certainty(&cites, &mut fields);
        fields.insert("person".into(), self.handle(person).into());
        fields.insert("kind".into(), kind.as_str().into());
        fields.insert("certainty".into(), certainty.into());
        let records: BTreeSet<usize> = cites.iter().map(|c| c.record).collect();
        let records = if records.is_empty() {
            [self.fallback].into()
        } else {
            records
        };
        let records: Vec<String> = records.into_iter().map(|at| self.handle(at)).collect();
        fields.insert("records".into(), records.into());
        self.create(Kind::Claim, fields)
    }

    fn name(&mut self, person: usize, node: &'a Node<'a>, first: bool, fields: &mut Fields) {
        let name = read_name(node);
        let mut detail = Detail::default();
        let mut others = Vec::new();
        for child in &node.children {
            match child.tag {
                "TYPE" => {
                    let phrase = child.get("PHRASE");
                    let kind = if phrase.is_empty() {
                        child.text()
                    } else {
                        phrase
                    };
                    detail.kind = kind.to_lowercase();
                }
                "SOUR" => detail.cites.extend(self.cite("INDI.NAME", child)),
                "NOTE" | "SNOTE" => {
                    let text = self.note("INDI.NAME", child);
                    append(&mut detail.fields, "note", &text);
                }
                "NICK" | "FONE" | "ROMN" | "TRAN" | "_MARNM" => others.push(child),
                "GIVN" | "SURN" | "NPFX" | "SPFX" | "NSFX" if name.full.contains(child.text()) => {}
                "GIVN" | "SURN" if child.text().contains(',') => {}
                _ => self.leftover("INDI.NAME", child, &mut detail.fields, "note"),
            }
        }
        for other in others {
            let mut detail = Detail {
                cites: self.share("INDI.NAME", other.line, &detail.cites),
                ..Detail::default()
            };
            let value = read_name(other).full;
            if value.is_empty() {
                continue;
            }
            set(&mut detail.fields, "value", &value);
            let kind = match other.tag {
                "NICK" => "nickname",
                "_MARNM" => "married",
                _ => "script",
            };
            detail.fields.insert("name_type".into(), kind.into());
            for child in &other.children {
                if !matches!(child.tag, "GIVN" | "SURN" | "NPFX" | "SPFX" | "NSFX") {
                    append(&mut detail.fields, "note", &self.flat(child));
                }
            }
            self.claim(person, ClaimKind::Name, detail);
        }
        let kind = match detail.kind.as_str() {
            "birth" | "maiden" => "birth",
            "immigrant" | "changed" => "changed",
            kind @ ("married" | "farm" | "religious" | "nickname" | "script") => kind,
            _ => "",
        };
        if kind.is_empty() && !matches!(detail.kind.as_str(), "" | "aka") {
            let text = format!("Type of name: {}", detail.kind);
            append(&mut detail.fields, "note", &text);
        }
        if first && matches!(kind, "" | "birth") {
            // The name everybody goes by needs no claim, only what is said about it.
            for cited in &detail.cites {
                self.mention(cited, person);
            }
            append(fields, "note", note_of(&detail));
            return;
        }
        if name.full.is_empty() {
            self.lost("INDI", node, "an empty name");
        } else if kind.is_empty() && detail.cites.is_empty() && detail.fields.is_empty() {
            push(fields, "variants", plain(&name.full).into());
        } else {
            set(&mut detail.fields, "value", &name.full);
            if !kind.is_empty() {
                detail.fields.insert("name_type".into(), kind.into());
            }
            self.claim(person, ClaimKind::Name, detail);
        }
    }

    /// A fact or event of one person. `words` name it if there is no kind of claim for it.
    fn event(&mut self, person: usize, node: &'a Node<'a>, kind: ClaimKind, words: &str) {
        let path = format!("INDI.{}", node.tag);
        let lasting = matches!(
            kind,
            ClaimKind::Residence | ClaimKind::Occupation | ClaimKind::Military
        );
        let mut detail = self.detail(&path, node, lasting, &[person]);
        Self::compose(node, kind, words, &mut detail);
        if matches!(node.tag, "IDNO" | "SSN") {
            detail.fields.insert("visible_to".into(), json!([]));
        }
        if says_nothing(node, &detail) {
            // Everybody was born; for the rest the standard says that a bare tag states nothing.
            if node.text() != "Y" {
                self.lost("INDI", node, "states nothing: no text, date, place or `Y`");
            }
            return;
        }
        self.claim(person, kind, detail);
    }

    /// Puts the text of a fact where the claim has a place for it.
    fn compose(node: &Node, kind: ClaimKind, words: &str, detail: &mut Detail) {
        let text = Some(node.text()).filter(|t| !matches!(*t, "Y" | "N"));
        let text = text.unwrap_or_default();
        let fields = &mut detail.fields;
        let mut kind_text = std::mem::take(&mut detail.kind);
        match kind {
            ClaimKind::Event | ClaimKind::Partner => {
                let free = matches!(node.tag, "EVEN" | "FACT");
                let generic = matches!(kind_text.as_str(), "Event" | "Partnership");
                let label = if free && !generic {
                    std::mem::take(&mut kind_text)
                } else {
                    words.to_owned()
                };
                let parts = [label.as_str(), text].into_iter().filter(|t| !t.is_empty());
                let mut value = parts.collect::<Vec<_>>().join(": ");
                if value.is_empty() && kind == ClaimKind::Event {
                    "Event".clone_into(&mut value);
                }
                set(fields, "value", &value);
                if free {
                    kind_text.clear();
                }
            }
            ClaimKind::Residence | ClaimKind::Occupation | ClaimKind::Marriage
                if text.is_empty() =>
            {
                set(fields, "value", &std::mem::take(&mut kind_text));
            }
            ClaimKind::Residence
            | ClaimKind::Occupation
            | ClaimKind::Military
            | ClaimKind::Origin => {
                set(fields, "value", text);
            }
            ClaimKind::Divorce if !words.is_empty() => set(fields, "value", words),
            ClaimKind::Death => {
                set(fields, "value", node.get("CAUS"));
                append(fields, "note", text);
            }
            _ => append(fields, "note", text),
        }
        if !kind_text.is_empty() && !matches!(kind, ClaimKind::Military | ClaimKind::Origin) {
            append(fields, "note", &format!("Type: {kind_text}"));
        }
    }

    /// `ALIA` points to somebody who may be the same person: an open question, not a fact.
    fn same_person(&mut self, person: usize, node: &'a Node<'a>, fields: &mut Fields) {
        if node.pointer.is_none() {
            // Older programs put another name there.
            let name = read_name(node).full;
            if !name.is_empty() {
                push(fields, "variants", plain(&name).into());
            }
            return;
        }
        let other = self.follow("INDI", node, &["INDI"]);
        let Some(other) = other.and_then(|n| self.people.get(n.xref).copied()) else {
            return;
        };
        let names = [person, other].map(|at| short(self.text_of(at, "name")));
        let mut question = Fields::new();
        let title = format!("Are {} and {} the same person?", names[0], names[1]);
        set(&mut question, "title", &title);
        let people = [person, other].map(|at| self.handle(at));
        question.insert("persons".into(), json!(people));
        set(&mut question, "text", node.get("PHRASE"));
        self.create(Kind::Question, question);
    }
}

/// Whether only the tag itself is left, which states nothing without a `Y`.
fn says_nothing(node: &Node, detail: &Detail) -> bool {
    let stated = node.text() == "Y" && !matches!(node.tag, "BIRT" | "CHR" | "BAPM");
    let words_only = |(key, _): (&String, &Value)| key == "value" && node.text().is_empty();
    let named = !node.text().is_empty() || !node.get("TYPE").is_empty();
    let free = matches!(node.tag, "EVEN" | "FACT") && named;
    !stated && !free && detail.cites.is_empty() && detail.fields.iter().all(words_only)
}

fn person_event(node: &Node) -> Option<(ClaimKind, &'static str)> {
    Some(match node.tag {
        "BIRT" => (ClaimKind::Birth, ""),
        "CHR" | "BAPM" => (ClaimKind::Baptism, ""),
        "DEAT" => (ClaimKind::Death, ""),
        "BURI" => (ClaimKind::Burial, ""),
        "RESI" => (ClaimKind::Residence, ""),
        "OCCU" => (ClaimKind::Occupation, ""),
        "_MILT" | "_MILI" | "MILI" | "_MIL" => (ClaimKind::Military, ""),
        "EVEN" | "FACT" => match node.get("TYPE") {
            "Origin" => (ClaimKind::Origin, ""),
            "Military" | "Military service" | "Military Service" => (ClaimKind::Military, ""),
            _ => (ClaimKind::Event, ""),
        },
        tag => (ClaimKind::Event, labels::words(tag, false)?),
    })
}

fn family_event(tag: &str) -> Option<(ClaimKind, &'static str)> {
    Some(match tag {
        "MARR" => (ClaimKind::Marriage, ""),
        "DIV" => (ClaimKind::Divorce, ""),
        "ANUL" => (ClaimKind::Divorce, "annulment"),
        "EVEN" | "FACT" => (ClaimKind::Partner, ""),
        tag => (ClaimKind::Partner, labels::words(tag, true)?),
    })
}

fn parentage(text: &str) -> Option<&'static str> {
    Some(match text.to_lowercase().as_str() {
        "birth" | "natural" | "biological" => "birth",
        "adopted" | "adoptive" => "adoptive",
        "foster" | "guardian" | "guardianship" => "foster",
        "step" => "step",
        _ => return None,
    })
}

impl<'a> Families<'a, '_> {
    fn records(&mut self, roots: &'a [Node<'a>]) {
        let known = [
            "HEAD", "INDI", "FAM", "SOUR", "TRLR", "REPO", "NOTE", "SNOTE", "OBJE", "SUBM", "SUBN",
        ];
        // Names first: others refer to them.
        for node in roots.iter().filter(|n| n.tag == "INDI") {
            let name = node.child("NAME").map(read_name);
            let mut fields = Fields::new();
            if let Some(name) = name.filter(|n| !n.full.is_empty()) {
                set(&mut fields, "name", &name.full);
                set(&mut fields, "given", &name.given);
                set(&mut fields, "surname", &name.surname);
            } else {
                set(&mut fields, "name", "Unknown");
                self.all
                    .changed("person without a name", node, "called Unknown");
            }
            let at = self.all.create(Kind::Person, fields);
            self.all.people.insert(node.xref, at);
        }
        for node in roots.iter().filter(|n| n.tag == "SOUR") {
            self.all.source(node);
        }
        let mut seen = BTreeSet::new();
        for node in roots.iter().filter(|n| n.tag == "INDI") {
            let at = self.all.people[node.xref];
            if seen.insert(at) {
                self.person(at, node);
            } else {
                self.all.lost("INDI", node, "an id used twice");
            }
        }
        for node in roots.iter().filter(|n| n.tag == "FAM") {
            self.family(node);
        }
        let unknown: Vec<&str> = self.links.keys().map(|(family, _)| *family).collect();
        for family in unknown {
            let place = format!("family {}", short(family));
            self.all.report.add(
                Fate::Lost,
                "INDI.FAMC",
                "the family is not in the file",
                place,
            );
        }
        for node in roots {
            if !known.contains(&node.tag) {
                self.all
                    .lost("0", node, "a kind of record pramen does not know");
            } else if matches!(node.tag, "REPO" | "NOTE" | "SNOTE" | "OBJE" | "SUBM")
                && !self.all.used.contains(node.xref)
            {
                self.all.lost("0", node, "nothing refers to it");
            }
        }
    }

    fn person(&mut self, at: usize, node: &'a Node<'a>) {
        let all = &mut self.all;
        let mut fields = all.fields(at).clone();
        let mut names = 0;
        for child in &node.children {
            match child.tag {
                "NAME" => {
                    all.name(at, child, names == 0, &mut fields);
                    names += 1;
                }
                "SEX" => match child.text().to_uppercase().as_str() {
                    "M" => drop(fields.insert("sex".into(), "male".into())),
                    "F" => drop(fields.insert("sex".into(), "female".into())),
                    "U" | "" => {}
                    _ => all.leftover("INDI", child, &mut fields, "note"),
                },
                "RESN" => all.restrict("INDI", child, &mut fields),
                "_LIVING" | "_LIV" if matches!(child.text(), "Y" | "true") => {
                    fields.insert("living".into(), true.into());
                    fields.insert("visible_to".into(), json!([]));
                }
                "_PRIV" | "_PRIVATE" if child.text() != "N" => {
                    fields.insert("visible_to".into(), json!([]));
                }
                "NOTE" | "SNOTE" => {
                    let text = all.note("INDI", child);
                    append(&mut fields, "note", &text);
                }
                "SOUR" => {
                    if let Some(cited) = all.cite("INDI", child) {
                        all.mention(&cited, at);
                    }
                }
                "OBJE" => {
                    let text = all.depict("INDI", child, &[at]);
                    append(&mut fields, "note", &text);
                }
                "FAMC" if child.pointer.is_some() => {
                    let link = Self::child_link(all, child);
                    let family = child.pointer.unwrap_or_default();
                    let entry = self.links.entry((family, at)).or_default();
                    entry.parentage = link.parentage.or(entry.parentage);
                    entry.certainty = link.certainty;
                    append(&mut entry.detail.fields, "note", note_of(&link.detail));
                }
                "FAMS" if child.pointer.is_some() => {
                    let family = child.pointer.unwrap_or_default();
                    self.partner_in.entry(family).or_default().push(at);
                    for child in &child.children {
                        all.leftover("INDI.FAMS", child, &mut fields, "note");
                    }
                }
                "ASSO" => Self::association(all, &mut self.parents, at, child),
                "ALIA" => all.same_person(at, child, &mut fields),
                "BIRT" | "CHR" | "ADOP"
                    if child.child("FAMC").is_some_and(|f| f.pointer.is_some()) =>
                {
                    Self::birth_in_family(all, &mut self.links, at, child);
                }
                _ => match person_event(child) {
                    Some((kind, words)) => all.event(at, child, kind, words),
                    None => all.leftover("INDI", child, &mut fields, "note"),
                },
            }
        }
        *all.fields(at) = fields;
    }

    fn child_link(all: &mut Importer<'a, '_>, node: &'a Node<'a>) -> Link<'a> {
        let mut link = Link::default();
        let fields = &mut link.detail.fields;
        for child in &node.children {
            match child.tag {
                "PEDI" => {
                    let phrase = child.get("PHRASE");
                    let text = if phrase.is_empty() {
                        child.text()
                    } else {
                        phrase
                    };
                    if text.eq_ignore_ascii_case("unknown") {
                        continue;
                    }
                    link.parentage = parentage(text).or_else(|| {
                        // Not a birth, but nothing we have a word for either.
                        all.changed("INDI.FAMC.PEDI", child, "taken as foster; see the note");
                        append(fields, "note", &format!("Relation to the parents: {text}"));
                        Some("foster")
                    });
                }
                "STAT" => match child.text().to_lowercase().as_str() {
                    "challenged" => link.certainty = Some("possible"),
                    "disproven" => link.certainty = Some("refuted"),
                    _ => {}
                },
                "NOTE" | "SNOTE" => {
                    let text = all.note("INDI.FAMC", child);
                    append(fields, "note", &text);
                }
                _ => all.leftover("INDI.FAMC", child, fields, "note"),
            }
        }
        link
    }

    /// A birth or adoption that names the family is evidence for the parents as well.
    fn birth_in_family(
        all: &mut Importer<'a, '_>,
        links: &mut BTreeMap<(&'a str, usize), Link<'a>>,
        at: usize,
        node: &'a Node<'a>,
    ) {
        let Some(family) = node.child("FAMC") else {
            return;
        };
        let link = links
            .entry((family.pointer.unwrap_or_default(), at))
            .or_default();
        if node.tag == "ADOP" {
            link.parentage = Some("adoptive");
            link.only = family.get("ADOP");
            let detail = all.detail("INDI.ADOP", node, false, &[at]);
            let notes = [note_of(&link.detail), note_of(&detail)].join("\n");
            link.detail.cites.extend(detail.cites);
            link.detail.fields.extend(detail.fields);
            link.detail.fields.remove("note");
            append(&mut link.detail.fields, "note", &notes);
            append(
                &mut link.detail.fields,
                "note",
                node.text().trim_matches('Y'),
            );
            return;
        }
        let kind = if node.tag == "BIRT" {
            ClaimKind::Birth
        } else {
            ClaimKind::Baptism
        };
        let mut detail = all.detail(&format!("INDI.{}", node.tag), node, false, &[at]);
        Importer::compose(node, kind, "", &mut detail);
        link.detail.cites.extend(detail.cites.iter().cloned());
        if !detail.fields.is_empty() {
            all.claim(at, kind, detail);
        }
    }

    /// A step-parent has no other place in GEDCOM 5.5.1; the rest are events that name somebody.
    fn association(
        all: &mut Importer<'a, '_>,
        parents: &mut BTreeMap<(usize, usize), (usize, usize)>,
        at: usize,
        node: &'a Node<'a>,
    ) {
        let (text, other) = all.associate("INDI", node);
        let mut detail = Detail::default();
        for child in &node.children {
            match child.tag {
                "ROLE" | "RELA" | "PHRASE" | "TYPE" => {}
                "SOUR" => detail.cites.extend(all.cite("INDI.ASSO", child)),
                "NOTE" | "SNOTE" => {
                    let said = all.note("INDI.ASSO", child);
                    append(&mut detail.fields, "note", &said);
                }
                _ => all.leftover("INDI.ASSO", child, &mut detail.fields, "note"),
            }
        }
        let role = text.split(':').next().unwrap_or_default().to_lowercase();
        let step = matches!(
            role.replace('-', "").as_str(),
            "stepparent" | "stepfather" | "stepmother"
        );
        match other.filter(|other| step && *other != at) {
            Some(parent) if !parents.contains_key(&(at, parent)) => {
                detail
                    .fields
                    .insert("other".into(), all.handle(parent).into());
                detail.fields.insert("parentage".into(), "step".into());
                let claim = all.claim(at, ClaimKind::Parent, detail);
                parents.insert((at, parent), (claim, node.line));
            }
            _ => {
                set(&mut detail.fields, "value", &text);
                all.claim(at, ClaimKind::Event, detail);
            }
        }
    }

    fn family(&mut self, node: &'a Node<'a>) {
        let all = &mut self.all;
        let mut spouses: Vec<(usize, &str)> = Vec::new();
        let mut children: Vec<(usize, Option<&'a Node<'a>>, usize)> = Vec::new();
        let mut events = Vec::new();
        let mut own = Detail::default();
        for child in &node.children {
            match child.tag {
                "HUSB" | "WIFE" | "CHIL" => {
                    let target = all.follow("FAM", child, &["INDI"]);
                    let Some(at) = target.and_then(|n| all.people.get(n.xref).copied()) else {
                        continue;
                    };
                    if child.tag == "CHIL" {
                        children.push((at, Some(child), child.line));
                        continue;
                    }
                    if spouses.iter().any(|(known, _)| *known == at) {
                        all.lost("FAM", child, "the same person twice in one couple");
                    } else if spouses.len() == 2 {
                        all.lost("FAM", child, "a third partner in one family");
                    } else {
                        spouses.push((at, child.tag));
                    }
                }
                "NOTE" | "SNOTE" => {
                    let text = all.note("FAM", child);
                    append(&mut own.fields, "note", &text);
                }
                "SOUR" => own.cites.extend(all.cite("FAM", child)),
                "RESN" => all.restrict("FAM", child, &mut own.fields),
                tag if family_event(tag).is_some() => events.push(child),
                "OBJE" => events.push(child),
                _ => all.leftover("FAM", child, &mut own.fields, "note"),
            }
        }
        // Some programs write a link on one side only.
        for at in self.partner_in.remove(node.xref).unwrap_or_default() {
            if spouses.len() < 2 && !spouses.iter().any(|(known, _)| *known == at) {
                let slot = if all.text_of(at, "sex") == "female" {
                    "WIFE"
                } else {
                    "HUSB"
                };
                spouses.push((at, slot));
            }
        }
        let mine = (node.xref, 0)..=(node.xref, usize::MAX);
        let linked: Vec<usize> = self
            .links
            .range(mine)
            .map(|((_, child), _)| *child)
            .collect();
        let listed: BTreeSet<usize> = children.iter().map(|(at, _, _)| *at).collect();
        let unlisted = linked.into_iter().filter(|at| !listed.contains(at));
        children.extend(unlisted.map(|at| (at, None, node.line)));

        let couple: Vec<usize> = spouses.iter().map(|(at, _)| *at).collect();
        let hidden = own.fields.remove("visible_to");
        let claims = Self::couple_events(all, &couple, &events, &mut own, hidden.as_ref());
        let mut by_birth = false;
        for (child, chil, line) in children {
            let link = self.links.remove(&(node.xref, child)).unwrap_or_default();
            by_birth |= self.child(child, chil, line, &link, &spouses, &own, hidden.as_ref());
        }
        self.couple(
            node,
            &couple,
            claims.first().copied(),
            own,
            hidden,
            by_birth,
        );
    }

    /// Claims about the couple for the events of a family.
    fn couple_events(
        all: &mut Importer<'a, '_>,
        couple: &[usize],
        events: &[&'a Node<'a>],
        own: &mut Detail,
        hidden: Option<&Value>,
    ) -> Vec<usize> {
        let mut claims = Vec::new();
        for event in events {
            let Some((kind, words)) = family_event(event.tag) else {
                let text = all.depict("FAM", event, couple);
                append(&mut own.fields, "note", &text);
                continue;
            };
            let path = format!("FAM.{}", event.tag);
            let mut detail = all.detail(&path, event, event.tag == "RESI", couple);
            Importer::compose(event, kind, words, &mut detail);
            if says_nothing(event, &detail) && event.text() != "Y" {
                all.lost("FAM", event, "states nothing: no text, date, place or `Y`");
                continue;
            }
            if let Some(hidden) = hidden {
                detail.fields.insert("visible_to".into(), hidden.clone());
            }
            if detail.cites.is_empty() {
                detail.cites = all.share("FAM", event.line, &own.cites);
            }
            match *couple {
                [one, other] => {
                    detail
                        .fields
                        .insert("other".into(), all.handle(other).into());
                    claims.push(all.claim(one, kind, detail));
                }
                [one] => {
                    let what = match kind {
                        ClaimKind::Marriage => "Marriage",
                        ClaimKind::Divorce => "Divorce",
                        _ => "",
                    };
                    let said = detail.fields.get("value").and_then(Value::as_str);
                    let parts = [what, said.unwrap_or_default()].into_iter();
                    let value: Vec<&str> = parts.filter(|p| !p.is_empty()).collect();
                    let value = value.join(": ");
                    set(
                        &mut detail.fields,
                        "value",
                        if value.is_empty() {
                            "Partnership"
                        } else {
                            &value
                        },
                    );
                    claims.push(all.claim(one, ClaimKind::Event, detail));
                }
                _ => all.lost("FAM", event, "a family without partners"),
            }
        }
        claims
    }

    /// Links a child to the partners of a family. Says whether both are its parents by birth.
    #[allow(clippy::too_many_arguments)]
    fn child(
        &mut self,
        child: usize,
        chil: Option<&'a Node<'a>>,
        line: usize,
        by: &Link<'a>,
        spouses: &[(usize, &str)],
        family: &Detail,
        hidden: Option<&Value>,
    ) -> bool {
        let mut births = 0;
        for &(parent, slot) in spouses {
            let mut detail = by.detail.clone();
            let mut certainty = by.certainty;
            let mut kind = by.parentage.unwrap_or("birth");
            let other_adopted = matches!(by.only, "HUSB" | "WIFE") && by.only != slot;
            if other_adopted {
                kind = "birth";
                detail = Detail::default();
            }
            // Family Tree Maker and Ancestry say it at the child, for each parent.
            let relation = if slot == "HUSB" { "_FREL" } else { "_MREL" };
            let stated = chil.map_or("", |c| c.get(relation));
            if let Some(stated) = parentage(stated) {
                kind = stated;
            } else if !stated.is_empty() {
                append(
                    &mut detail.fields,
                    "note",
                    &format!("Relation to this parent: {stated}"),
                );
                certainty = certainty.or(Some("possible"));
            }
            births += usize::from(kind == "birth");
            if parent == child {
                let place = line_no(line);
                self.all
                    .report
                    .add(Fate::Lost, "FAM.CHIL", "a child of itself", place);
                continue;
            }
            if let Some(&(known, _)) = self.parents.get(&(child, parent)) {
                // In the family of a step-parent the other one is the parent by birth, stated elsewhere.
                if kind == "birth" {
                    self.all.fields(known).remove("parentage");
                }
                continue;
            }
            if detail.cites.is_empty() {
                detail.cites = self.all.share("FAM.CHIL", line, &family.cites);
            }
            if let Some(hidden) = hidden {
                detail.fields.insert("visible_to".into(), hidden.clone());
            }
            detail
                .fields
                .insert("other".into(), self.all.handle(parent).into());
            detail.fields.insert("parentage".into(), kind.into());
            let claim = self.all.claim(child, ClaimKind::Parent, detail);
            if let Some(certainty) = certainty {
                self.all
                    .fields(claim)
                    .insert("certainty".into(), certainty.into());
            }
            self.parents.insert((child, parent), (claim, line));
        }
        for extra in chil.iter().flat_map(|c| &c.children) {
            if !matches!(extra.tag, "_FREL" | "_MREL") {
                self.all
                    .lost("FAM.CHIL", extra, "details of a link to a child");
            }
        }
        births == 2
    }

    /// What is said about the family itself, and the couple if nothing else states it.
    fn couple(
        &mut self,
        node: &'a Node<'a>,
        couple: &[usize],
        first: Option<usize>,
        mut own: Detail,
        hidden: Option<Value>,
        by_birth: bool,
    ) {
        let all = &mut self.all;
        let said = note_of(&own).to_owned();
        match (couple, first) {
            (_, Some(first)) => append(all.fields(first), "note", &said),
            (&[one, other], None) if !by_birth || !said.is_empty() || !own.cites.is_empty() => {
                own.fields.insert("other".into(), all.handle(other).into());
                if let Some(hidden) = hidden {
                    own.fields.insert("visible_to".into(), hidden);
                }
                all.claim(one, ClaimKind::Partner, own);
            }
            // On the person everybody would see it.
            (&[one], None) if hidden.is_some() && !said.is_empty() => {
                set(&mut own.fields, "value", "Partnership");
                own.fields.extend(hidden.map(|h| ("visible_to".into(), h)));
                all.claim(one, ClaimKind::Event, own);
            }
            (&[one], None) => {
                append(all.fields(one), "note", &said);
                for cited in &own.cites {
                    all.mention(cited, one);
                }
            }
            (&[], None) if !said.is_empty() => {
                all.lost("0", node, "notes of a family without partners");
            }
            _ => {}
        }
    }

    /// Drops links that would make somebody their own ancestor, since one of them refuses the whole file.
    fn break_circles(&mut self) {
        let mut parents: HashMap<usize, Vec<usize>> = HashMap::new();
        for (child, parent) in self.parents.keys() {
            parents.entry(*child).or_default().push(*parent);
        }
        // Depth first without recursion: `true` while the search is still above the person.
        let mut open: HashMap<usize, bool> = HashMap::new();
        for &start in parents.keys() {
            let mut path = vec![(start, 0)];
            if open.contains_key(&start) {
                continue;
            }
            open.insert(start, true);
            while let Some((person, next)) = path.last_mut() {
                let person = *person;
                let Some(&parent) = parents.get(&person).and_then(|p| p.get(*next)) else {
                    open.insert(person, false);
                    path.pop();
                    continue;
                };
                *next += 1;
                match open.get(&parent) {
                    Some(true) => {
                        let (claim, line) = self.parents[&(person, parent)];
                        self.all.drop(claim);
                        let names = [person, parent].map(|at| short(self.all.text_of(at, "name")));
                        let place = format!("line {line}: {} child of {}", names[0], names[1]);
                        let why = "would make them their own ancestor";
                        self.all
                            .report
                            .add(Fate::Lost, "link to a parent", why, place);
                    }
                    Some(false) => {}
                    None => {
                        open.insert(parent, true);
                        path.push((parent, 0));
                    }
                }
            }
        }
    }
}

fn note_of(detail: &Detail) -> &str {
    let note = detail.fields.get("note").and_then(Value::as_str);
    note.unwrap_or_default()
}
