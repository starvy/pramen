//! What the owner has to know before anything is written: who is left out, and what only they can judge.

use std::{collections::BTreeSet, fmt::Write as _};

use pramen_core::{
    Entity, HistoricalDate, Id, Kind, LIFETIME, Project, Viewer,
    model::{Certainty, ClaimKind},
    name::fold,
};
use pramen_engine::Engine;

use crate::Result;

/// Longer lists are cut; the whole of it would hide what matters.
const MOST: usize = 40;

/// Text for the owner. It names the people the website does not.
pub fn report(engine: &mut Engine, year: i32) -> Result<String> {
    let project = engine.project()?;
    let viewer = Viewer::Public { year };
    let living = project.private(&viewer);
    let hidden = project.hidden_from(&viewer);
    let oldest = year - LIFETIME;
    let mut out = String::new();

    if living.is_empty() {
        let _ = writeln!(out, "nobody is treated as living");
    } else {
        let _ = writeln!(
            out,
            "{} people are treated as living, because no death is known and they may have been born after {oldest}. The website does not name them; where the tree needs them, it shows `living person`:",
            living.len()
        );
        lines(&mut out, living.iter().copied(), |id| person(&project, id));
    }

    let shown: Vec<Id> = project
        .living(year)
        .into_iter()
        .filter(|id| !hidden.contains_key(id))
        .collect();
    if !shown.is_empty() {
        out.push_str("shown although they may be living, because they are `public`:\n");
        lines(&mut out, shown.into_iter(), |id| person(&project, id));
    }
    let declared: Vec<Id> = project
        .persons()
        .filter(|(id, p)| p.living == Some(false) && !hidden.contains_key(id))
        .map(|(id, _)| id)
        .filter(|id| born_after(&project, *id, oldest) && !dies(&project, *id))
        .collect();
    if !declared.is_empty() {
        out.push_str("shown as dead only because `living` is false:\n");
        lines(&mut out, declared.into_iter(), |id| person(&project, id));
    }

    // What hides itself was limited on purpose, or is waiting for a decision below.
    let because: Vec<(Id, Id)> = hidden
        .iter()
        .filter(|(id, cause)| id != cause && !matches!(id.kind, Kind::Claim | Kind::Lookup))
        .map(|(id, cause)| (*id, *cause))
        .collect();
    if !because.is_empty() {
        out.push_str("left out too, each with what it cites, shows or names:\n");
        let cause = |id: Id| because.iter().find(|b| b.0 == id).map_or(id, |b| b.1);
        lines(&mut out, because.iter().map(|b| b.0), |id| {
            format!("{} ({})", title(&project, id), cause(id))
        });
    }

    let public = project.seen_by(&viewer);
    let silenced: Vec<Id> = public
        .iter()
        .filter(|(_, entity)| entity.note() == Some(""))
        .filter(|(id, _)| !living.contains(id))
        .filter(|(id, _)| project.get(*id).and_then(Entity::note) != Some(""))
        // Nothing but a bare link is left of these anyway.
        .filter(|(id, _)| !hidden.contains_key(id))
        .map(|(id, _)| id)
        .collect();
    if !silenced.is_empty() {
        let _ = writeln!(
            out,
            "shown without their note, because it names somebody who is left out: {}",
            ids(&silenced)
        );
    }

    let undecided: Vec<Id> = project
        .iter()
        .filter(|(id, entity)| match entity {
            Entity::File(f) => f.visible_to.is_none() && hidden.get(id) == Some(id),
            Entity::Record(r) => {
                let scan = r.parts.iter().any(|p| p.scan.is_some());
                scan && !entity.is_published() && !hidden.contains_key(id)
            }
            _ => false,
        })
        .map(|(id, _)| id)
        .collect();
    if !undecided.is_empty() {
        let _ = writeln!(
            out,
            "no permission to show the image of {}: {}",
            undecided.len(),
            ids(&undecided)
        );
    }

    let doubtful = doubtful(&project, &public, &living, oldest);
    if !doubtful.is_empty() {
        let _ = writeln!(
            out,
            "read these yourself before you publish; they have the first name of somebody living, or people nobody has identified in a record younger than {oldest}: {}",
            ids(&doubtful)
        );
    }

    out.push_str(
        "to change this, `pramen apply` one of these, as a person and not through an agent:
  {\"op\":\"update\",\"id\":\"P1\",\"set\":{\"living\":false}}            they have died
  {\"op\":\"update\",\"id\":\"P1\",\"set\":{\"visible_to\":[\"public\"]}}   they agree to be shown; on a file or record: its image may be shown
  {\"op\":\"update\",\"id\":\"T1\",\"set\":{\"visible_to\":[]}}           nobody but you sees it\n",
    );
    Ok(out)
}

fn lines(out: &mut String, items: impl ExactSizeIterator<Item = Id>, text: impl Fn(Id) -> String) {
    let count = items.len();
    for id in items.take(MOST) {
        let _ = writeln!(out, "  {id} {}", text(id));
    }
    if count > MOST {
        let _ = writeln!(out, "  … {} more", count - MOST);
    }
}

fn ids(items: &[Id]) -> String {
    let mut text = items
        .iter()
        .take(MOST)
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" ");
    if items.len() > MOST {
        let _ = write!(text, " … {} more", items.len() - MOST);
    }
    text
}

fn person(project: &Project, id: Id) -> String {
    let name = project.person(id).map_or("?", |p| &p.name);
    format!("{name} {}", project.lifespan(id))
        .trim_end()
        .to_owned()
}

fn title(project: &Project, id: Id) -> &str {
    match project.get(id) {
        Some(Entity::Source(e)) => &e.title,
        Some(Entity::Record(e)) => &e.title,
        Some(Entity::Question(e)) => &e.title,
        Some(Entity::Place(e)) => &e.name,
        Some(Entity::File(e)) => &e.title,
        Some(Entity::Story(e)) => &e.title,
        Some(Entity::Request(e)) => &e.title,
        _ => "",
    }
}

fn born_after(project: &Project, id: Id, year: i32) -> bool {
    let latest = project.born(id).and_then(HistoricalDate::latest);
    latest.is_none_or(|date| date.0 > year)
}

fn dies(project: &Project, id: Id) -> bool {
    project.claims_about(id).iter().any(|(_, c)| {
        matches!(c.kind, ClaimKind::Death | ClaimKind::Burial) && c.certainty != Certainty::Refuted
    })
}

/// What a program cannot judge, among the things that will be published.
fn doubtful(project: &Project, public: &Project, living: &BTreeSet<Id>, oldest: i32) -> Vec<Id> {
    let first_names: BTreeSet<String> = living
        .iter()
        .filter_map(|id| project.person(*id))
        .filter_map(|p| {
            [&p.given, &p.name]
                .into_iter()
                .find(|name| !name.is_empty())
        })
        .filter_map(|name| name.split_whitespace().next())
        .map(fold)
        .collect();
    let mentions = |texts: &[&str]| {
        texts.iter().any(|text| {
            text.split(|c: char| !c.is_alphanumeric())
                .any(|word| first_names.contains(&fold(word)))
        })
    };
    public
        .iter()
        .filter(|(_, entity)| match entity {
            Entity::Story(s) => mentions(&[&s.title, &s.text]),
            Entity::Question(q) => mentions(&[&q.title, &q.text, &q.answer]),
            Entity::Record(r) => {
                let recent = r.date.and_then(HistoricalDate::latest);
                recent.is_some_and(|date| date.0 > oldest)
                    && r.people.iter().any(|m| m.person.is_none())
            }
            _ => false,
        })
        .map(|(id, _)| id)
        .collect()
}
