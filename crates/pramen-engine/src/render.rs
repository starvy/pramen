//! Compact text for agents and terminals.

use std::{collections::BTreeMap, fmt::Write as _};

use pramen_core::{
    ChangeSet, Entity, Finding, Id, Kind, Op, Project, Severity,
    change::Suggestion,
    check,
    model::{
        Certainty, Claim, ClaimKind, File, Lookup, Place, Quality, Question, Record, Request,
        RequestStatus, Sex, Source, Status, Story,
    },
    name::fold,
};
use pramen_store::Reservation;

/// Joins the parts that are not empty.
fn join(separator: &str, parts: impl IntoIterator<Item = String>) -> String {
    let parts: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    parts.join(separator)
}

pub fn ids<'a>(list: impl IntoIterator<Item = &'a Id>) -> String {
    join(" ", list.into_iter().map(ToString::to_string))
}

fn labelled(label: &str, text: &str) -> String {
    if text.is_empty() {
        String::new()
    } else {
        format!("{label}{text}")
    }
}

fn shorten(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    line.chars().take(max - 1).chain(['…']).collect()
}

fn flag(on: bool, text: &str) -> String {
    if on { text.to_owned() } else { String::new() }
}

/// Whom an entity is limited to.
fn audience(entity: &Entity) -> String {
    match entity.visible_to() {
        None => String::new(),
        Some([]) => "visible to the owner only".to_owned(),
        Some(groups) => format!("visible to {}", groups.join(", ")),
    }
}

fn person_name(project: &Project, id: Id) -> String {
    let name = project.person(id).map_or("?", |p| p.name.as_str());
    join(" ", [id.to_string(), name.to_owned(), project.lifespan(id)])
}

/// One line that identifies an entity.
pub fn line(project: &Project, id: Id) -> String {
    let text = match project.get(id) {
        None => return format!("{id} (deleted)"),
        Some(Entity::Person(_)) => return person_name(project, id),
        Some(Entity::Source(s)) => join(
            " · ",
            [
                s.title.clone(),
                s.call_number.clone(),
                s.date.map(|d| d.to_string()).unwrap_or_default(),
            ],
        ),
        Some(Entity::Record(r)) => join(
            " · ",
            [
                r.title.clone(),
                r.date.map(|d| d.to_string()).unwrap_or_default(),
                format!("{} {}", r.source, r.page).trim().to_owned(),
            ],
        ),
        Some(Entity::Claim(c)) => format!(
            "{} {}",
            person_name(project, c.person),
            claim(project, c, c.person)
        ),
        Some(Entity::Lookup(l)) => format!("{} [{}]", l.sought, l.outcome.as_str()),
        Some(Entity::Question(q)) => format!("{} [{}]", q.title, status(q.status)),
        Some(Entity::Place(p)) => join(
            " · ",
            [
                project.place_path(id),
                p.kind.clone(),
                p.variants.join(", "),
            ],
        ),
        Some(Entity::File(f)) => join(
            " · ",
            [
                f.title.clone(),
                f.date.map(|d| d.to_string()).unwrap_or_default(),
                f.extension.clone(),
            ],
        ),
        Some(Entity::Story(s)) => {
            let outdated = !project.outdated(id).is_empty();
            join(" ", [s.title.clone(), flag(outdated, "[check again]")])
        }
        Some(Entity::Request(r)) => join(
            " · ",
            [
                r.title.clone(),
                r.to.clone(),
                r.status.as_str().to_owned(),
                r.sent.map(|d| format!("sent {d}")).unwrap_or_default(),
            ],
        ),
    };
    format!("{id} {}", shorten(&text, 200))
}

const fn status(status: Status) -> &'static str {
    match status {
        Status::Open => "open",
        Status::Resolved => "resolved",
        Status::Abandoned => "abandoned",
    }
}

/// A claim as seen from one of its people, without its own id.
fn claim(project: &Project, c: &Claim, seen_from: Id) -> String {
    let kind = if c.kind == ClaimKind::Parent && c.person != seen_from {
        "child"
    } else {
        c.kind.as_str()
    };
    let other = if c.person == seen_from {
        c.other
    } else {
        Some(c.person)
    };
    let form = if c.parentage.is_birth() {
        c.name_type.map_or("", |n| n.as_str())
    } else {
        c.parentage.as_str()
    };
    let head = join(
        " ",
        [
            form.to_owned(),
            kind.to_owned(),
            other.map(|o| person_name(project, o)).unwrap_or_default(),
            c.date.map(|d| d.to_string()).unwrap_or_default(),
            c.value.clone(),
        ],
    );
    let place = c.place.and_then(|id| Some((id, project.place(id)?)));
    let place = place.map_or_else(String::new, |(id, p)| format!("{} ({id})", p.name));
    let place = join(" ", [place, labelled("no. ", &c.house)]);
    let mut out = join(", ", [head, place]);
    let _ = write!(out, " [{}]", c.certainty.as_str());
    if !c.records.is_empty() {
        let _ = write!(out, " {}", ids(&c.records));
    }
    if c.visible_to.is_some() {
        out.push_str(" (not for everybody)");
    }
    out
}

/// Everything about one entity.
/// Fields that an agent can only suggest to change.
fn fixed(project: &Project, id: Id) -> String {
    let fields = project.stored(id).map(|s| s.fixed.iter().cloned());
    join(", ", fields.into_iter().flatten())
}

pub fn entity(out: &mut String, project: &Project, id: Id) {
    let mut lines = match project.get(id) {
        None => vec![],
        Some(Entity::Person(_)) => person(project, id),
        Some(Entity::Source(s)) => source(project, id, s),
        Some(Entity::Record(r)) => record(project, id, r),
        Some(Entity::Claim(c)) => vec![labelled("note: ", &c.note)],
        Some(Entity::Lookup(l)) => lookup(l),
        Some(Entity::Question(q)) => question(q),
        Some(Entity::Place(p)) => place(project, id, p),
        Some(Entity::File(f)) => file(project, id, f),
        Some(Entity::Story(s)) => story(project, id, s),
        Some(Entity::Request(r)) => request(r),
    };
    lines.extend(project.get(id).map(audience));
    lines.retain(|l| !l.is_empty());
    let theirs = labelled("; written by a person: ", &fixed(project, id));
    let _ = writeln!(
        out,
        "{} (rev {}{theirs})",
        line(project, id),
        project.revision(id)
    );
    for l in lines {
        let _ = writeln!(out, "  {}", l.trim_end().replace('\n', "\n    "));
    }
}

fn person(project: &Project, id: Id) -> Vec<String> {
    let Some(p) = project.person(id) else {
        return vec![];
    };
    let sex = match p.sex {
        Sex::Male => "male",
        Sex::Female => "female",
        Sex::Unknown => "sex unknown",
    };
    let mut lines = vec![join(
        " · ",
        [
            sex.to_owned(),
            labelled("also: ", &p.variants.join(", ")),
            match p.living {
                Some(true) => "living".to_owned(),
                Some(false) => "dead".to_owned(),
                None => String::new(),
            },
        ],
    )];
    lines.push(labelled("note: ", &p.note));
    for (claim_id, c) in project.claims_about(id) {
        let theirs = if fixed(project, claim_id).is_empty() {
            ""
        } else {
            " (written by a person)"
        };
        lines.push(join(
            " — ",
            [
                format!("{claim_id} {}{theirs}", claim(project, c, id)),
                c.note.clone(),
            ],
        ));
    }
    // The other parent of the children, where no claim states a marriage.
    let stated: Vec<Id> = project
        .claims_about(id)
        .iter()
        .filter(|(_, c)| c.kind.is_link() && c.kind != ClaimKind::Parent)
        .flat_map(|(_, c)| [Some(c.person), c.other])
        .flatten()
        .collect();
    for partner in project.partners(id).iter().filter(|p| !stated.contains(p)) {
        lines.push(format!("children with {}", person_name(project, *partner)));
    }
    // Also records that only mention the person, where research often goes on.
    for from in project.referrers(id) {
        match project.get(from) {
            Some(Entity::Claim(_)) | None => {}
            Some(Entity::Record(r)) => {
                let roles = r.people.iter().filter(|m| m.person == Some(id));
                let roles = join(", ", roles.map(|m| m.role.clone()));
                lines.push(join(" — ", [line(project, from), labelled("as ", &roles)]));
            }
            Some(_) => lines.push(line(project, from)),
        }
    }
    lines
}

fn source(project: &Project, id: Id, s: &Source) -> Vec<String> {
    let quality = match s.quality {
        Quality::Original => "original",
        Quality::Secondary => "secondary",
        Quality::Oral => "oral",
    };
    let mut lines = vec![
        join(
            " · ",
            [
                quality.to_owned(),
                s.repository.clone(),
                s.scans.map(|n| format!("{n} scans")).unwrap_or_default(),
                s.url.clone(),
            ],
        ),
        labelled(
            "covers: ",
            &join("; ", s.places.iter().map(|p| line(project, *p))),
        ),
        labelled("rights: ", &s.rights),
        labelled("note: ", &s.note),
    ];
    let mut sections: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for a in &s.anchors {
        sections
            .entry(&a.section)
            .or_default()
            .push(format!("{}={}", a.page, a.scan));
    }
    for (section, anchors) in sections {
        let name = if section.is_empty() {
            String::new()
        } else {
            format!(" ({section})")
        };
        lines.push(format!("page=scan{name}: {}", anchors.join(" ")));
    }
    let marks = s.marks.iter().map(|m| {
        format!(
            "{}={}",
            join(" ", [m.section.clone(), m.label.clone()]),
            m.scan
        )
    });
    lines.push(labelled("marks: ", &join("; ", marks)));
    let lookups: Vec<(Id, &Lookup)> = project
        .lookups()
        .filter(|(_, l)| l.source == Some(id))
        .collect();
    let read = merge(lookups.iter().flat_map(|(_, l)| l.scans.iter().copied()));
    lines.push(labelled("scans read: ", &ranges(&read)));
    for (l_id, l) in lookups {
        lines.push(join(
            " · ",
            [line(project, l_id), ranges(&l.scans), shorten(&l.note, 160)],
        ));
    }
    let records = project.records().filter(|(_, r)| r.source == id);
    lines.extend(records.map(|(r, _)| line(project, r)));
    lines
}

/// What is known about the scans of a source, to choose from when a place cannot be computed.
pub fn known_places(s: &Source, wanted: &str) -> String {
    const SHOWN: usize = 12;
    let wanted = fold(wanted);
    let marks = s.marks.iter().map(|m| {
        let label = join(" ", [m.section.clone(), m.label.clone()]);
        // Whole words first, so that `K` offers "births K" before "Marks".
        let hit = fold(&label).split_whitespace().any(|word| word == wanted);
        (!hit, format!("{label}={}", m.scan))
    });
    let anchors = s.anchors.iter().map(|a| {
        let label = join(" ", [a.section.clone(), a.page.to_string()]);
        (true, format!("{label}={}", a.scan))
    });
    let mut places: Vec<_> = marks.chain(anchors).collect();
    places.sort_by_key(|(miss, _)| *miss);
    if places.first().is_some_and(|(miss, _)| !miss) {
        places.retain(|(miss, _)| !miss);
    }
    join("; ", places.into_iter().take(SHOWN).map(|(_, text)| text))
}

/// Joins overlapping and adjacent ranges.
pub fn merge(ranges: impl Iterator<Item = [u32; 2]>) -> Vec<[u32; 2]> {
    let mut sorted: Vec<_> = ranges.collect();
    sorted.sort_unstable();
    let mut merged: Vec<[u32; 2]> = Vec::new();
    for [first, last] in sorted {
        match merged.last_mut() {
            Some(previous) if first <= previous[1].saturating_add(1) => {
                previous[1] = previous[1].max(last);
            }
            _ => merged.push([first, last]),
        }
    }
    merged
}

pub fn ranges(list: &[[u32; 2]]) -> String {
    let show = |[a, b]: &[u32; 2]| {
        if a == b {
            a.to_string()
        } else {
            format!("{a}-{b}")
        }
    };
    list.iter().map(show).collect::<Vec<_>>().join(", ")
}

fn record(project: &Project, id: Id, r: &Record) -> Vec<String> {
    let kind = serde_json::to_value(r.kind).ok();
    let mut lines = vec![
        join(
            " · ",
            [
                kind.and_then(|k| k.as_str().map(str::to_owned))
                    .unwrap_or_default(),
                line(project, r.source),
                join(", ", r.parts.iter().map(part)),
                r.url.clone(),
            ],
        ),
        labelled("dated: ", &r.date_text),
        labelled(
            &format!("{}: ", join(" ", ["text".to_owned(), r.language.clone()])),
            &r.transcription,
        ),
        join(
            "\n",
            r.readings
                .iter()
                .filter(|r| !r.settled)
                .map(|reading| format!("read by {} as: {}", reading.by, reading.text)),
        ),
        labelled("meaning: ", &r.summary),
        labelled("doubts: ", &r.doubts),
    ];
    let translations = r.translations.iter();
    lines.extend(translations.map(|(language, text)| format!("in {language}: {text}")));
    lines.extend(r.people.iter().map(|m| {
        let who = m
            .person
            .map_or_else(|| "not identified".to_owned(), |p| person_name(project, p));
        join(
            " · ",
            [
                format!("names {}", m.name),
                m.role.clone(),
                m.detail.clone(),
                who,
            ],
        )
    }));
    lines.extend(project.referrers(id).map(|from| line(project, from)));
    lines
}

fn part(p: &pramen_core::model::Part) -> String {
    let image = p.scan.map_or_else(|| ids(&p.file), |n| format!("scan {n}"));
    let region = p.region.map(|r| format!("({r})")).unwrap_or_default();
    join(" ", [image, region])
}

fn place(project: &Project, id: Id, p: &Place) -> Vec<String> {
    const SHOWN: usize = 30;
    let at = p.at.map(|[lat, lon]| format!("at {lat}, {lon}"));
    let mut lines = vec![at.unwrap_or_default(), labelled("note: ", &p.note)];
    let used: Vec<Id> = project.referrers(id).collect();
    lines.extend(used.iter().take(SHOWN).map(|from| line(project, *from)));
    if used.len() > SHOWN {
        lines.push(format!("… {} more; use `find`", used.len() - SHOWN));
    }
    lines
}

fn file(project: &Project, id: Id, f: &File) -> Vec<String> {
    let people = f.people.iter().map(|d| {
        let region = d.region.map(|r| format!("({r})")).unwrap_or_default();
        join(" ", [person_name(project, d.person), region])
    });
    let mut lines = vec![
        labelled("shows: ", &join("; ", people)),
        labelled("place: ", &join("", f.place.map(|p| line(project, p)))),
        labelled("from: ", &join("", f.source.map(|s| line(project, s)))),
        labelled("rights: ", &f.rights),
        labelled("note: ", &f.note),
    ];
    lines.extend(project.referrers(id).map(|from| line(project, from)));
    lines
}

fn story(project: &Project, id: Id, s: &Story) -> Vec<String> {
    let outdated = project.outdated(id);
    vec![
        labelled("changed since it was written or checked: ", &ids(&outdated)),
        labelled(
            "about: ",
            &join("; ", s.people.iter().map(|p| person_name(project, *p))),
        ),
        labelled("language: ", &s.language),
        s.text.clone(),
    ]
}

fn request(r: &Request) -> Vec<String> {
    vec![
        ids(&r.question),
        labelled("text: ", &r.text),
        labelled(
            "answered: ",
            &r.answered.map(|d| d.to_string()).unwrap_or_default(),
        ),
        labelled("answer: ", &r.answer),
        ids(r.records.iter().chain(&r.files)),
    ]
}

fn lookup(l: &Lookup) -> Vec<String> {
    vec![
        join(
            " · ",
            [
                ids(&l.source),
                labelled("scans ", &ranges(&l.scans)),
                ids(&l.question),
                ids(&l.records),
            ],
        ),
        labelled("note: ", &l.note),
    ]
}

fn question(q: &Question) -> Vec<String> {
    let mut lines = vec![
        q.text.clone(),
        labelled("about: ", &ids(&q.persons)),
        labelled("for: ", &ids(&q.supporting)),
        labelled("against: ", &ids(&q.opposing)),
        labelled("answer: ", &q.answer),
    ];
    lines.extend(q.next.iter().map(|n| format!("next: {n}")));
    lines
}

pub fn finding(f: &Finding) -> String {
    format!("{}: {} {}", f.severity.as_str(), ids(&f.about), f.message)
}

pub fn findings(project: &Project, findings: &[Finding]) -> String {
    let mut out = String::new();
    for f in findings {
        let who = f
            .about
            .first()
            .and_then(|id| project.person(*id))
            .map_or_else(String::new, |p| format!(" ({})", p.name));
        let _ = writeln!(out, "{}{who}", finding(f));
    }
    out
}

pub fn change_set(set: &ChangeSet) -> String {
    const SHOWN: usize = 12;
    let changed = set.changes.iter().take(SHOWN).map(|c| {
        let sign = match (&c.before, &c.after) {
            (None, _) => "+",
            (_, None) => "-",
            _ => "~",
        };
        format!("{sign}{}", c.id)
    });
    let mut changed = join(" ", changed);
    if set.changes.len() > SHOWN {
        let _ = write!(changed, " … {} more", set.changes.len() - SHOWN);
    }
    format!(
        "#{} {} {}: {} · {changed}\n",
        set.number,
        set.at,
        set.actor.name,
        shorten(&set.reason, 160)
    )
}

pub fn suggestion(s: &Suggestion) -> String {
    let mut out = format!("{} {} {}: {}\n", s.number, s.at, s.actor.name, s.reason);
    for op in &s.ops {
        let _ = match op {
            Op::Update { id, set, add, .. } => {
                let fields = set.iter().map(|(k, v)| format!("{k} = {v}"));
                let fields = fields.chain(add.iter().map(|(k, v)| format!("{k} + {v}")));
                writeln!(out, "  {id}: {}", shorten(&join("; ", fields), 400))
            }
            Op::Delete { id, .. } => writeln!(out, "  {id}: delete"),
            Op::Merge { id, into, .. } => writeln!(out, "  {id}: merge into {into}"),
            Op::Create { kind, .. } => writeln!(out, "  new {kind}"),
        };
    }
    out
}

fn reminders(out: &mut String, project: &Project) {
    let waiting = project
        .requests()
        .filter(|(_, r)| r.status == RequestStatus::Waiting)
        .map(|(id, _)| id);
    let outdated = project
        .stories()
        .filter(|(id, _)| !project.outdated(*id).is_empty())
        .map(|(id, _)| id);
    for (label, list) in [
        ("waiting for an answer", waiting.collect::<Vec<_>>()),
        ("stories to check again", outdated.collect()),
    ] {
        if !list.is_empty() {
            let list = list.iter().map(|id| line(project, *id));
            let _ = writeln!(out, "{label}: {}", join("; ", list));
        }
    }
}

pub fn brief(
    project: &Project,
    recent: &[ChangeSet],
    suggestions: usize,
    reserved: &[Reservation],
) -> String {
    /// A large tree must not flood the reader.
    const MOST: usize = 40;
    let more = |count: usize| match count.checked_sub(MOST) {
        None | Some(0) => String::new(),
        Some(n) => format!(" … {n} more\n"),
    };
    let mut out = format!("{}\n", project.title);
    if let Some(root) = project.root {
        let ancestors = project.ancestors(root);
        let _ = writeln!(
            out,
            "root {}: known ancestors: {}, generations: {}",
            person_name(project, root),
            ancestors.len(),
            ancestors.values().max().unwrap_or(&0)
        );
        // Where the lines end is where research continues.
        let mut ends: Vec<(u32, Id)> = ancestors
            .iter()
            .filter(|(id, _)| project.birth_parents(**id).is_empty())
            .map(|(id, generation)| (*generation, *id))
            .collect();
        ends.sort_unstable();
        let shown = ends
            .iter()
            .take(MOST)
            .map(|(_, id)| person_name(project, *id));
        let _ = writeln!(
            out,
            "lines end at: {}{}",
            join("; ", shown),
            more(ends.len())
        );
    }
    let counts = Kind::ALL.map(|k| (project.count(k), k));
    let counts = counts.iter().filter(|(n, _)| *n > 0).map(|(n, k)| match k {
        Kind::Person => format!("{n} people"),
        Kind::Story => format!("{n} stories"),
        k => format!("{n} {k}s"),
    });
    let _ = writeln!(out, "{}", join(", ", counts));
    let mut certainty: BTreeMap<Certainty, u32> = BTreeMap::new();
    for (_, c) in project.claims() {
        *certainty.entry(c.certainty).or_default() += 1;
    }
    let certainty = certainty
        .iter()
        .rev()
        .map(|(c, n)| format!("{n} {}", c.as_str()));
    let _ = writeln!(out, "claims: {}", join(", ", certainty));

    let findings = check::check(project);
    let serious = findings
        .iter()
        .filter(|f| f.severity == Severity::Contradiction)
        .count();
    let _ = writeln!(
        out,
        "check: {} findings, {serious} of them contradictions",
        findings.len()
    );
    if suggestions > 0 {
        let _ = writeln!(out, "{suggestions} suggestions wait for a person");
    }
    reminders(&mut out, project);

    let open: Vec<_> = project
        .questions()
        .filter(|(_, q)| q.status == Status::Open)
        .collect();
    if !open.is_empty() {
        out.push_str("\nopen questions:\n");
        let left = more(open.len());
        for (id, q) in open.into_iter().take(MOST) {
            let next = q
                .next
                .first()
                .map(|n| format!("next: {}", shorten(n, 140)))
                .unwrap_or_default();
            let private = q.visible_to.as_ref().is_some_and(Vec::is_empty);
            let private = if private { " [private]" } else { "" };
            let taken = reserved.iter().find(|r| r.about == id);
            let taken = taken.map_or_else(String::new, |r| format!(" [{} works on it]", r.by));
            let title = format!("{id} {}{private}{taken}", q.title);
            let _ = writeln!(out, "  {}", join(" — ", [title, next]));
        }
        out.push_str(&left);
    }
    if !recent.is_empty() {
        out.push_str("\nrecent changes:\n");
        for set in recent {
            let _ = write!(out, "  {}", change_set(set));
        }
    }
    out
}
