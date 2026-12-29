//! Findings: things that are allowed but probably wrong, or at least worth a look.

use std::{collections::BTreeMap, fmt::Write as _};

use serde::{Deserialize, Serialize};

use crate::{
    HistoricalDate, Id, Project,
    model::{Certainty, ClaimKind, Quality, Sex},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Cannot all be true.
    Contradiction,
    /// Unusual; often a mix-up of two people.
    Suspicious,
    /// Not wrong, but weaker than it looks.
    Weak,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Contradiction => "contradiction",
            Self::Suspicious => "suspicious",
            Self::Weak => "weak",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Finding {
    pub severity: Severity,
    pub about: Vec<Id>,
    pub message: String,
}

pub const MAX_AGE: i32 = 105;
const PARENT_MIN_AGE: i32 = 14;
const MOTHER_MAX_AGE: i32 = 50;
const FATHER_MAX_AGE: i32 = 75;

/// All findings, most serious first.
pub fn check(project: &Project) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (id, _) in project.persons() {
        check_lifespan(project, id, &mut findings);
        check_order(project, id, &mut findings);
        check_conflicts(project, id, &mut findings);
        check_parents(project, id, &mut findings);
    }
    check_support(project, &mut findings);
    check_readings(project, &mut findings);
    findings.sort();
    findings
}

/// Shortest possible distance in whole years from `from` to `to`; negative if `to` must be earlier.
fn least_years(from: HistoricalDate, to: HistoricalDate) -> Option<i32> {
    let (a, b) = (from.latest()?, to.earliest()?);
    Some(b.0 - a.0 - i32::from((b.1, b.2) < (a.1, a.2)))
}

/// Longest possible distance in whole years from `from` to `to`; negative if `to` must be earlier.
fn most_years(from: HistoricalDate, to: HistoricalDate) -> Option<i32> {
    let (a, b) = (from.earliest()?, to.latest()?);
    Some(b.0 - a.0 - i32::from((b.1, b.2) < (a.1, a.2)))
}

fn check_lifespan(project: &Project, id: Id, findings: &mut Vec<Finding>) {
    let (Some(born), Some(died)) = (project.born(id), project.died(id)) else {
        return;
    };
    let mut report = |severity, message| {
        findings.push(Finding {
            severity,
            about: vec![id],
            message,
        });
    };
    if most_years(born, died).is_some_and(|years| years < 0) {
        report(
            Severity::Contradiction,
            format!("died ({died}) before being born ({born})"),
        );
    } else if let Some(age) = least_years(born, died).filter(|age| *age > MAX_AGE) {
        report(Severity::Suspicious, format!("lived at least {age} years"));
    }
}

/// Events in an order that is not possible.
fn check_order(project: &Project, id: Id, findings: &mut Vec<Finding>) {
    let mut report = |about, message| {
        findings.push(Finding {
            severity: Severity::Contradiction,
            about,
            message,
        });
    };
    let reversed = |first, second| most_years(first, second).is_some_and(|years| years < 0);
    for (first, second, message) in [
        (
            ClaimKind::Birth,
            ClaimKind::Baptism,
            "baptised before birth",
        ),
        (ClaimKind::Death, ClaimKind::Burial, "buried before death"),
    ] {
        let dates = project.date_of(id, first).zip(project.date_of(id, second));
        if let Some((a, b)) = dates.filter(|(a, b)| reversed(*a, *b)) {
            report(vec![id], format!("{message}: {b}, {a}"));
        }
    }
    for (claim_id, claim) in project.claims_about(id) {
        let believed = claim.kind == ClaimKind::Marriage && claim.certainty != Certainty::Refuted;
        let Some(married) = claim.date.filter(|_| believed) else {
            continue;
        };
        if let Some(died) = project.died(id).filter(|died| reversed(married, *died)) {
            report(
                vec![id, claim_id],
                format!("married ({married}) after death ({died})"),
            );
        }
        if let Some(born) = project.born(id).filter(|born| reversed(*born, married)) {
            report(
                vec![id, claim_id],
                format!("married ({married}) before birth ({born})"),
            );
        }
    }
}

/// Two dates for something that happens once.
fn check_conflicts(project: &Project, id: Id, findings: &mut Vec<Finding>) {
    let mut by_kind: BTreeMap<ClaimKind, Vec<(Id, HistoricalDate)>> = BTreeMap::new();
    for (claim_id, claim) in project.claims_about(id) {
        let counts = claim.kind.is_unique() && claim.certainty != Certainty::Refuted;
        if let Some(date) = claim.date.filter(|_| counts) {
            by_kind
                .entry(claim.kind)
                .or_default()
                .push((claim_id, date));
        }
    }
    for (kind, dates) in by_kind {
        let conflict = dates.iter().enumerate().find_map(|(i, a)| {
            let b = dates[i + 1..].iter().find(|b| !a.1.is_compatible(b.1))?;
            Some((a, b))
        });
        if let Some((a, b)) = conflict {
            findings.push(Finding {
                severity: Severity::Contradiction,
                about: vec![id, a.0, b.0],
                message: format!(
                    "two dates of {}: {} and {}; refute one or explain it in a question",
                    kind.as_str(),
                    a.1,
                    b.1
                ),
            });
        }
    }
}

fn check_parents(project: &Project, child: Id, findings: &mut Vec<Finding>) {
    let parents = project.birth_parents(child);
    for sex in [Sex::Male, Sex::Female] {
        let same: Vec<Id> = parents
            .iter()
            .map(|(parent, _, _)| *parent)
            .filter(|p| project.person(*p).is_some_and(|p| p.sex == sex))
            .collect();
        if same.len() > 1 {
            let role = if sex == Sex::Male {
                "fathers"
            } else {
                "mothers"
            };
            findings.push(Finding {
                severity: Severity::Contradiction,
                message: format!("{} {role}", same.len()),
                about: std::iter::once(child).chain(same).collect(),
            });
        }
    }

    let Some(born) = project.born(child) else {
        return;
    };
    for (parent, claim, _) in parents {
        let mother = project.person(parent).is_some_and(|p| p.sex == Sex::Female);
        let mut report = |severity, message| {
            findings.push(Finding {
                severity,
                about: vec![child, parent, claim],
                message,
            });
        };
        if let Some(parent_born) = project.born(parent) {
            let max = if mother {
                MOTHER_MAX_AGE
            } else {
                FATHER_MAX_AGE
            };
            if let Some(age) = most_years(parent_born, born).filter(|age| *age < PARENT_MIN_AGE) {
                report(
                    Severity::Contradiction,
                    format!("parent was at most {age} years old at the birth"),
                );
            } else if let Some(age) = least_years(parent_born, born).filter(|age| *age > max) {
                report(
                    Severity::Suspicious,
                    format!("parent was at least {age} years old at the birth"),
                );
            }
        }
        if let Some(parent_died) = project.died(parent) {
            // A father may die during the pregnancy; a mother cannot, but at the birth, and be dead when
            // the child is baptised.
            let only_baptised = project.date_of(child, ClaimKind::Birth).is_none();
            let impossible = if mother && only_baptised {
                let month_later = parent_died.latest().map(|(y, m, d)| match m {
                    12 => (y + 1, 1, d),
                    m => (y, m + 1, d),
                });
                born.earliest()
                    .zip(month_later)
                    .is_some_and(|(baptised, limit)| baptised > limit)
            } else {
                most_years(born, parent_died).is_some_and(|y| y < if mother { 0 } else { -1 })
            };
            if impossible {
                report(
                    Severity::Contradiction,
                    format!("born ({born}) after the parent's death ({parent_died})"),
                );
            }
        }
    }
}

/// Certainty that the cited records cannot carry.
/// Entries that two readers read differently.
fn check_readings(project: &Project, findings: &mut Vec<Finding>) {
    for (id, record) in project.records() {
        let differences = record.unsettled();
        if differences.is_empty() {
            continue;
        }
        let shown = differences.iter().take(3).map(ToString::to_string);
        let mut message = format!(
            "two readings differ: {}",
            shown.collect::<Vec<_>>().join("; ")
        );
        if differences.len() > 3 {
            let _ = write!(message, " and {} more", differences.len() - 3);
        }
        findings.push(Finding {
            severity: Severity::Weak,
            about: vec![id],
            message,
        });
    }
}

fn check_support(project: &Project, findings: &mut Vec<Finding>) {
    for (id, claim) in project.claims() {
        if claim.certainty != Certainty::Certain {
            continue;
        }
        let best = claim
            .records
            .iter()
            .filter_map(|r| project.source(project.record(*r)?.source))
            .map(|s| s.quality)
            .max();
        if best.is_some_and(|q| q < Quality::Original) {
            findings.push(Finding {
                severity: Severity::Weak,
                about: vec![claim.person, id],
                message: format!(
                    "{} is `certain` without an original record",
                    claim.kind.as_str()
                ),
            });
        }
    }
}
