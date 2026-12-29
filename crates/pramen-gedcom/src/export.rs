//! From a project to a GEDCOM file.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fmt::Write as _,
};

use pramen_core::{
    HistoricalDate, Id, Kind, PUBLIC, Project, cite,
    date::PartialDate,
    model::{
        Certainty, Claim, ClaimKind, NameType, Parentage, Person, Quality, Record, RecordKind, Sex,
    },
};

use crate::{DOUBT, Fate, NAMED, Report, Version, date, gedzip::media_path, labels, text};

/// Characters of text on one line of 5.5.1, which allows 255 with everything around it.
const LINE_LENGTH: usize = 200;

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub version: Version,
    pub today: PartialDate,
}

#[derive(Debug)]
pub struct Export {
    pub text: String,
    pub report: Report,
    /// Files the text refers to, with the path it gives them.
    pub files: Vec<(String, Id)>,
}

/// Name of whoever has none because they may be alive.
const LIVING: &str = "Living";

/// Whether only some may see something, rather than everybody.
fn is_limited(visible_to: Option<&Vec<String>>) -> bool {
    visible_to.is_some_and(|groups| !groups.iter().any(|group| group == PUBLIC))
}

/// Writes everything in `project` that GEDCOM has a place for. What strangers should not see has to be gone
/// from it before, see [`Project::seen_by`]. People who are left without a name are called `Living`.
pub fn export(project: &Project, options: Options) -> Export {
    let mut writer = Writer {
        project,
        version: options.version,
        out: String::new(),
        report: Report::default(),
        families: Vec::new(),
        child_in: HashMap::new(),
        partner_in: HashMap::new(),
        repositories: BTreeMap::new(),
        cited: BTreeSet::new(),
        places: BTreeSet::new(),
    };
    writer.find_families();
    writer.header(options.today);
    // Many programs open a file at its first person.
    let root = project.root.filter(|root| project.person(*root).is_some());
    let rest = project.persons().map(|(id, _)| id);
    let people: Vec<Id> = root
        .into_iter()
        .chain(rest.filter(|id| Some(*id) != root))
        .collect();
    for id in people {
        writer.person(id);
    }
    for index in 0..writer.families.len() {
        writer.family(index);
    }
    writer.sources();
    let files = writer.files();
    writer.line(0, "TRLR", "");
    writer.left_behind();
    Export {
        text: writer.out,
        report: writer.report,
        files,
    }
}

#[derive(Default)]
struct Family {
    partners: Vec<Id>,
    /// Claims about the couple.
    couple: Vec<Id>,
    children: Vec<Child>,
}

/// A child in a family with the claims that make it one.
struct Child {
    person: Id,
    parentage: Parentage,
    claims: Vec<Id>,
}

struct Writer<'a> {
    project: &'a Project,
    version: Version,
    out: String,
    report: Report,
    families: Vec<Family>,
    /// Positions in `families` and in its children.
    child_in: HashMap<Id, Vec<(usize, usize)>>,
    partner_in: HashMap<Id, Vec<usize>>,
    repositories: BTreeMap<&'a str, usize>,
    cited: BTreeSet<Id>,
    places: BTreeSet<Id>,
}

impl Writer<'_> {
    // Lines

    /// A line whose value is part of the format: a pointer, a date, a keyword.
    fn line(&mut self, level: u8, tag: &str, value: &str) {
        let space = if value.is_empty() { "" } else { " " };
        let _ = writeln!(self.out, "{level} {tag}{space}{value}");
    }

    /// Text of any length, on as many lines as it needs. Nothing if it is empty.
    fn text(&mut self, level: u8, tag: &str, value: &str) {
        let value = text::clean(value.trim());
        if value.is_empty() {
            return;
        }
        for (n, line) in value.split('\n').enumerate() {
            let line = line.trim_end_matches('\r');
            let (level, tag) = if n == 0 {
                (level, tag)
            } else {
                (level + 1, "CONT")
            };
            match self.version {
                Version::V7 => {
                    let escape = if line.starts_with('@') { "@" } else { "" };
                    self.line(level, tag, &format!("{escape}{line}"));
                }
                Version::V551 => {
                    let line = line.replace('@', "@@");
                    let mut pieces = pieces(&line).into_iter();
                    self.line(level, tag, pieces.next().unwrap_or_default());
                    let below = if n == 0 { level + 1 } else { level };
                    for piece in pieces {
                        self.line(below, "CONC", piece);
                    }
                }
            }
        }
    }

    /// A value from a fixed list, which 7.0 writes in capitals and 5.5.1 in small letters.
    fn keyword(&mut self, level: u8, tag: &str, value: &str) {
        match self.version {
            Version::V7 => self.line(level, tag, &value.to_uppercase()),
            Version::V551 => self.line(level, tag, &value.to_lowercase()),
        }
    }

    fn lost(&mut self, what: &str, why: &str, id: Id) {
        self.report.add(Fate::Lost, what, why, id.to_string());
    }

    fn changed(&mut self, what: &str, why: &str, id: Id) {
        self.report.add(Fate::Changed, what, why, id.to_string());
    }

    /// Text without ids, which mean nothing outside the project.
    fn readable(&self, text: &str) -> String {
        let mut out = text.to_owned();
        for (range, id) in cite::citations(text).into_iter().rev() {
            // `[the miller](P4)` says it already.
            let link = text[..range.start]
                .rfind('(')
                .filter(|at| text[..*at].ends_with(']'));
            if let Some(at) = link.filter(|at| !text[*at..range.start].contains([')', '['])) {
                let end = text[range.end..]
                    .find(')')
                    .map_or(text.len(), |n| range.end + n + 1);
                let label = text[..at].rfind('[').unwrap_or(at);
                if out.get(label..end) == text.get(label..end) {
                    out.replace_range(label..end, &text[label + 1..at - 1]);
                }
            } else {
                out.replace_range(range, &self.title(id));
            }
        }
        out
    }

    fn title(&self, id: Id) -> String {
        let project = self.project;
        let title = match id.kind {
            Kind::Person => project.person(id).map(|p| p.name.as_str()),
            Kind::Source => project.source(id).map(|s| s.title.as_str()),
            Kind::Record => project.record(id).map(|r| r.title.as_str()),
            Kind::Place => project.place(id).map(|p| p.name.as_str()),
            Kind::Question => project.question(id).map(|q| q.title.as_str()),
            _ => None,
        };
        title.map_or_else(|| id.to_string(), str::to_owned)
    }

    // Head

    fn header(&mut self, today: PartialDate) {
        let today = date::write(HistoricalDate::On(today), false, self.version);
        self.line(0, "HEAD", "");
        if self.version == Version::V7 {
            self.line(1, "GEDC", "");
            self.line(2, "VERS", "7.0");
        }
        self.line(1, "SOUR", "pramen");
        self.line(2, "VERS", env!("CARGO_PKG_VERSION"));
        self.line(2, "NAME", "pramen");
        self.line(1, "DATE", &today);
        self.line(1, "SUBM", "@U1@");
        if self.version == Version::V551 {
            self.line(1, "GEDC", "");
            self.line(2, "VERS", "5.5.1");
            self.line(2, "FORM", "LINEAGE-LINKED");
            self.line(1, "CHAR", "UTF-8");
        }
        self.line(0, "@U1@ SUBM", "");
        let title = if self.project.title.trim().is_empty() {
            "Unknown"
        } else {
            &self.project.title
        };
        self.text(1, "NAME", title);
    }

    // Families

    fn find_families(&mut self) {
        let project = self.project;
        let mut index: HashMap<Vec<Id>, usize> = HashMap::new();
        let mut family = |families: &mut Vec<Family>, mut partners: Vec<Id>| {
            partners.sort_unstable();
            *index.entry(partners).or_insert_with_key(|partners| {
                families.push(Family {
                    partners: partners.clone(),
                    ..Family::default()
                });
                families.len() - 1
            })
        };
        for (id, claim) in project.claims() {
            let couple = claim.kind.is_link() && claim.kind != ClaimKind::Parent;
            if let Some(other) = claim
                .other
                .filter(|_| couple && claim.certainty != Certainty::Refuted)
            {
                let at = family(&mut self.families, vec![claim.person, other]);
                self.families[at].couple.push(id);
            }
        }
        for (child, _) in project.persons() {
            for parentage in [Parentage::Birth, Parentage::Adoptive, Parentage::Foster] {
                // Best first, so that the likeliest parents form the couple.
                let mut parents: Vec<(Id, Id)> = parent_claims(project, child)
                    .filter(|(_, c)| c.parentage == parentage)
                    .filter_map(|(id, c)| Some((id, c.other?)))
                    .collect();
                while !parents.is_empty() {
                    let (claim, parent) = parents.remove(0);
                    let sex = |id| project.person(id).map_or(Sex::Unknown, |p| p.sex);
                    let fits = |other: Id| {
                        let differ = sex(parent) == Sex::Unknown || sex(parent) != sex(other);
                        let couple =
                            parentage.is_birth() || project.partners(parent).contains(&other);
                        other != parent && differ && couple
                    };
                    let second = parents.iter().position(|(_, other)| fits(*other));
                    let second = second.map(|at| parents.remove(at));
                    let partners = [Some(parent), second.map(|s| s.1)]
                        .into_iter()
                        .flatten()
                        .collect();
                    let at = family(&mut self.families, partners);
                    let claims = [Some(claim), second.map(|s| s.0)]
                        .into_iter()
                        .flatten()
                        .collect();
                    let children = &mut self.families[at].children;
                    self.child_in
                        .entry(child)
                        .or_default()
                        .push((at, children.len()));
                    children.push(Child {
                        person: child,
                        parentage,
                        claims,
                    });
                }
            }
        }
        for (at, family) in self.families.iter().enumerate() {
            for partner in &family.partners {
                self.partner_in.entry(*partner).or_default().push(at);
            }
        }
    }

    fn family(&mut self, at: usize) {
        let project = self.project;
        let family = std::mem::take(&mut self.families[at]);
        self.line(0, &format!("@FAM{}@ FAM", at + 1), "");
        let sex = |id: Id| project.person(id).map_or(Sex::Unknown, |p| p.sex);
        let mut partners = family.partners;
        // 7.0 says that the tags do not state a sex, but programs believe they do.
        let wife_first = match partners[..] {
            [one] => sex(one) == Sex::Female,
            [one, other] => {
                sex(one) != sex(other) && (sex(one) == Sex::Female || sex(other) == Sex::Male)
            }
            _ => false,
        };
        if wife_first {
            partners.reverse();
        }
        let tags = if wife_first && partners.len() == 1 {
            ["WIFE", ""]
        } else {
            ["HUSB", "WIFE"]
        };
        for (partner, tag) in partners.iter().zip(tags) {
            self.line(1, tag, &format!("@{partner}@"));
        }
        for child in &family.children {
            self.line(1, "CHIL", &format!("@{}@", child.person));
        }
        for id in family.couple {
            let Some(claim) = project.claim(id) else {
                continue;
            };
            let value = claim.value.as_str();
            match claim.kind {
                ClaimKind::Marriage => self.event("MARR", "", value, id, claim, None),
                ClaimKind::Divorce if value == "annulment" => {
                    self.event("ANUL", "", "", id, claim, None);
                }
                ClaimKind::Divorce => self.event("DIV", "", value, id, claim, None),
                _ => match labels::tag(value, true) {
                    Some((tag, text)) => self.event(tag, text, "", id, claim, None),
                    // A family with two partners says that they are a couple.
                    None if value.is_empty()
                        && claim.records.is_empty()
                        && claim.note.is_empty() => {}
                    None => self.event("EVEN", value, "Partnership", id, claim, None),
                },
            }
        }
    }

    // People

    fn person(&mut self, id: Id) {
        let project = self.project;
        let Some(person) = project.person(id) else {
            return;
        };
        self.line(0, &format!("@{id}@ INDI"), "");
        if is_limited(person.visible_to.as_ref()) {
            self.keyword(1, "RESN", "CONFIDENTIAL");
        }
        self.names(id, person);
        match person.sex {
            Sex::Male => self.line(1, "SEX", "M"),
            Sex::Female => self.line(1, "SEX", "F"),
            Sex::Unknown => {}
        }
        // Before the birth: Gramps invents a family if it reads of one there first.
        for (family, child) in self.child_in.get(&id).cloned().unwrap_or_default() {
            self.child_link(family, child);
        }
        for family in self.partner_in.get(&id).cloned().unwrap_or_default() {
            self.line(1, "FAMS", &format!("@FAM{}@", family + 1));
        }
        let claims = project.claims_about(id);
        let mut supported = self.births(id);
        for (claim_id, claim) in claims.iter().filter(|(_, c)| c.person == id) {
            if claim.certainty == Certainty::Refuted {
                let what = format!("refuted `{}` claim", claim.kind.as_str());
                self.lost(&what, "others would read it as a fact", *claim_id);
            } else if !claim.kind.is_link() {
                let at = supported.iter().position(|(records, _)| {
                    let kind = matches!(claim.kind, ClaimKind::Birth | ClaimKind::Baptism);
                    kind && *records == claim.records.iter().copied().collect::<BTreeSet<_>>()
                });
                let family = at.map(|at| supported.remove(at).1);
                self.fact(*claim_id, claim, family);
            } else if claim.parentage == Parentage::Step {
                self.step_parent(*claim_id, claim);
            }
        }
        for (_, (family, child)) in supported {
            self.link_event("BIRT", family, child);
        }
        let note = self.readable(&person.note);
        self.text(1, "NOTE", &note);
        self.mentions(id, &claims);
        for from in project.referrers(id) {
            if let Some(file) = project.file(from) {
                self.line(1, "OBJE", &format!("@{from}@"));
                if file
                    .people
                    .iter()
                    .any(|p| p.person == id && p.region.is_some())
                {
                    self.lost(
                        "region of a person in a picture",
                        "GEDCOM counts in pixels",
                        from,
                    );
                }
            } else if let Some(story) = project.story(from)
                && story.people.contains(&id)
            {
                let text = self.readable(&story.text);
                self.text(1, "NOTE", &format!("{}\n\n{text}", story.title));
            }
        }
    }

    fn names(&mut self, id: Id, person: &Person) {
        if person.name.contains('/') {
            self.changed("`/` in a name", "marks the surname in GEDCOM", id);
        }
        let name = if person.name.is_empty() {
            LIVING.to_owned()
        } else {
            marked_name(&person.name, &person.surname)
        };
        self.line(1, "NAME", &name);
        self.text(2, "GIVN", &person.given);
        self.text(2, "SURN", &person.surname);
        for variant in &person.variants {
            self.line(1, "NAME", &marked_name(variant, ""));
            self.keyword(2, "TYPE", "AKA");
        }
    }

    /// Records in which the person appears without anything resting on them.
    fn mentions(&mut self, id: Id, claims: &[(Id, &Claim)]) {
        let own: BTreeSet<Id> = claims
            .iter()
            .flat_map(|(_, c)| &c.records)
            .copied()
            .collect();
        for from in self
            .project
            .referrers(id)
            .filter(|from| !own.contains(from))
        {
            if let Some(record) = self.project.record(from) {
                let mention = record.people.iter().find(|m| m.person == Some(id));
                let role = mention.map_or("", |m| m.role.as_str());
                self.cite(1, from, None, role);
            }
        }
    }

    /// Families the person was born into, with the records that show it.
    fn births(&self, id: Id) -> Vec<(BTreeSet<Id>, (usize, usize))> {
        let places = self.child_in.get(&id).into_iter().flatten();
        places
            .filter_map(|&(family, child)| {
                let link = &self.families[family].children[child];
                let records = self.records(&link.claims);
                (link.parentage.is_birth() && !records.is_empty())
                    .then_some((records, (family, child)))
            })
            .collect()
    }

    fn records(&self, claims: &[Id]) -> BTreeSet<Id> {
        let claims = claims.iter().filter_map(|id| self.project.claim(*id));
        claims.flat_map(|c| &c.records).copied().collect()
    }

    fn fact(&mut self, id: Id, claim: &Claim, family: Option<(usize, usize)>) {
        let value = claim.value.as_str();
        match claim.kind {
            ClaimKind::Birth => self.event("BIRT", "", "", id, claim, family),
            // The standard has one tag for an infant and another for any age; only this one can name parents.
            ClaimKind::Baptism => self.event("CHR", "", "", id, claim, family),
            ClaimKind::Death => self.event("DEAT", "", "", id, claim, None),
            ClaimKind::Burial => self.event("BURI", "", "", id, claim, None),
            ClaimKind::Residence if self.version == Version::V551 => {
                self.event("RESI", "", value, id, claim, None);
            }
            ClaimKind::Residence => self.event("RESI", value, "", id, claim, None),
            ClaimKind::Occupation => self.event("OCCU", value, "", id, claim, None),
            ClaimKind::Military => self.event("EVEN", value, "Military service", id, claim, None),
            ClaimKind::Origin => self.event("EVEN", value, "Origin", id, claim, None),
            ClaimKind::Name => self.other_name(id, claim),
            _ => {
                if let Some((role, person)) = association(claim) {
                    self.associate(person, role, id, claim);
                } else if let Some((tag, text)) = labels::tag(value, false) {
                    self.event(tag, text, "", id, claim, None);
                } else {
                    let text = self.readable(value);
                    self.event("EVEN", &text, "Event", id, claim, None);
                }
            }
        }
    }

    fn other_name(&mut self, id: Id, claim: &Claim) {
        self.line(1, "NAME", &marked_name(&claim.value, ""));
        let (word, phrase) = match claim.name_type {
            Some(NameType::Birth) => ("BIRTH", ""),
            Some(NameType::Married) => ("MARRIED", ""),
            Some(other) => ("OTHER", other.as_str()),
            None => ("AKA", ""),
        };
        match self.version {
            Version::V551 if !phrase.is_empty() => self.line(2, "TYPE", phrase),
            _ => self.keyword(2, "TYPE", word),
        }
        if self.version == Version::V7 {
            self.text(3, "PHRASE", phrase);
        }
        if claim.date.is_some() || claim.place.is_some() {
            self.lost("date or place of a name", "", id);
        }
        self.judgement(2, id, claim);
    }

    fn associate(&mut self, person: Id, role: &str, id: Id, claim: &Claim) {
        self.line(1, "ASSO", &format!("@{person}@"));
        self.role(2, "RELA", role);
        self.judgement(2, id, claim);
    }

    /// A role in our words. 5.5.1 has a tag of its own for each place, 7.0 one with a fixed list.
    fn role(&mut self, level: u8, tag: &str, role: &str) {
        match self.version {
            Version::V7 => {
                self.line(level, "ROLE", "OTHER");
                self.text(level + 1, "PHRASE", role);
            }
            Version::V551 if tag == "ROLE" => self.text(level, tag, &format!("({role})")),
            Version::V551 => self.text(level, tag, role),
        }
    }

    fn step_parent(&mut self, id: Id, claim: &Claim) {
        if let Some(parent) = claim.other {
            self.associate(parent, "step-parent", id, claim);
        }
    }

    fn child_link(&mut self, family: usize, child: usize) {
        let project = self.project;
        let link = &self.families[family].children[child];
        let (parentage, claims) = (link.parentage, link.claims.clone());
        let claims: Vec<_> = claims
            .iter()
            .filter_map(|id| Some((*id, project.claim(*id)?)))
            .collect();
        self.line(1, "FAMC", &format!("@FAM{}@", family + 1));
        match parentage {
            Parentage::Adoptive => self.keyword(2, "PEDI", "ADOPTED"),
            Parentage::Foster => self.keyword(2, "PEDI", "FOSTER"),
            Parentage::Birth | Parentage::Step => {}
        }
        let doubtful = claims
            .iter()
            .filter(|(_, c)| c.certainty == Certainty::Possible)
            .count();
        if doubtful > 0 {
            self.keyword(2, "STAT", "CHALLENGED");
        }
        if doubtful > 0 && doubtful < claims.len() {
            let why = "GEDCOM doubts both parents of a child or none";
            self.changed("one parent is only possible", why, claims[0].0);
        }
        let mut notes: Vec<String> = Vec::new();
        for (id, claim) in &claims {
            self.certainty(*id, claim);
            notes.push(self.readable(&claim.note));
            if is_limited(claim.visible_to.as_ref()) {
                self.lost("who may see a link to a parent", "", *id);
            }
            if parentage == Parentage::Foster {
                for record in &claim.records {
                    self.cited.insert(*record);
                    notes.push(format!("Source: {}", self.title(*record)));
                    self.report
                        .add(Fate::Text, "records of a foster child", "", id.to_string());
                }
            }
        }
        notes.retain(|note| !note.is_empty());
        notes.dedup();
        self.text(2, "NOTE", &notes.join("\n"));
        if parentage == Parentage::Adoptive {
            self.link_event("ADOP", family, child);
        }
    }

    /// An event that only says from which records the parents are known.
    fn link_event(&mut self, tag: &str, family: usize, child: usize) {
        let project = self.project;
        let claims = self.families[family].children[child].claims.clone();
        let claims: Vec<&Claim> = claims.iter().filter_map(|id| project.claim(*id)).collect();
        let date = claims.iter().find_map(|c| c.date);
        let place = claims.iter().find_map(|c| c.place);
        let records: BTreeSet<Id> = claims.iter().flat_map(|c| &c.records).copied().collect();
        if date.is_none() && place.is_none() && records.is_empty() {
            return;
        }
        self.line(1, tag, "");
        if let Some(date) = date {
            self.line(2, "DATE", &date::write(date, false, self.version));
        }
        if let Some(place) = place {
            self.place(2, place);
        }
        self.line(2, "FAMC", &format!("@FAM{}@", family + 1));
        if tag == "ADOP" {
            let who = match &self.families[family].partners[..] {
                [one] if project.person(*one).is_some_and(|p| p.sex == Sex::Female) => "WIFE",
                [_] => "HUSB",
                _ => "BOTH",
            };
            self.line(3, "ADOP", who);
        }
        for record in records {
            let claim = claims.iter().find(|c| c.records.contains(&record));
            self.cite(2, record, claim.map(|c| c.certainty), "");
        }
    }

    // Facts

    /// `family` is the one the person was born into, if this event shows it.
    fn event(
        &mut self,
        tag: &str,
        text: &str,
        kind: &str,
        id: Id,
        claim: &Claim,
        family: Option<(usize, usize)>,
    ) {
        let bare = claim.date.is_none() && claim.place.is_none();
        let attribute = matches!(tag, "EVEN" | "OCCU" | "RESI") || !text.is_empty();
        if bare && !attribute {
            // Without details an event has to be stated.
            self.line(1, tag, "Y");
        } else if text.is_empty() {
            self.line(1, tag, "");
        } else {
            self.text(1, tag, text);
        }
        self.text(2, "TYPE", kind);
        if let Some(date) = claim.date {
            let lasting = matches!(
                claim.kind,
                ClaimKind::Residence | ClaimKind::Occupation | ClaimKind::Military
            );
            self.line(2, "DATE", &date::write(date, lasting, self.version));
        }
        if let Some(place) = claim.place {
            self.place(2, place);
        }
        self.text(2, "ADDR", &claim.house);
        match claim.kind {
            ClaimKind::Death => self.text(2, "CAUS", &claim.value),
            ClaimKind::Birth | ClaimKind::Baptism | ClaimKind::Burial => {
                self.text(2, "NOTE", &claim.value);
            }
            _ => {}
        }
        if let Some((family, _)) = family {
            self.line(2, "FAMC", &format!("@FAM{}@", family + 1));
        }
        if is_limited(claim.visible_to.as_ref()) {
            self.keyword(2, "RESN", "CONFIDENTIAL");
        }
        self.judgement(2, id, claim);
    }

    /// Reasoning, doubt and records.
    fn judgement(&mut self, level: u8, id: Id, claim: &Claim) {
        self.certainty(id, claim);
        let mut note = self.readable(&claim.note);
        if claim.certainty == Certainty::Possible {
            note = format!("{DOUBT}\n{note}");
        }
        self.text(level, "NOTE", &note);
        for record in &claim.records {
            self.cite(level, *record, Some(claim.certainty), "");
        }
    }

    fn certainty(&mut self, id: Id, claim: &Claim) {
        // Links to somebody living come without anything that could be judged.
        if claim.certainty == Certainty::Probable
            && !(claim.records.is_empty() && claim.note.is_empty())
        {
            let why = "looks like any other fact there";
            self.changed("claim that is only `probable`", why, id);
        }
    }

    fn place(&mut self, level: u8, id: Id) {
        let project = self.project;
        self.places.insert(id);
        let mut chain = Vec::new();
        let mut at = Some(id);
        while let Some(place) = at.and_then(|id| project.place(id)) {
            chain.push(place);
            at = place.within;
        }
        if chain.iter().any(|p| p.name.contains(',')) {
            self.changed(
                "comma in the name of a place",
                "separates places in GEDCOM",
                id,
            );
        }
        let names: Vec<String> = chain.iter().map(|p| p.name.replace(',', " ")).collect();
        self.text(level, "PLAC", &names.join(", "));
        if chain.iter().any(|p| !p.kind.is_empty()) {
            let kinds: Vec<String> = chain.iter().map(|p| p.kind.replace(',', " ")).collect();
            self.text(level + 1, "FORM", &kinds.join(", "));
        }
        let Some(place) = chain.first() else {
            return;
        };
        if let Some([latitude, longitude]) = place.at {
            let side = |degrees: f64, sides: [char; 2]| {
                let side = sides[usize::from(degrees.is_sign_negative())];
                format!("{side}{}", degrees.abs())
            };
            self.line(level + 1, "MAP", "");
            self.line(level + 2, "LATI", &side(latitude, ['N', 'S']));
            self.line(level + 2, "LONG", &side(longitude, ['E', 'W']));
        }
        let note = self.readable(&place.note);
        self.text(level + 1, "NOTE", &note);
    }

    // Evidence

    fn cite(&mut self, level: u8, id: Id, certainty: Option<Certainty>, role: &str) {
        let Some(record) = self.project.record(id) else {
            return;
        };
        self.cited.insert(id);
        self.line(level, "SOUR", &format!("@{}@", record.source));
        let scans = record.parts.iter().filter_map(|p| p.scan);
        let scans = scans.map(|scan| format!("scan {scan}"));
        let page = Some(record.page.clone()).filter(|p| !p.is_empty());
        let page: Vec<String> = page.into_iter().chain(scans).collect();
        self.text(level + 1, "PAGE", &page.join(", "));
        self.quotation(level + 1, id, record);
        let event = event_of(record.kind);
        if event.is_some() || !role.is_empty() {
            self.line(level + 1, "EVEN", event.unwrap_or("EVEN"));
            if !role.is_empty() {
                self.role(level + 2, "ROLE", role);
            }
        }
        if let Some(certainty) = certainty {
            let quality = self.project.source(record.source).map(|s| s.quality);
            let quay = match (certainty, quality) {
                (Certainty::Possible | Certainty::Refuted, _) | (_, Some(Quality::Oral)) => "1",
                (_, Some(Quality::Original)) => "3",
                _ => "2",
            };
            self.line(level + 1, "QUAY", quay);
        }
        for file in record.parts.iter().filter_map(|p| p.file) {
            self.line(level + 1, "OBJE", &format!("@{file}@"));
        }
        // The title comes first, and on import the first short note is the title.
        self.text(level + 1, "NOTE", &record.title);
        self.text(level + 1, "NOTE", &record.summary);
        self.text(level + 1, "NOTE", &record.url);
        for (language, text) in &record.translations {
            self.text(
                level + 1,
                "NOTE",
                &format!("Translation ({language}):\n{text}"),
            );
        }
        if !record.readings.is_empty() {
            self.lost("second readings", "", id);
        }
        if !record.doubts.is_empty() {
            self.text(level + 1, "NOTE", &format!("Doubts: {}", record.doubts));
        }
        // The others have a citation of their own that names the role, see `mentions`.
        let project = self.project;
        let cites = |person| {
            project
                .claims_about(person)
                .iter()
                .any(|(_, c)| c.records.contains(&id))
        };
        let named: Vec<String> = record
            .people
            .iter()
            .filter(|m| m.person.is_none_or(cites))
            .map(named)
            .collect();
        if !named.is_empty() {
            self.text(level + 1, "NOTE", &format!("{NAMED}{}", named.join("\n")));
        }
    }

    fn quotation(&mut self, level: u8, id: Id, record: &Record) {
        let phrase = record.date_text.replace(['\n', '\r', '(', ')', '@'], " ");
        let date = record.date.map(|d| date::write(d, false, self.version));
        if date.is_none() && phrase.is_empty() && record.transcription.is_empty() {
            return;
        }
        self.line(level, "DATA", "");
        match (self.version, date, phrase.trim()) {
            (_, None, "") => {}
            (_, Some(date), "") => self.line(level + 1, "DATE", &date),
            (Version::V7, date, phrase) => {
                self.line(level + 1, "DATE", &date.unwrap_or_default());
                self.text(level + 2, "PHRASE", phrase);
            }
            (Version::V551, None, phrase) => self.line(level + 1, "DATE", &format!("({phrase})")),
            (Version::V551, Some(date), phrase) => {
                if let Some(HistoricalDate::On(_)) = record.date {
                    self.line(level + 1, "DATE", &format!("INT {date} ({phrase})"));
                } else {
                    self.line(level + 1, "DATE", &date);
                    self.lost("date as written, beside a range", "", id);
                }
            }
        }
        self.text(level + 1, "TEXT", &record.transcription);
        if !record.language.is_empty() && !record.transcription.is_empty() {
            if self.version == Version::V7 {
                self.text(level + 2, "LANG", &record.language);
            } else {
                self.lost(
                    "language of a transcription",
                    "only 7.0 has a place for it",
                    id,
                );
            }
        }
    }

    fn sources(&mut self) {
        let project = self.project;
        for (id, source) in project.sources() {
            self.line(0, &format!("@{id}@ SOUR"), "");
            let covered = source.date.map(|d| date::write_period(d, self.version));
            if covered.is_some() || !source.places.is_empty() {
                self.line(1, "DATA", "");
                let places = source.places.iter().copied().map(Some);
                let places: Vec<Option<Id>> = places.collect();
                for place in if places.is_empty() {
                    vec![None]
                } else {
                    places
                } {
                    self.line(2, "EVEN", "EVEN");
                    if let Some(covered) = &covered {
                        self.line(3, "DATE", covered);
                    }
                    if let Some(place) = place {
                        self.place(3, place);
                    }
                }
            }
            self.text(1, "TITL", &source.title);
            self.text(1, "PUBL", &source.url);
            if !source.repository.is_empty() || !source.call_number.is_empty() {
                let name = if source.repository.is_empty() {
                    "Unknown"
                } else {
                    &source.repository
                };
                let next = self.repositories.len() + 1;
                let number = *self.repositories.entry(name).or_insert(next);
                self.line(1, "REPO", &format!("@REPO{number}@"));
                self.text(2, "CALN", &source.call_number);
            }
            let note = self.readable(&source.note);
            self.text(1, "NOTE", &note);
            if !source.rights.is_empty() {
                self.text(1, "NOTE", &format!("Rights: {}", source.rights));
            }
            if source.scans.is_some() || !source.anchors.is_empty() || !source.marks.is_empty() {
                self.lost("which scan shows which page", "", id);
            }
        }
        for (name, number) in std::mem::take(&mut self.repositories) {
            self.line(0, &format!("@REPO{number}@ REPO"), "");
            self.text(1, "NAME", name);
        }
    }

    fn files(&mut self) -> Vec<(String, Id)> {
        let mut files = Vec::new();
        for (id, file) in self.project.files() {
            let path = media_path(file);
            self.line(0, &format!("@{id}@ OBJE"), "");
            if is_limited(file.visible_to.as_ref()) {
                if self.version == Version::V7 {
                    self.line(1, "RESN", "CONFIDENTIAL");
                } else {
                    self.lost("who may see a picture", "only 7.0 has a place for it", id);
                }
            }
            self.line(1, "FILE", &path);
            match self.version {
                Version::V7 => self.line(2, "FORM", media_type(&file.extension)),
                Version::V551 => self.line(2, "FORM", &file.extension),
            }
            self.text(2, "TITL", &file.title);
            let place = file.place.map(|place| self.project.place_path(place));
            for (what, text) in [
                ("", self.readable(&file.note)),
                (
                    "Date: ",
                    file.date.map_or_else(String::new, |d| d.to_string()),
                ),
                ("Place: ", place.unwrap_or_default()),
                ("Rights: ", file.rights.clone()),
            ] {
                if !text.is_empty() {
                    self.text(1, "NOTE", &format!("{what}{text}"));
                }
            }
            if let Some(source) = file.source {
                self.line(1, "SOUR", &format!("@{source}@"));
            }
            files.push((path, id));
        }
        files
    }

    /// What nothing above has written.
    fn left_behind(&mut self) {
        for (id, entity) in self.project.iter() {
            let (what, why) = match entity {
                pramen_core::Entity::Lookup(_) => ("search", ""),
                pramen_core::Entity::Question(_) => ("question", ""),
                pramen_core::Entity::Request(_) => ("letter to an archive", ""),
                pramen_core::Entity::Story(s) if s.people.is_empty() => (
                    "story",
                    "a story about somebody becomes a note there; name them in `people`",
                ),
                pramen_core::Entity::Record(_) if !self.cited.contains(&id) => {
                    ("record", "no claim or person refers to it")
                }
                pramen_core::Entity::Record(r) if is_limited(r.visible_to.as_ref()) => {
                    ("who may see a record", "it is written wherever it is cited")
                }
                pramen_core::Entity::Record(r) if r.parts.iter().any(|p| p.region.is_some()) => {
                    ("region of a record on its scan", "")
                }
                pramen_core::Entity::Record(r)
                    if event_of(r.kind).is_none() && r.kind != RecordKind::Other =>
                {
                    ("kind of a record", "GEDCOM only knows events")
                }
                pramen_core::Entity::Place(p) if !p.variants.is_empty() => {
                    ("other names of a place", "")
                }
                pramen_core::Entity::Place(p)
                    if !self.places.contains(&id) && (p.at.is_some() || !p.note.is_empty()) =>
                {
                    (
                        "point or note of a place",
                        "nothing happened in the place itself",
                    )
                }
                _ => continue,
            };
            self.lost(what, why, id);
        }
    }
}

/// Believed parents of a child, best first.
fn parent_claims(project: &Project, child: Id) -> impl Iterator<Item = (Id, &Claim)> {
    project
        .claims_about(child)
        .into_iter()
        .filter(move |(_, c)| {
            c.kind == ClaimKind::Parent && c.person == child && c.certainty != Certainty::Refuted
        })
}

/// The role and person of a claim such as `godfather: [Petr Dvořák](P7)`, as import writes them.
fn association(claim: &Claim) -> Option<(&str, Id)> {
    let (role, link) = claim.value.split_once(": [")?;
    let (_, id) = link.strip_suffix(')')?.rsplit_once("](")?;
    let id: Id = id.parse().ok()?;
    let plain = claim.date.is_none() && claim.place.is_none() && !role.contains('\n');
    (plain && id.kind == Kind::Person).then_some((role, id))
}

fn named(mention: &pramen_core::model::Mention) -> String {
    let extra = [mention.role.as_str(), mention.detail.as_str()];
    let extra: Vec<&str> = extra.into_iter().filter(|t| !t.is_empty()).collect();
    if extra.is_empty() {
        mention.name.clone()
    } else {
        format!("{} – {}", mention.name, extra.join(", "))
    }
}

/// `Jan Novák` as `Jan /Novák/`.
fn marked_name(name: &str, surname: &str) -> String {
    let name = text::clean(name).replace(['/', '@'], " ");
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let at = name.rfind(surname).filter(|_| !surname.is_empty());
    let Some((before, after)) = at.map(|at| (&name[..at], &name[at + surname.len()..])) else {
        return name;
    };
    if letter(before.chars().next_back()) || letter(after.chars().next()) {
        return name;
    }
    format!("{before}/{surname}/{after}")
}

const fn event_of(kind: RecordKind) -> Option<&'static str> {
    Some(match kind {
        RecordKind::Birth => "BIRT",
        RecordKind::Marriage => "MARR",
        RecordKind::Death => "DEAT",
        RecordKind::Census => "CENS",
        RecordKind::Probate => "PROB",
        RecordKind::Migration => "EMIG",
        _ => return None,
    })
}

fn media_type(extension: &str) -> &'static str {
    match extension {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "avif" => "image/avif",
        "jp2" => "image/jp2",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "htm" | "html" => "text/html",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" | "m4a" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

/// Cuts a long line where both sides end in something visible, because programs trim lines.
fn pieces(line: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut rest = line;
    while let Some((limit, _)) = rest.char_indices().nth(LINE_LENGTH) {
        let solid = |c: char| !c.is_whitespace() && c != '@';
        let cut = rest[..limit].char_indices().rev().find(|(at, c)| {
            *at > 0 && solid(*c) && rest[..*at].chars().next_back().is_some_and(solid)
        });
        let (piece, tail) = rest.split_at(cut.map_or(limit, |(at, _)| at));
        pieces.push(piece);
        rest = tail;
    }
    pieces.push(rest);
    pieces
}
