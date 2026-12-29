//! The ancestor chart as data: who stands where, in which ink, and which relatives are unfolded.
//!
//! The chart itself shows ancestors only, which keeps it readable at any depth. Everybody else is reached
//! by unfolding: the relatives of a person are listed under their card, and theirs under them, so any
//! branch can be followed in place without the whole family being on the screen at once.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

use pramen_core::{
    HistoricalDate, Id, Kind, Project,
    model::{Certainty, ClaimKind, Parentage, Sex},
};

use crate::{
    edit::Role,
    layout::{Gaps, Layout, Link, MAX_GENERATIONS, Parents, Size, layout},
    model::person_name,
    text,
};

/// Which of the four grandparents somebody descends through. Each line has its own ink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// The person in the centre, their siblings and descendants.
    Root,
    Grandparent(u8),
    Outside,
}

impl Line {
    /// From the position in the pedigree. A parent takes the ink of their own father.
    pub fn of_key(key: &str) -> Self {
        let mut steps = key.bytes();
        match (steps.next(), steps.next()) {
            (None, _) => Self::Root,
            (Some(b'f'), Some(b'm')) => Self::Grandparent(1),
            (Some(b'f'), _) => Self::Grandparent(0),
            (Some(_), Some(b'm')) => Self::Grandparent(3),
            (Some(_), _) => Self::Grandparent(2),
        }
    }

    pub const fn class(self) -> &'static str {
        match self {
            Self::Root => "ink-root",
            Self::Grandparent(0) => "ink-0",
            Self::Grandparent(1) => "ink-1",
            Self::Grandparent(2) => "ink-2",
            Self::Grandparent(_) => "ink-3",
            Self::Outside => "ink-none",
        }
    }
}

/// An ancestor, or the person in the centre.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub id: Id,
    pub name: String,
    /// To the day or in years, as somebody wants to see it; the days are in `lifespan` as well.
    pub dates: String,
    pub lifespan: String,
    pub line: Line,
    /// Whether every link between this person and the centre is certain.
    pub proven: bool,
    pub doubt: Option<Doubt>,
    pub fold: Fold,
    /// Relatives listed under the card.
    pub rows: Vec<Row>,
}

/// Why somebody does not count as well documented, the graver reason first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doubt {
    /// They may not belong to the family at all.
    Line,
    /// No record proves their birth.
    Birth,
}

/// A relative beside the line of ancestors.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: Id,
    /// What they are to the one they are listed under: `sister`, `wife`, `son`.
    pub relation: String,
    pub name: String,
    pub dates: String,
    pub line: Line,
    pub certainty: Certainty,
    pub depth: usize,
    /// Row they belong to; the card itself if there is none.
    pub parent: Option<usize>,
    pub fold: Fold,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Fold {
    /// How many relatives unfolding shows.
    pub inside: usize,
    pub open: bool,
}

/// How the connector to a parent is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Branch {
    pub line: Line,
    pub certainty: Certainty,
    /// Whether the child is proven, however certain this one link may be.
    pub proven: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    pub centre: Id,
    pub layout: Layout,
    /// In the order of `layout.nodes`.
    pub cards: Vec<Card>,
    /// In the order of `layout.links`.
    pub links: Vec<Branch>,
    /// Places of parents nobody has entered yet.
    pub gaps: Vec<Gap>,
}

/// Where a parent would stand.
#[derive(Debug, Clone, PartialEq)]
pub struct Gap {
    pub child: Id,
    pub role: Role,
    pub line: Line,
    /// Edge of the child's card, and the left edge of the place.
    pub from: (f64, f64),
    pub to: (f64, f64),
}

/// Stands for a missing parent in the layout; entities are counted from 1.
const NOBODY: Id = Id::new(Kind::Person, 0);

const GAPS: Gaps = Gaps {
    between: 26.0,
    depth: 60.0,
};
pub const CARD: f64 = 60.0;
/// Lines through the people of one generation are equally long, within these limits. Longer names are cut off.
const NARROWEST: f64 = 172.0;
const WIDEST: f64 = 280.0;
/// Relatives are listed on a tray that comes out from under the card, this far below its edge.
const TRAY_TOP: f64 = 16.0;
const TRAY_END: f64 = 8.0;
const WIDEST_TRAY: f64 = 340.0;
pub const ROW: f64 = 42.0;
const INDENT: f64 = 20.0;
/// The place of a missing parent.
pub const GAP: f64 = 44.0;
/// Room for the button that unfolds the relatives of somebody on a tray.
const FOLD: f64 = 40.0;

/// Top of row `n`, counted from the top of the card.
#[allow(clippy::cast_precision_loss)] // a list on a screen
pub fn row_top(n: usize) -> f64 {
    CARD + TRAY_TOP + n as f64 * ROW
}

/// Left edge of a row, counted from the left edge of the card.
#[allow(clippy::cast_precision_loss)]
pub fn row_left(depth: usize) -> f64 {
    10.0 + depth as f64 * INDENT
}

impl Chart {
    /// Middle left of a person on the chart and their width, wherever they are first shown.
    pub fn find(&self, id: Id) -> Option<(f64, f64, f64)> {
        let mut cards = self.layout.nodes.iter().zip(&self.cards);
        if let Some((node, _)) = cards.clone().find(|(_, card)| card.id == id) {
            return Some((node.x, node.axis, node.width));
        }
        cards.find_map(|(node, card)| {
            let n = card.rows.iter().position(|row| row.id == id)?;
            let left = row_left(card.rows[n].depth);
            Some((
                node.x + left,
                node.y + row_top(n) + ROW / 2.0,
                node.width - left,
            ))
        })
    }
}

/// Whether a record leaves no doubt about when or where somebody was born.
fn birth_proven(project: &Project, id: Id) -> bool {
    project.claims_about(id).iter().any(|(_, claim)| {
        claim.person == id
            && matches!(claim.kind, ClaimKind::Birth | ClaimKind::Baptism)
            && claim.certainty == Certainty::Certain
            && !claim.records.is_empty()
    })
}

/// Close enough to reserve space without asking the browser.
pub fn text_width(s: &str, px: f64) -> f64 {
    s.chars()
        .map(|c| match c {
            'm' | 'w' | 'M' | 'W' | '–' => 0.9,
            'i' | 'í' | 'j' | 'l' | 'ľ' | 't' | 'f' | 'r' | 'ř' | '.' | ' ' | '\u{a0}' | '/' => {
                0.38
            }
            c if c.is_uppercase() => 0.72,
            _ => 0.57,
        })
        .sum::<f64>()
        * px
}

/// Best-supported parent by birth for each side. A parent of unknown sex takes the side that is left.
fn parents(project: &Project, child: Id) -> [Option<(Id, Certainty)>; 2] {
    let mut found = project.birth_parents(child);
    found.sort_by_key(|(id, _, certainty)| (Reverse(*certainty), *id));
    let sex = |id: Id| project.person(id).map_or(Sex::Unknown, |p| p.sex);
    let pick = |wanted: Sex| found.iter().find(|(id, _, _)| sex(*id) == wanted);
    let mut unknown = found.iter().filter(|(id, _, _)| sex(*id) == Sex::Unknown);
    let father = pick(Sex::Male).or_else(|| unknown.next());
    let mother = pick(Sex::Female).or_else(|| unknown.next());
    [father, mother].map(|p| p.map(|(id, _, certainty)| (*id, *certainty)))
}

/// Everybody on the chart by position, with the certainty of the link to their child.
type Pedigree = BTreeMap<String, (Id, Certainty)>;

fn walk(project: &Project, key: String, id: Id, certainty: Certainty, found: &mut Pedigree) {
    if key.len() < MAX_GENERATIONS {
        for (parent, step) in parents(project, id).into_iter().zip(["f", "m"]) {
            if let Some((parent, certainty)) = parent {
                walk(project, format!("{key}{step}"), parent, certainty, found);
            }
        }
    }
    found.insert(key, (id, certainty));
}

/// How much the chart shows of everybody.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Detail {
    /// Room for the parents who are missing.
    pub gaps: bool,
    /// Years instead of days.
    pub years: bool,
}

impl Detail {
    fn dates(self, born: Option<HistoricalDate>, died: Option<HistoricalDate>) -> String {
        if self.years {
            text::years(born, died)
        } else {
            text::lifespan(born, died)
        }
    }
}

/// The chart of `centre`, with the relatives of everybody in `unfolded`.
pub fn chart(
    project: &Project,
    centre: Id,
    unfolded: &BTreeSet<Id>,
    detail: Detail,
) -> Option<Chart> {
    let gaps = detail.gaps;
    project.person(centre)?;
    let mut pedigree = Pedigree::new();
    walk(
        project,
        String::new(),
        centre,
        Certainty::Certain,
        &mut pedigree,
    );
    let proven = |key: &str| (1..=key.len()).all(|n| pedigree[&key[..n]].1 == Certainty::Certain);
    let mut cards: BTreeMap<&str, Card> = pedigree
        .iter()
        .map(|(key, (id, _))| {
            let line = Line::of_key(key);
            let kin = beside_card(project, &pedigree, key);
            let inside = count(&kin);
            let open = inside > 0 && unfolded.contains(id);
            let mut list = Listing {
                project,
                unfolded,
                line,
                detail,
                path: vec![*id],
                rows: Vec::new(),
            };
            if open {
                list.add(kin, 0, None);
            }
            let proven = proven(key);
            let (born, died) = (project.born(*id), project.died(*id));
            let card = Card {
                id: *id,
                name: person_name(project, *id),
                dates: detail.dates(born, died),
                lifespan: text::lifespan(born, died),
                line,
                proven,
                doubt: if proven {
                    (!birth_proven(project, *id)).then_some(Doubt::Birth)
                } else {
                    Some(Doubt::Line)
                },
                fold: Fold { inside, open },
                rows: list.rows,
            };
            (key.as_str(), card)
        })
        .collect();
    let mut widths: BTreeMap<usize, f64> = BTreeMap::new();
    for (key, card) in &cards {
        let width = widths.entry(key.len()).or_insert(NARROWEST);
        *width = width.max(card_width(card)).min(WIDEST);
    }
    let mut layout = layout(
        centre,
        GAPS,
        |id| {
            let missing = (gaps && id != NOBODY).then_some(NOBODY);
            let [father, mother] = parents(project, id).map(|p| p.map(|p| p.0).or(missing));
            Parents { father, mother }
        },
        |key, _| {
            let width = widths.get(&key.len()).copied().unwrap_or(NARROWEST);
            cards.get(key).map_or(
                Size {
                    width,
                    above: GAP / 2.0,
                    below: GAP / 2.0,
                },
                |card| size(card, width),
            )
        },
    );
    let gaps = take_gaps(&mut layout, &pedigree);
    let links: Vec<_> = layout
        .links
        .iter()
        .map(|l| Branch {
            line: Line::of_key(&l.parent),
            certainty: pedigree[&l.parent].1,
            proven: proven(&l.parent[..l.parent.len() - 1]),
        })
        .collect();
    let cards: Vec<Card> = layout
        .nodes
        .iter()
        .filter_map(|n| cards.remove(n.key.as_str()))
        .collect();
    Some(Chart {
        centre,
        layout,
        cards,
        links,
        gaps,
    })
}

/// Moves the places of missing parents out of the layout, which keeps only people.
fn take_gaps(layout: &mut Layout, pedigree: &Pedigree) -> Vec<Gap> {
    let missing = |link: &mut Link| !pedigree.contains_key(&link.parent);
    let gaps = layout.links.extract_if(.., missing).map(|link| {
        let (child, side) = link.parent.split_at(link.parent.len() - 1);
        Gap {
            child: pedigree[child].0,
            role: if side == "f" {
                Role::Father
            } else {
                Role::Mother
            },
            line: Line::of_key(&link.parent),
            from: link.from,
            to: link.to,
        }
    });
    let gaps = gaps.collect();
    layout.nodes.retain(|node| pedigree.contains_key(&node.key));
    gaps
}

/// Face, name and dates with the space around them.
fn card_width(card: &Card) -> f64 {
    text_width(&card.name, 18.0).max(text_width(&card.dates, 13.0)) + 72.0
}

/// Room for a card of the given width and the tray under it. The tray widens the card, if it has to.
fn size(card: &Card, width: f64) -> Size {
    let rows = card.rows.iter().map(|r| {
        let below = format!("{}, {}", r.relation, r.dates);
        let fold = if r.fold.inside > 0 { FOLD } else { 0.0 };
        let words = text_width(&r.name, 15.0).max(text_width(&below, 12.0));
        row_left(r.depth) + words + fold + 56.0
    });
    let tray = if card.rows.is_empty() {
        0.0
    } else {
        row_top(card.rows.len()) + TRAY_END - CARD
    };
    Size {
        width: width.max(rows.fold(0.0, f64::max).min(WIDEST_TRAY)),
        above: CARD / 2.0,
        below: CARD / 2.0 + tray,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Sibling,
    Partner,
    Child(Parentage),
}

struct Kin {
    id: Id,
    relation: Relation,
    certainty: Certainty,
    /// Of a partner: the children they have together.
    children: Vec<Kin>,
}

fn count(kin: &[Kin]) -> usize {
    kin.iter().map(|k| 1 + k.children.len()).sum()
}

/// Relatives of an ancestor who are not on the chart themselves.
///
/// Nobody is listed twice: children of both parents on the chart are the siblings of their child there and
/// belong to that card. A parent lists only the partners and children they had besides.
fn beside_card(project: &Project, pedigree: &Pedigree, key: &str) -> Vec<Kin> {
    let at = |key: &str| pedigree.get(key).map(|p| p.0);
    let id = pedigree[key].0;
    let own_parents: Vec<Id> = ["f", "m"]
        .into_iter()
        .filter_map(|step| at(&format!("{key}{step}")))
        .collect();
    let mut siblings: Vec<(Id, Certainty)> = Vec::new();
    for parent in &own_parents {
        for (child, claim, certainty) in project.children(*parent) {
            let elsewhere = || {
                let others = project.birth_parents(child);
                others.iter().any(|(p, _, _)| !own_parents.contains(p))
            };
            if child != id
                && by_birth(project, claim)
                && !siblings.iter().any(|(s, _)| *s == child)
                && !elsewhere()
            {
                siblings.push((child, certainty));
            }
        }
    }
    siblings.sort_by_key(|(id, _)| project.born(*id).map(HistoricalDate::sort_key));
    let mut kin: Vec<Kin> = siblings
        .into_iter()
        .map(|(id, certainty)| Kin {
            id,
            relation: Relation::Sibling,
            certainty,
            children: Vec::new(),
        })
        .collect();
    let on_chart = key.char_indices().next_back().map(|(cut, step)| {
        let other = if step == 'f' { "m" } else { "f" };
        at(&format!("{}{other}", &key[..cut]))
    });
    kin.extend(family(project, id, on_chart.flatten(), on_chart.is_some()));
    kin
}

fn by_birth(project: &Project, claim: Id) -> bool {
    project.claim(claim).is_some_and(|c| c.parentage.is_birth())
}

/// Partners and children of somebody, without `shown` and the children with them, who are on the screen
/// already. `on_chart` also leaves out children whose other parent nobody knows: they are listed as
/// siblings of the child that is on the chart.
fn family(project: &Project, id: Id, shown: Option<Id>, on_chart: bool) -> Vec<Kin> {
    let mut partners: Vec<Kin> = project
        .partners(id)
        .into_iter()
        .filter(|partner| Some(*partner) != shown)
        .map(|partner| Kin {
            id: partner,
            relation: Relation::Partner,
            certainty: Certainty::Certain,
            children: Vec::new(),
        })
        .collect();
    let mut alone = Vec::new();
    for (child, claim, certainty) in project.children(id) {
        let parentage = project
            .claim(claim)
            .map_or(Parentage::Birth, |c| c.parentage);
        let kin = Kin {
            id: child,
            relation: Relation::Child(parentage),
            certainty,
            children: Vec::new(),
        };
        if !parentage.is_birth() {
            alone.push(kin);
            continue;
        }
        let others: Vec<Id> = project
            .birth_parents(child)
            .into_iter()
            .map(|(parent, _, _)| parent)
            .filter(|parent| *parent != id)
            .collect();
        if shown.is_some_and(|shown| others.contains(&shown)) || (on_chart && others.is_empty()) {
            continue;
        }
        match partners.iter_mut().find(|p| others.contains(&p.id)) {
            Some(partner) => partner.children.push(kin),
            None => alone.push(kin),
        }
    }
    partners.extend(alone);
    partners
}

struct Listing<'a> {
    project: &'a Project,
    unfolded: &'a BTreeSet<Id>,
    line: Line,
    detail: Detail,
    /// Whose relatives are being listed, so that cousins who married do not lead in circles.
    path: Vec<Id>,
    rows: Vec<Row>,
}

impl Listing<'_> {
    fn add(&mut self, kin: Vec<Kin>, depth: usize, parent: Option<usize>) {
        let owner = *self.path.last().expect("starts with the card");
        for k in kin {
            let partner = k.relation == Relation::Partner;
            let more = if self.path.contains(&k.id) {
                Vec::new()
            } else {
                family(self.project, k.id, partner.then_some(owner), false)
            };
            let inside = count(&more);
            let open = inside > 0 && self.unfolded.contains(&k.id);
            let sex = self.project.person(k.id).map_or(Sex::Unknown, |p| p.sex);
            let index = self.rows.len();
            self.rows.push(Row {
                id: k.id,
                relation: text::relative(k.relation, sex).to_owned(),
                name: person_name(self.project, k.id),
                dates: self
                    .detail
                    .dates(self.project.born(k.id), self.project.died(k.id)),
                line: if partner { Line::Outside } else { self.line },
                certainty: k.certainty,
                depth,
                parent,
                fold: Fold { inside, open },
            });
            self.add(k.children, depth + 1, Some(index));
            if open {
                self.path.push(k.id);
                self.add(more, depth + 1, Some(index));
                self.path.pop();
            }
        }
    }
}

/// Ink of everybody who is or could be on the chart, so that people look the same everywhere.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lines {
    centre: Option<Id>,
    inks: BTreeMap<Id, Line>,
}

impl Lines {
    pub fn new(chart: Option<&Chart>) -> Self {
        let mut inks = BTreeMap::new();
        for card in chart.iter().flat_map(|c| &c.cards) {
            inks.entry(card.id).or_insert(card.line);
        }
        Self {
            centre: chart.map(|c| c.centre),
            inks,
        }
    }

    pub fn is_ancestor(&self, id: Id) -> bool {
        self.inks.contains_key(&id)
    }

    /// Relatives beside the chart take the ink of the nearest ancestors who are on it.
    pub fn of(&self, project: &Project, id: Id) -> Line {
        if let Some(line) = self.inks.get(&id) {
            return *line;
        }
        let above = project.ancestors(id);
        let mut nearest: Vec<(u32, Id)> = above
            .into_iter()
            .filter(|(id, _)| self.inks.contains_key(id))
            .map(|(id, generation)| (generation, id))
            .collect();
        nearest.sort_unstable();
        let Some((generation, first)) = nearest.first().copied() else {
            return Line::Outside;
        };
        let couple: Vec<Id> = nearest
            .iter()
            .take_while(|(g, _)| *g == generation)
            .map(|(_, id)| *id)
            .collect();
        let of_centre = self.centre.is_some_and(|centre| {
            let parents = project.birth_parents(centre);
            parents.len() > 1 && parents.iter().all(|(p, _, _)| couple.contains(p))
        });
        if of_centre {
            return Line::Root;
        }
        // Both parents on the chart mean their child there: the ink of the father's father.
        couple
            .iter()
            .filter_map(|id| match self.inks[id] {
                Line::Grandparent(n) => Some(n),
                _ => None,
            })
            .min()
            .map_or(self.inks[&first], Line::Grandparent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{id, project};

    fn unfold(ids: &[&str]) -> BTreeSet<Id> {
        ids.iter().map(|s| id(s)).collect()
    }

    fn chart(project: &Project, centre: Id, unfolded: &BTreeSet<Id>) -> Chart {
        super::chart(project, centre, unfolded, Detail::default()).unwrap()
    }

    /// `relation name` with two spaces for each level.
    fn rows(chart: &Chart, card: &str) -> Vec<String> {
        let card = chart.cards.iter().find(|c| c.id == id(card)).unwrap();
        card.rows
            .iter()
            .map(|r| format!("{}{} {}", "  ".repeat(r.depth), r.relation, r.name))
            .collect()
    }

    #[test]
    fn knows_lines_and_doubt() {
        let chart = chart(&project(), id("P1"), &BTreeSet::new());
        let card = |s: &str| chart.cards.iter().find(|c| c.id == id(s)).unwrap();
        assert_eq!(card("P1").line, Line::Root);
        assert_eq!(card("P2").line, Line::Grandparent(0));
        assert_eq!(card("P4").line, Line::Grandparent(2));
        assert!(card("P3").proven && !card("P4").proven);
        assert_eq!(card("P4").doubt, Some(Doubt::Line));
        assert!(
            chart
                .links
                .iter()
                .any(|l| l.certainty != Certainty::Certain)
        );
    }

    #[test]
    fn unfolding_lists_everybody_once_and_where_they_belong() {
        let project = project();
        let chart = chart(&project, id("P1"), &unfold(&["P1", "P2", "P5"]));
        // The full sister is with Jan; the half-brother with the father, under his other wife.
        assert_eq!(
            rows(&chart, "P1"),
            [
                "sister Anna Nováková",
                "  husband Josef Malý",
                "    son Karel Malý",
                "wife Marie Bílá",
                "adopted son Tomáš Bílý",
            ]
        );
        assert_eq!(
            rows(&chart, "P2"),
            ["wife Dorota Černá", "  son Matěj Novák"]
        );
        // Closed ones say how much there is.
        let closed = super::chart(&project, id("P1"), &BTreeSet::new(), Detail::default()).unwrap();
        let jan = closed.cards.iter().find(|c| c.id == id("P1")).unwrap();
        assert_eq!((jan.fold.inside, jan.rows.len()), (3, 0));
    }

    #[test]
    fn unfolded_cards_overlap_nobody() {
        let chart = chart(&project(), id("P1"), &unfold(&["P1", "P2", "P3", "P5"]));
        let nodes = &chart.layout.nodes;
        for (i, a) in nodes.iter().enumerate() {
            for b in &nodes[i + 1..] {
                let apart =
                    a.generation != b.generation || a.y + a.height <= b.y || b.y + b.height <= a.y;
                assert!(apart, "{} {}", a.key, b.key);
            }
        }
    }

    #[test]
    fn relatives_take_the_ink_of_their_branch() {
        let project = project();
        let lines = Lines::new(Some(&chart(&project, id("P1"), &BTreeSet::new())));
        assert_eq!(lines.of(&project, id("P5")), Line::Root);
        assert_eq!(lines.of(&project, id("P9")), Line::Root);
        assert_eq!(lines.of(&project, id("P7")), Line::Grandparent(0));
        assert_eq!(lines.of(&project, id("P6")), Line::Outside);
    }

    #[test]
    fn missing_parents_have_a_place_but_are_nobody() {
        let project = project();
        let closed = chart(&project, id("P1"), &BTreeSet::new());
        let chart = super::chart(
            &project,
            id("P1"),
            &BTreeSet::new(),
            Detail {
                gaps: true,
                years: false,
            },
        )
        .unwrap();
        assert_eq!(chart.cards.len(), closed.cards.len());
        assert_eq!(chart.layout.nodes.len(), chart.cards.len());
        assert_eq!(chart.links.len(), chart.layout.links.len());
        let gaps: Vec<_> = chart.gaps.iter().map(|g| (g.child, g.role)).collect();
        for gap in [
            (id("P3"), Role::Mother),
            (id("P2"), Role::Father),
            (id("P4"), Role::Mother),
        ] {
            assert!(gaps.contains(&gap), "{gaps:?}");
        }
        assert!(!gaps.contains(&(id("P3"), Role::Father)));
    }

    #[test]
    fn anybody_can_be_the_centre() {
        let chart = chart(&project(), id("P9"), &BTreeSet::new());
        assert_eq!(chart.cards.len(), 6);
    }
}
