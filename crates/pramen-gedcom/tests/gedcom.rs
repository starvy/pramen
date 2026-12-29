//! Files and projects as whole: what comes in, what goes out, and what survives both.

#![allow(clippy::unwrap_used)]

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

use pramen_core::{
    HistoricalDate, Id, Op, Project, Viewer,
    change::apply,
    date::PartialDate,
    model::{Certainty, ClaimKind, Parentage, Quality},
    project::Export as Plain,
};
use pramen_gedcom::{Import, Options, ReadError, StoredFile, Version, export, import};

const TODAY: PartialDate = PartialDate {
    year: 2026,
    month: Some(12),
    day: Some(29),
};

fn applied(project: &mut Project, ops: &[Op]) {
    let mut last = BTreeMap::new();
    for (id, _) in project.iter() {
        last.insert(id.kind, id.number);
    }
    apply(project, ops, |kind| {
        let n = last.entry(kind).or_insert(0);
        *n += 1;
        *n
    })
    .unwrap();
}

fn project(ops: &str) -> Project {
    let mut project = Project::new("Novák of Lhota".to_owned(), None);
    applied(&mut project, &serde_json::from_str::<Vec<Op>>(ops).unwrap());
    project
}

/// A library that has every file whose name is a hash, and `mill.jpg`.
fn library(path: &str) -> Option<StoredFile> {
    let name = path.rsplit(['/', '\\']).next()?;
    let (hash, extension) = name.rsplit_once('.')?;
    let hash = if hash == "mill" {
        "b".repeat(64)
    } else {
        hash.to_owned()
    };
    (extension == "jpg"
        && hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    .then(|| StoredFile {
        hash,
        extension: extension.to_owned(),
    })
}

fn read(text: &str) -> Import {
    import(
        text.as_bytes(),
        "novak.ged",
        None,
        &Project::default(),
        &mut library,
    )
    .unwrap()
}

/// The project a file becomes, and the report.
fn imported(body: &str) -> (Project, String) {
    let import = read(&format!(
        "0 HEAD\n1 GEDC\n2 VERS 5.5.1\n1 CHAR UTF-8\n{body}\n0 TRLR\n"
    ));
    let mut project = Project::default();
    applied(&mut project, &import.ops);
    (project, import.report.text(None))
}

fn person(project: &Project, name: &str) -> Id {
    let found = project.persons().find(|(_, p)| p.name == name);
    found.unwrap_or_else(|| panic!("no {name}")).0
}

/// Claims as text without ids: `Jan Novák birth 1773 Lhota, Kunov [Baptism of Jan]`.
fn claims(project: &Project) -> BTreeSet<String> {
    let name = |id: Id| project.person(id).unwrap().name.clone();
    let readable = |text: &str| {
        let mut text = text.to_owned();
        for (range, id) in pramen_core::cite::citations(&text.clone())
            .into_iter()
            .rev()
        {
            text.replace_range(range, &name(id));
        }
        text
    };
    let line = |c: &pramen_core::model::Claim| {
        let mut ends = vec![name(c.person)];
        ends.extend(c.other.map(name));
        if c.kind != ClaimKind::Parent {
            ends.sort();
        }
        let mut records: Vec<_> = c
            .records
            .iter()
            .map(|r| project.record(*r).unwrap().title.clone())
            .collect();
        records.sort();
        // What a file says is never proof, so `certain` comes back as `probable`.
        let certainty = c.certainty.min(Certainty::Probable);
        format!(
            "{} {} {} {} | {} | {} | {} {:?} | {} {records:?} | {} | {:?}",
            ends.join("+"),
            c.kind.as_str(),
            c.parentage.as_str(),
            c.name_type.map_or("", pramen_core::model::NameType::as_str),
            readable(&c.value),
            c.date.map_or_else(String::new, |d| d.to_string()),
            c.place.map_or_else(String::new, |p| project.place_path(p)),
            c.house,
            certainty.as_str(),
            c.note,
            c.visible_to,
        )
    };
    project
        .claims()
        .filter(|(_, c)| c.certainty != Certainty::Refuted)
        .map(|(_, c)| line(c))
        .collect()
}

/// Everything but claims, without ids.
fn others(project: &Project) -> BTreeSet<String> {
    let name = |id: Option<Id>| id.map(|id| project.person(id).unwrap().name.clone());
    let place = |id: Id| project.place_path(id);
    let people = project.persons().map(|(_, p)| format!("{p:?}"));
    let imported = |title: &str| title.starts_with("GEDCOM file") || title.starts_with("What ");
    let sources = project
        .sources()
        .filter(|(_, s)| !imported(&s.title))
        .map(|(_, s)| {
            let places: Vec<String> = s.places.iter().map(|p| place(*p)).collect();
            format!(
                "{} {:?} {} {} {} {places:?} {:?} {}",
                s.title, s.quality, s.repository, s.call_number, s.url, s.date, s.note
            )
        });
    let records = project
        .records()
        .filter(|(_, r)| !imported(&r.title))
        .map(|(id, r)| {
            let source = &project.source(r.source).unwrap().title;
            // Whom a claim links already comes back as a name only; the others keep the link.
            let linked = |m: &pramen_core::model::Mention| {
                let claims = m
                    .person
                    .map(|p| project.claims_about(p))
                    .unwrap_or_default();
                m.person
                    .filter(|_| !claims.iter().any(|(_, c)| c.records.contains(&id)))
            };
            let people: BTreeSet<_> = r
                .people
                .iter()
                .map(|m| {
                    (
                        linked(m).map_or_else(|| Some(m.name.clone()), |p| name(Some(p))),
                        m.role.clone(),
                    )
                })
                .collect();
            let files = r.parts.iter().filter(|p| p.file.is_some()).count();
            format!(
                "{source}: {} {:?} {people:?} {:?} {} {} {} {} {} {} {files}",
                r.title,
                r.kind,
                r.date,
                r.date_text,
                r.page,
                r.url,
                r.transcription,
                r.doubts,
                r.summary
            )
        });
    let places = project
        .places()
        .map(|(id, p)| format!("{} {} {:?} {}", place(id), p.kind, p.at, p.note));
    let files = project.files().map(|(_, f)| {
        let people: Vec<_> = f.people.iter().map(|p| name(Some(p.person))).collect();
        let source = f.source.map(|s| project.source(s).unwrap().title.clone());
        format!("{} {} {people:?} {source:?} {}", f.title, f.hash, f.note)
    });
    people
        .chain(sources)
        .chain(records)
        .chain(places)
        .chain(files)
        .collect()
}

const FAMILY: &str = r#"[
 {"op":"create","kind":"place","ref":"$bohemia","data":{"name":"Bohemia","kind":"country"}},
 {"op":"create","kind":"place","ref":"$lhota","data":{"name":"Lhota","kind":"village","within":"$bohemia","at":[49.5,14.25],"note":"Later drowned by a dam"}},
 {"op":"create","kind":"place","ref":"$ohio","data":{"name":"Toledo","at":[41.65,-83.53]}},
 {"op":"create","kind":"source","ref":"$book","data":{"title":"Baptisms, Lhota 1770-1784","repository":"Archive in Kunov","call_number":"12-3","url":"https://archive.example/12-3","date":"1770/1784","places":["$lhota"],"note":"Ink has faded"}},
 {"op":"create","kind":"source","ref":"$report","data":{"title":"A cousin's report","quality":"secondary"}},
 {"op":"create","kind":"file","ref":"$photo","data":{"title":"The mill","hash":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","extension":"jpg","people":[{"person":"$jan"}],"source":"$report","note":"Taken from the bridge"}},
 {"op":"create","kind":"record","ref":"$entry","data":{"source":"$book","kind":"birth","title":"Baptism of Jan Novák","date":"1773-01-27","date_text":"the day after St Agnes","page":"p. 94","parts":[{"file":"$photo"}],"url":"https://archive.example/12-3/94","transcription":"Joannes, pater Wenceslaus Nowak @ Lhota,\npatrinus Petrus Dworzak, who was a miller in the village below the hill and whose name returns in nearly every entry of this volume, so that he must have been the godfather of half of the village; he signs with three crosses","summary":"Jan is baptised in the parish church.","doubts":"The month may be February"}},
 {"op":"create","kind":"record","ref":"$census","data":{"source":"$book","kind":"census","title":"Household of the Nováks","people":[{"name":"Matěj (?)","role":"servant"},{"name":"Johann Nowak","role":"head","person":"$jan"},{"name":"Kateřina"},{"name":"Petr","role":"lodger","person":"$petr"}]}},
 {"op":"create","kind":"record","ref":"$letter","data":{"source":"$report","kind":"other","title":"What the cousin says"}},
 {"op":"create","kind":"person","ref":"$jan","data":{"name":"Jan Novák","given":"Jan","surname":"Novák","sex":"male","variants":["Joannes Nowak"],"note":"Miller.\n\n  @home in the mill"}},
 {"op":"create","kind":"person","ref":"$vaclav","data":{"name":"Václav Novák","given":"Václav","surname":"Novák","sex":"male"}},
 {"op":"create","kind":"person","ref":"$anna","data":{"name":"Anna Nováková","given":"Anna","surname":"Nováková","sex":"female"}},
 {"op":"create","kind":"person","ref":"$karel","data":{"name":"Karel Dvořák ml.","given":"Karel","surname":"Dvořák","sex":"male"}},
 {"op":"create","kind":"person","ref":"$eva","data":{"name":"Eva","given":"Eva","sex":"female"}},
 {"op":"create","kind":"person","ref":"$petr","data":{"name":"Petr Dvořák","given":"Petr","surname":"Dvořák"}},
 {"op":"create","kind":"person","ref":"$child","data":{"name":"Josef Novák","given":"Josef","surname":"Novák","sex":"male"}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"birth","date":"about 1773","place":"$lhota","house":"12","certainty":"probable","note":"Baptised at once","records":["$letter"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"baptism","date":"1773-01-27","place":"$lhota","certainty":"certain","records":["$entry"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"parent","other":"$vaclav","certainty":"certain","records":["$entry"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"parent","other":"$anna","certainty":"certain","records":["$entry"]}},
 {"op":"create","kind":"claim","data":{"person":"$anna","kind":"parent","other":"$petr","certainty":"possible","note":"Same house","records":["$letter"]}},
 {"op":"create","kind":"claim","data":{"person":"$child","kind":"parent","other":"$jan","certainty":"probable","records":["$census"]}},
 {"op":"create","kind":"claim","data":{"person":"$child","kind":"parent","other":"$eva","parentage":"step","certainty":"probable","records":["$census"]}},
 {"op":"create","kind":"claim","data":{"person":"$child","kind":"parent","other":"$karel","parentage":"adoptive","date":"1802","certainty":"probable","records":["$letter"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"marriage","other":"$eva","date":"1800-02-11","place":"$lhota","value":"civil","certainty":"certain","records":["$census"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"divorce","other":"$eva","date":"after 1805","certainty":"possible","note":"She moved away","records":["$letter"]}},
 {"op":"create","kind":"claim","data":{"person":"$karel","kind":"partner","other":"$anna","value":"Engagement","date":"1770","certainty":"probable","records":["$letter"]}},
 {"op":"create","kind":"claim","data":{"person":"$petr","kind":"partner","other":"$eva","certainty":"probable","records":["$census"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"death","date":"before 1850-03","value":"consumption","certainty":"probable","records":["$letter"],"visible_to":[]}},
 {"op":"create","kind":"claim","data":{"person":"$vaclav","kind":"death","certainty":"probable","records":["$letter"]}},
 {"op":"create","kind":"claim","data":{"person":"$vaclav","kind":"burial","date":"1567-03-05","certainty":"probable","records":["$letter"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"residence","date":"1800/1810","place":"$ohio","value":"tenant","certainty":"probable","records":["$census"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"occupation","value":"miller","date":"1801","certainty":"probable","records":["$census"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"military","value":"28th infantry","date":"1793/1799","certainty":"probable","records":["$letter"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"origin","place":"$bohemia","certainty":"probable","records":["$letter"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"event","value":"Emigration","date":"1799","place":"$ohio","certainty":"probable","records":["$letter"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"event","value":"Education: two years of school","certainty":"probable","records":["$letter"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"event","value":"Fell from the roof: twice","date":"1780/1785","certainty":"probable","records":["$letter"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"event","value":"godfather: [Petr Dvořák]($petr)","certainty":"probable","records":["$entry"]}},
 {"op":"create","kind":"claim","data":{"person":"$anna","kind":"name","name_type":"married","value":"Anna Dvořáková","certainty":"probable","records":["$letter"]}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"name","name_type":"farm","value":"Jan Mlynář","certainty":"possible","note":"Told by the cousin"}},
 {"op":"create","kind":"claim","data":{"person":"$jan","kind":"birth","date":"1790","certainty":"refuted","note":"Another Jan"}},
 {"op":"create","kind":"question","data":{"title":"Where was Václav born?"}},
 {"op":"create","kind":"lookup","data":{"sought":"Václav 1740-1750","outcome":"not_found","source":"$book"}}
]"#;

/// Differences between what went out and what came back, one line each.
fn differences(before: &BTreeSet<String>, after: &BTreeSet<String>) -> Vec<String> {
    let gone = before.difference(after).map(|line| format!("- {line}"));
    gone.chain(after.difference(before).map(|line| format!("+ {line}")))
        .collect()
}

#[test]
fn a_family_survives_both_versions() {
    let original = project(FAMILY);
    for version in [Version::V7, Version::V551] {
        let out = export(
            &original,
            Options {
                version,
                today: TODAY,
            },
        );
        let import = read(&out.text);
        let mut back = Project::default();
        applied(&mut back, &import.ops);
        assert_eq!(import.report.text(None), "", "{version:?}\n{}", out.text);
        // Two claims rest on nothing but a note; here everything has at least the file.
        let expected: BTreeSet<String> = claims(&original)
            .into_iter()
            .map(|c| c.replace(" [] |", " [\"What novak.ged states without a source\"] |"))
            .collect();
        let differ = differences(&expected, &claims(&back));
        assert!(
            differ.is_empty(),
            "{version:?}\n{}\n{}",
            differ.join("\n"),
            out.text
        );
        let differ = differences(&others(&original), &others(&back));
        assert!(
            differ.is_empty(),
            "{version:?}\n{}\n{}",
            differ.join("\n"),
            out.text
        );
        assert!(
            back.claims()
                .all(|(_, c)| c.certainty != Certainty::Certain)
        );

        let losses = out.report.text(None);
        for loss in [
            "refuted `birth` claim",
            "question",
            "search",
            "only `probable`",
        ] {
            assert!(losses.contains(loss), "{loss}: {losses}");
        }
        // A second trip changes nothing any more.
        let again = export(
            &back,
            Options {
                version,
                today: TODAY,
            },
        );
        let mut twice = Project::default();
        applied(&mut twice, &read(&again.text).ops);
        assert_eq!(differences(&claims(&back), &claims(&twice)), [""; 0]);
    }
}

#[test]
fn lines_obey_the_standard() {
    let original = project(FAMILY);
    for version in [Version::V7, Version::V551] {
        let text = export(
            &original,
            Options {
                version,
                today: TODAY,
            },
        )
        .text;
        let mut level = 0;
        for line in text.lines() {
            let next: usize = line.split(' ').next().unwrap().parse().unwrap();
            assert!(next <= level + 1, "{line}");
            assert_eq!(line, line.trim_end(), "{line}");
            level = next;
            if version == Version::V551 {
                assert!(line.chars().count() <= 255, "{line}");
            } else {
                assert!(!line.contains(" CONC "), "{line}");
            }
        }
        assert!(text.starts_with("0 HEAD\n") && text.ends_with("0 TRLR\n"));
        // Not the standard but Gramps wants the family of a person before that of the birth.
        for person in text.split("\n0 ") {
            let of_birth = person.find("\n2 FAMC");
            assert!(
                of_birth.is_none_or(|at| person[..at].contains("\n1 FAMC")),
                "{person}"
            );
        }
    }
}

#[test]
fn what_nobody_proved_does_not_look_proven() {
    let (project, _) = imported(
        "0 @S1@ SOUR\n1 TITL Register\n0 @S2@ SOUR\n1 TITL Web tree\n\
         0 @I1@ INDI\n1 NAME Jan /Novák/\n\
         1 BIRT\n2 DATE 1773\n2 SOUR @S1@\n3 PAGE p. 94\n3 QUAY 3\n\
         1 DEAT\n2 DATE 1850\n2 SOUR @S2@\n3 QUAY 1\n\
         1 OCCU miller",
    );
    let jan = person(&project, "Jan Novák");
    let judged = |kind| {
        let (_, claim) = project.best(jan, kind).unwrap();
        let record = project.record(claim.records[0]).unwrap();
        (claim.certainty, project.source(record.source).unwrap())
    };
    let (certainty, source) = judged(ClaimKind::Birth);
    assert_eq!(
        (certainty, source.quality),
        (Certainty::Probable, Quality::Original)
    );
    let (certainty, source) = judged(ClaimKind::Death);
    assert_eq!(
        (certainty, source.quality),
        (Certainty::Possible, Quality::Secondary)
    );
    let (certainty, source) = judged(ClaimKind::Occupation);
    assert_eq!(
        (certainty, source.quality),
        (Certainty::Probable, Quality::Secondary)
    );
    assert_eq!(source.title, "GEDCOM file novak.ged");
}

#[test]
fn families_become_links_of_the_right_kind() {
    let (project, report) = imported(
        "0 @I1@ INDI\n1 NAME Karel /Novák/\n1 SEX M\n1 FAMC @F1@\n2 PEDI Unknown\n1 FAMC @F2@\n2 PEDI adopted\n1 FAMC @F3@\n2 PEDI step\n\
         0 @I2@ INDI\n1 NAME Jan /Novák/\n1 SEX M\n1 FAMS @F1@\n\
         0 @I3@ INDI\n1 NAME Eva //\n1 SEX F\n1 FAMS @F1@\n1 FAMS @F3@\n\
         0 @I4@ INDI\n1 NAME Petr /Dvořák/\n1 SEX M\n1 FAMS @F2@\n\
         0 @I5@ INDI\n1 NAME Josef /Černý/\n1 SEX M\n\
         0 @I6@ INDI\n1 NAME Marie /Nováková/\n1 SEX F\n\
         0 @F1@ FAM\n1 HUSB @I2@\n1 CHIL @I1@\n1 CHIL @I6@\n2 _FREL Step\n2 _MREL Natural\n1 MARR\n2 DATE 11 FEB 1731/32\n\
         0 @F2@ FAM\n1 HUSB @I4@\n1 CHIL @I1@\n\
         0 @F3@ FAM\n1 HUSB @I5@\n1 WIFE @I3@\n1 CHIL @I1@\n1 ANUL Y",
    );
    let id = |name| person(&project, name);
    let parent = |child, parent| {
        let (_, claim) = project
            .claims()
            .find(|(_, c)| {
                c.kind == ClaimKind::Parent && c.person == id(child) && c.other == Some(id(parent))
            })
            .unwrap();
        claim.parentage
    };
    let parents = [
        ("Karel Novák", "Jan Novák", Parentage::Birth),
        ("Karel Novák", "Eva", Parentage::Birth),
        ("Karel Novák", "Petr Dvořák", Parentage::Adoptive),
        ("Karel Novák", "Josef Černý", Parentage::Step),
        ("Marie Nováková", "Jan Novák", Parentage::Step),
        ("Marie Nováková", "Eva", Parentage::Birth),
    ];
    for (child, other, expected) in parents {
        assert_eq!(parent(child, other), expected, "{child} {other}");
    }
    let count = |kind| project.claims().filter(|(_, c)| c.kind == kind).count();
    assert_eq!(count(ClaimKind::Parent), parents.len());
    assert_eq!(
        (count(ClaimKind::Marriage), count(ClaimKind::Divorce)),
        (1, 1)
    );
    let (_, marriage) = project
        .claims()
        .find(|(_, c)| c.kind == ClaimKind::Marriage)
        .unwrap();
    assert_eq!(marriage.date.unwrap().to_string(), "1732-02-11");
    assert_eq!(marriage.note, "Date as given: 11 FEB 1731/32");
    assert!(report.contains("date: converted"), "{report}");
}

#[test]
fn unknown_and_private_things_are_kept_and_listed() {
    let (project, report) = imported(
        "0 @N1@ NOTE Shared text\n0 @N2@ NOTE Forgotten\n\
         0 @I1@ INDI\n1 NAME Jan /Novák/\n2 NICK Honza\n1 NAME Johann /Nowak/\n1 NAME Jan /Mlynář/\n2 TYPE married\n\
         1 _DOG Rex\n2 DATE 1990\n1 _UID 123\n1 NOTE @N1@\n1 RESN confidential\n1 SSN 1234\n1 CONF\n\
         1 OBJE\n2 FILE C:\\pictures\\portrait.jpg\n1 OBJE\n2 FILE C:\\pictures\\mill.jpg\n1 OCCU $x\n\
         1 ASSO @I2@\n2 RELA godfather\n1 FAMC @F9@\n\
         0 @I2@ INDI\n1 NAME Petr /Dvořák/\n1 ALIA @I1@\n1 ALIA $y\n\
         0 @F1@ FAM\n1 HUSB @I2@\n1 RESN confidential\n1 NOTE Only for me\n\
         0 @X1@ _LOC\n1 NAME Lhota",
    );
    let jan = person(&project, "Jan Novák");
    let body = project.person(jan).unwrap();
    assert_eq!(body.note, "_DOG Rex; DATE 1990\nShared text");
    assert_eq!(body.variants, ["Johann Nowak"]);
    assert_eq!(body.visible_to.as_deref(), Some(&[][..]));
    let values: BTreeSet<&str> = project.claims().map(|(_, c)| c.value.as_str()).collect();
    let godfather = format!(
        "godfather: [Petr Dvořák]({})",
        person(&project, "Petr Dvořák")
    );
    for value in [
        "Honza",
        "Jan Mlynář",
        "Social security number: 1234",
        "$x ",
        godfather.as_str(),
    ] {
        assert!(values.contains(value), "{value}: {values:?}");
    }
    assert_eq!(project.files().next().unwrap().1.people[0].person, jan);
    assert_eq!(project.questions().next().unwrap().1.persons.len(), 2);
    let public = project.seen_by(&Viewer::Member {
        groups: BTreeSet::new(),
    });
    let public = serde_json::to_string(&public.export()).unwrap();
    assert!(!public.contains("Only for me"), "{public}");
    for line in [
        "INDI._UID: bookkeeping of the other program",
        "INDI.CONF: states nothing: no text, date, place or `Y`",
        r"beside the file; `pramen add` it (line 21: C:\pictures\portrait.jpg)",
        "INDI._DOG",
        "0.NOTE: nothing refers to it",
        "0._LOC: a kind of record pramen does not know",
        "INDI.FAMC: the family is not in the file (family F9)",
    ] {
        assert!(report.contains(line), "{line}\n{report}");
    }
}

#[test]
fn places_are_shared_and_nested() {
    let body = "0 @I1@ INDI\n1 NAME Jan\n1 BIRT\n2 PLAC Lhota, Kunov, Bohemia\n3 MAP\n4 LATI N49.5\n4 LONG W14.25\n\
                1 DEAT\n2 PLAC Kunov, , Bohemia\n1 BURI\n2 PLAC Lhota,Kunov ,Bohemia";
    let (project, _) = imported(body);
    let paths: BTreeSet<String> = project
        .places()
        .map(|(id, _)| project.place_path(id))
        .collect();
    assert_eq!(
        paths,
        ["Bohemia", "Kunov, Bohemia", "Lhota, Kunov, Bohemia"]
            .map(str::to_owned)
            .into()
    );
    let lhota = project.places().find(|(_, p)| p.name == "Lhota").unwrap().1;
    assert_eq!(lhota.at, Some([49.5, -14.25]));
    // Into a project that knows them, they are not written again.
    let text = format!("0 HEAD\n{body}\n");
    let second = import(text.as_bytes(), "b.ged", None, &project, &mut library).unwrap();
    let mut both = project.clone();
    applied(&mut both, &second.ops);
    assert_eq!(both.places().count(), 3);
}

#[test]
fn circles_do_not_refuse_the_whole_file() {
    let (project, report) = imported(
        "0 @I1@ INDI\n1 NAME A\n0 @I2@ INDI\n1 NAME B\n0 @I3@ INDI\n1 NAME C\n\
         0 @F1@ FAM\n1 HUSB @I1@\n1 CHIL @I2@\n0 @F2@ FAM\n1 HUSB @I2@\n1 CHIL @I3@\n\
         0 @F3@ FAM\n1 HUSB @I3@\n1 CHIL @I1@\n1 CHIL @I3@",
    );
    assert_eq!(project.claims().count(), 2);
    assert!(
        report.contains("their own ancestor") && report.contains("a child of itself"),
        "{report}"
    );
}

#[test]
fn pictures_and_sources_that_point_at_each_other() {
    let mut body = String::new();
    for n in 0..5000 {
        let hash = format!("{n:064}");
        let next = (n + 1) % 5000;
        write!(
            body,
            "0 @O{n}@ OBJE\n1 FILE {hash}.jpg\n1 SOUR @S{n}@\n0 @S{n}@ SOUR\n1 OBJE @O{next}@\n"
        )
        .unwrap();
    }
    let (project, _) = imported(&body);
    assert_eq!(
        project.files().filter(|(_, f)| f.source.is_some()).count(),
        5000
    );
}

#[test]
fn the_same_file_is_refused() {
    let text = "0 HEAD\n0 @I1@ INDI\n1 NAME Jan /Novák/\n1 BIRT\n2 DATE 1773\n0 TRLR\n";
    let mut project = Project::default();
    applied(&mut project, &read(text).ops);
    let again = import(text.as_bytes(), "copy.ged", None, &project, &mut library);
    assert!(matches!(again, Err(ReadError::Again(_))));
    // A later version of the file is not the same, but its people are known.
    let later = import(
        format!("{text}\n").as_bytes(),
        "novak.ged",
        None,
        &project,
        &mut library,
    );
    assert_eq!(
        later.unwrap().known,
        [("Jan Novák".to_owned(), person(&project, "Jan Novák"))]
    );
    let error = import(b"PNG", "a.png", None, &project, &mut library).unwrap_err();
    assert!(error.to_string().contains("0 HEAD"));
}

#[test]
fn an_export_tells_no_more_than_the_public_may_know() {
    let mut project = project(
        r#"[
     {"op":"create","kind":"source","data":{"title":"Register"}},
     {"op":"create","kind":"record","data":{"source":"S1","kind":"birth","title":"Birth of Karel","transcription":"Karel Novák, son of Petr Novák"}},
     {"op":"create","kind":"person","data":{"name":"Karel Novák","surname":"Novák","sex":"male","note":"Phone 123"}},
     {"op":"create","kind":"person","data":{"name":"Petr Novák","sex":"male"}},
     {"op":"create","kind":"person","data":{"name":"Josef Novák","sex":"male"}},
     {"op":"create","kind":"person","data":{"name":"Václav Novák","sex":"male"}},
     {"op":"create","kind":"person","data":{"name":"Eva Malá","sex":"female"}},
     {"op":"create","kind":"person","data":{"name":"Secret Uncle"}},
     {"op":"create","kind":"claim","data":{"person":"P1","kind":"birth","date":"1980-05-01","certainty":"certain","records":["R1"]}},
     {"op":"create","kind":"claim","data":{"person":"P1","kind":"parent","other":"P2","certainty":"certain","records":["R1"]}},
     {"op":"create","kind":"claim","data":{"person":"P2","kind":"parent","other":"P3","certainty":"certain","records":["R1"]}},
     {"op":"create","kind":"claim","data":{"person":"P3","kind":"parent","other":"P4","certainty":"certain","records":["R1"]}},
     {"op":"create","kind":"claim","data":{"person":"P1","kind":"marriage","other":"P5","date":"2005","certainty":"certain","records":["R1"]}},
     {"op":"create","kind":"claim","data":{"person":"P3","kind":"birth","date":"1900","certainty":"certain","records":["R1"]}},
     {"op":"create","kind":"claim","data":{"person":"P6","kind":"death","date":"1950","certainty":"certain","records":["R1"],"visible_to":[]}}
    ]"#,
    );
    let year = |project: &Project| {
        let options = Options {
            version: Version::V7,
            today: TODAY,
        };
        export(&project.seen_by(&Viewer::Public { year: 2026 }), options).text
    };
    project.root = Some(person(&project, "Karel Novák"));
    let text = year(&project);
    for secret in ["Karel", "Petr", "Eva", "1980", "2005", "123"] {
        assert!(!text.contains(secret), "{secret}: {text}");
    }
    // Josef was born too long ago, and his father before him; Karel and Petr hold the tree together.
    assert!(text.contains("Josef") && text.contains("Václav"));
    assert_eq!(text.matches("1 NAME Living\n").count(), 2);
    assert_eq!(text.matches("1 FAMC").count(), 3);

    let ops = r#"[{"op":"create","kind":"claim","data":{"person":"P1","kind":"death","date":"2020","certainty":"possible","note":"?"}}]"#;
    applied(&mut project, &serde_json::from_str::<Vec<Op>>(ops).unwrap());
    // Perhaps dead is perhaps alive.
    assert!(!year(&project).contains("Karel"));
}

/// Bits that mean something in some place.
const WORDS: &[&str] = &[
    "@",
    "@@",
    "@I1@",
    "@P1@",
    "@#D",
    "/",
    "//",
    ",",
    "$p1",
    "[P1](",
    "(",
    ")",
    "BET",
    "AND",
    "99",
    "-1",
    "\u{301}",
    "\u{0}",
    "\u{FEFF}",
    "9999999999",
    "@#DHEBREW@ 1 TSH 9999",
    "%2e%2e/a.jpg",
    "\n",
    "\r",
    " ",
    "ř",
];

/// Whatever is in a file, it is read or refused, and what is read fits a project.
#[test]
fn no_input_panics() {
    let good = export(
        &project(FAMILY),
        Options {
            version: Version::V551,
            today: TODAY,
        },
    )
    .text;
    let mut seed = 7_u64;
    let mut random = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).unwrap() % below
    };
    let lines: Vec<&str> = good.lines().collect();
    for round in 0..400 {
        let mut text: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
        for _ in 0..=random(30) {
            let at = 1 + random(text.len() - 1);
            let other = random(text.len());
            match random(5) {
                0 => text.swap(at, other.max(1)),
                1 => drop(text.remove(at)),
                2 => {
                    text[at] = format!(
                        "{} {}",
                        random(100),
                        text[at].split_once(' ').map_or("", |l| l.1)
                    );
                }
                3 => text[at].push_str(WORDS[random(WORDS.len())]),
                _ => {
                    let cut = text[at]
                        .char_indices()
                        .map(|(i, _)| i)
                        .nth(random(9))
                        .unwrap_or(0);
                    text[at].insert_str(cut, WORDS[random(WORDS.len())]);
                }
            }
        }
        let mut bytes = text.join("\n").into_bytes();
        for _ in 0..random(4) {
            let at = random(bytes.len() - 10) + 10;
            bytes[at] = u8::try_from(random(256)).unwrap();
        }
        let mut project = Project::default();
        for encoding in [None, Some("ANSEL"), Some("windows-1250")] {
            if let Ok(import) = import(&bytes, "x.ged", encoding, &project.clone(), &mut library)
                && encoding.is_none()
            {
                applied(&mut project, &import.ops);
                let shown = project.seen_by(&Viewer::Public { year: 2026 });
                let version = if round % 2 == 0 {
                    Version::V7
                } else {
                    Version::V551
                };
                let text = export(
                    &shown,
                    Options {
                        version,
                        today: TODAY,
                    },
                )
                .text;
                read(&text);
            }
        }
    }
}

#[test]
fn deep_wide_and_endless_files() {
    let mut deep = "0 HEAD\n0 @I1@ INDI\n".to_owned();
    for level in 1..20_000 {
        writeln!(deep, "{} NOTE x", level.min(120)).unwrap();
    }
    read(&deep);
    read(&format!(
        "0 HEAD\n0 @I1@ INDI\n1 BIRT\n2 PLAC {}\n",
        ",a".repeat(200_000)
    ));
    let _ = import(
        &vec![0xE2; 100_000],
        "x.ged",
        Some("ANSEL"),
        &Project::default(),
        &mut library,
    );
}

/// One long note that everybody shares must not fill the memory, nor many citations that many children share.
#[test]
fn shared_text_is_not_copied_without_end() {
    let mut text = format!("0 HEAD\n0 @N1@ NOTE {}\n", "x".repeat(1 << 20));
    for n in 0..20_000 {
        write!(text, "0 @I{n}@ INDI\n1 NAME A\n1 NOTE @N1@\n").unwrap();
    }
    let import = read(&text);
    let size = serde_json::to_string(&import.ops).unwrap().len();
    assert!(size < 8 * text.len(), "{size}");
    assert!(import.report.text(Some(3)).contains("shared by too many"));

    let long = "x".repeat(200_000);
    let mut text = format!("0 HEAD\n0 @H@ INDI\n1 NAME {long}\n");
    let mut family = "0 @F@ FAM\n1 HUSB @H@\n".to_owned();
    for n in 0..2000 {
        write!(text, "1 SOUR s\n2 PAGE {n}\n").unwrap();
        write!(family, "1 CHIL @I{n}@\n1 SOUR s\n2 PAGE {n}\n").unwrap();
    }
    for n in 0..2000 {
        writeln!(text, "0 @I{n}@ INDI").unwrap();
    }
    text += &family;
    let size = serde_json::to_string(&read(&text).ops).unwrap().len();
    assert!(size < 5_000_000, "{size}");
}

#[test]
fn a_date_before_the_reform_is_julian() {
    let date: HistoricalDate = "1567-03-05".parse().unwrap();
    let project = project(FAMILY);
    assert!(project.claims().any(|(_, c)| c.date == Some(date)));
    let text = export(
        &project,
        Options {
            version: Version::V7,
            today: TODAY,
        },
    )
    .text;
    assert!(text.contains("2 DATE JULIAN 5 MAR 1567"));
    // Nothing about the project but its content goes out.
    let plain: Plain = project.export();
    assert!(!plain.title.is_empty());
}
