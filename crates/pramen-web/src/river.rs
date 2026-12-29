//! The family as a river, for paper and for sharing: every ancestor adds to the stream of their child, and the
//! lines of the grandparents run side by side into the one person all of them lead to.
//!
//! Only computes what is drawn and written where.

use std::collections::BTreeMap;
use std::fmt::Write;

use pramen_core::Id;

use crate::chart::{Card, Chart, Line, text_width};

/// Sides of a sheet of the A series, upright.
const SHEET: f64 = std::f64::consts::SQRT_2;
const MARGIN: f64 = 64.0;
const HEAD: f64 = 118.0;
const FOOT: f64 = 40.0;
/// From one ancestor of the oldest generation to the next.
const PITCH: f64 = 47.0;
const WIDEST_PITCH: f64 = 108.0;
/// Between two generations, where streams join.
const JOIN: f64 = 92.0;
/// How far a stream reaches into the next one, so that no seam shows between them.
const LAP: f64 = 3.0;
/// How far a spring takes to become a stream.
const SPRING: f64 = 54.0;
const DATES: f64 = 11.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Paper {
    #[default]
    Day,
    Night,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colour(u8, u8, u8);

impl Colour {
    /// This colour with `part` of the other in it, in percent.
    fn with(self, other: Self, part: u16) -> Self {
        let mix = |a: u8, b: u8| {
            let sum = u16::from(a) * (100 - part) + u16::from(b) * part;
            u8::try_from(sum / 100).unwrap_or(u8::MAX)
        };
        Self(
            mix(self.0, other.0),
            mix(self.1, other.1),
            mix(self.2, other.2),
        )
    }
}

impl std::fmt::Display for Colour {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

impl Paper {
    pub const fn ground(self) -> Colour {
        match self {
            Self::Day => Colour(0xf6, 0xf4, 0xef),
            Self::Night => Colour(0x13, 0x1b, 0x24),
        }
    }

    const fn ink(self) -> Colour {
        match self {
            Self::Day => Colour(0x1e, 0x1c, 0x19),
            Self::Night => Colour(0xf1, 0xed, 0xe4),
        }
    }

    const fn soft(self) -> Colour {
        match self {
            Self::Day => Colour(0x67, 0x62, 0x5a),
            Self::Night => Colour(0xa9, 0xb0, 0xb6),
        }
    }

    fn water(self, line: Line, proven: bool) -> Colour {
        let full = match (self, line) {
            (Self::Day, Line::Grandparent(0)) => Colour(0x2a, 0x5f, 0x8f),
            (Self::Day, Line::Grandparent(1)) => Colour(0xa8, 0x62, 0x0f),
            (Self::Day, Line::Grandparent(2)) => Colour(0x8c, 0x3a, 0x68),
            (Self::Day, Line::Grandparent(_)) => Colour(0x4c, 0x77, 0x34),
            (Self::Day, _) => Colour(0x3a, 0x35, 0x2e),
            (Self::Night, Line::Grandparent(0)) => Colour(0x5a, 0x9b, 0xd4),
            (Self::Night, Line::Grandparent(1)) => Colour(0xe0, 0xa0, 0x4c),
            (Self::Night, Line::Grandparent(2)) => Colour(0xd0, 0x74, 0xa8),
            (Self::Night, Line::Grandparent(_)) => Colour(0x8a, 0xb9, 0x6b),
            (Self::Night, _) => Colour(0xc9, 0xc2, 0xb4),
        };
        if proven {
            full
        } else {
            full.with(self.ground(), 58)
        }
    }
}

/// What stands on the poster besides the family.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Words {
    pub title: String,
    pub subtitle: String,
    /// What pale water means; written only where there is some.
    pub pale: String,
    pub wide: String,
}

/// Something written on the poster.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub x: f64,
    /// Of the line it stands on.
    pub y: f64,
    pub size: f64,
    /// Names and the title; everything else is in the plain letters.
    pub serif: bool,
    pub colour: String,
    pub words: String,
}

impl Text {
    pub const SERIF: &str = "Literata, Georgia, serif";
    pub const PLAIN: &str = "'Source Sans 3', 'Segoe UI', sans-serif";
    /// Of the ground around the letters, which keeps them apart from the water.
    pub const HALO: f64 = 4.0;
}

/// One person on their stream.
#[derive(Debug, Clone, PartialEq)]
struct Place {
    card: Card,
    /// Whether something else stands where the name would.
    nameless: bool,
    generation: usize,
    /// How many known people the stream carries, with this one.
    people: u32,
    x: f64,
    y: f64,
    /// Waters side by side from the top, with the part each has in the whole.
    bands: Vec<(Line, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct River {
    pub width: f64,
    pub height: f64,
    /// By position in the pedigree, as in the chart.
    places: BTreeMap<String, Place>,
    /// Width of the names of each generation.
    columns: Vec<f64>,
    join: f64,
    /// Width of the stream for each person it carries.
    unit: f64,
}

/// Size of the names, larger towards the one person at the end.
const fn letters(generation: usize) -> f64 {
    match generation {
        0 => 32.0,
        1 => 21.0,
        2 => 17.0,
        _ => 15.0,
    }
}

const fn dates(generation: usize) -> f64 {
    match generation {
        0 => 17.0,
        1 => 13.5,
        2 => 12.0,
        _ => DATES,
    }
}

const fn face(generation: usize) -> f64 {
    match generation {
        0 => 54.0,
        1 => 31.0,
        2 => 23.0,
        _ => 17.0,
    }
}

/// Room for a face and the space after it.
fn beside(generation: usize) -> f64 {
    2.0 * face(generation) + 10.0
}

impl River {
    /// The ancestors on the chart, at most `depth` generations back. `faces` says who has a portrait, and
    /// `nameless` is written for somebody whose name is not told.
    pub fn new(chart: &Chart, depth: usize, faces: &BTreeMap<Id, String>, nameless: &str) -> Self {
        let mut places = BTreeMap::new();
        for (node, card) in chart.layout.nodes.iter().zip(&chart.cards) {
            if node.generation <= depth {
                let mut card = card.clone();
                let is_nameless = card.name.is_empty();
                if is_nameless {
                    nameless.clone_into(&mut card.name);
                }
                let place = Place {
                    card,
                    nameless: is_nameless,
                    generation: node.generation,
                    people: 1,
                    x: 0.0,
                    y: 0.0,
                    bands: Vec::new(),
                };
                places.insert(node.key.clone(), place);
            }
        }
        let mut rows = 0.0;
        flow(&mut places, "", &mut rows);

        let mut columns = Vec::new();
        for place in places.values() {
            let g = place.generation;
            if columns.len() <= g {
                columns.resize(g + 1, 0.0_f64);
            }
            let words = text_width(&place.card.name, letters(g))
                .max(text_width(&place.card.dates, dates(g)));
            let face = if faces.contains_key(&place.card.id) {
                beside(g)
            } else {
                0.0
            };
            columns[g] = columns[g].max(words + face + 14.0);
        }

        let joins: f64 = columns.iter().skip(1).map(|_| 1.0).sum();
        let names: f64 = columns.iter().sum();
        let least = 2.0 * MARGIN + names + joins * JOIN;
        let river = |pitch: f64| rows * pitch;
        let frame = 2.0 * MARGIN + HEAD + FOOT;
        // The sheet is as wide as the names need, or as wide as goes with the height the rows need.
        let height = (least / SHEET).max(frame + river(PITCH));
        let width = height * SHEET;
        let pitch = ((height - frame) / rows).min(WIDEST_PITCH);
        let spare = width - least;
        // Room that is left makes the joins longer, and goes to the names where there is hardly any join.
        let longer = if joins > 0.0 { spare / joins } else { 0.0 };
        let join = JOIN + longer.min(2.0 * JOIN);
        let left = (width - 2.0 * MARGIN - names - joins * join).max(0.0);
        for column in &mut columns {
            *column *= 1.0 + left / names;
        }

        let top = MARGIN + HEAD + ((height - frame) - river(pitch)) / 2.0;
        let mut starts = Vec::new();
        let mut x = width - MARGIN;
        for column in &columns {
            x -= column;
            starts.push(x);
            x -= join;
        }
        for place in places.values_mut() {
            place.x = starts[place.generation];
            place.y = top + (place.y + 0.5) * pitch;
        }
        let all = places.get("").map_or(1, |root| root.people);
        let unit = (height * 0.15 / f64::from(all)).clamp(1.5, 9.0);
        Self {
            width,
            height,
            places,
            columns,
            join,
            unit,
        }
    }

    pub fn people(&self) -> usize {
        self.places.len()
    }

    pub fn generations(&self) -> usize {
        self.columns.len()
    }

    /// The smallest sheet, as the 3 of A3, on which the dates can still be read at arm's length.
    pub fn sheet(&self) -> u32 {
        let long = [(4, 297.0), (3, 420.0), (2, 594.0), (1, 841.0)];
        let readable = |side: f64| DATES / self.width * side >= 2.0;
        long.into_iter()
            .find(|(_, side)| readable(*side))
            .map_or(0, |(name, _)| name)
    }

    fn half(&self, place: &Place) -> f64 {
        f64::from(place.people) * self.unit / 2.0
    }

    /// The whole poster. `faces` are the addresses of portraits.
    pub fn svg(&self, paper: Paper, words: &Words, faces: &BTreeMap<Id, String>) -> String {
        let mut svg = self.drawing(paper, faces);
        svg.truncate(svg.len() - "</svg>".len());
        for text in self.texts(paper, words, faces) {
            let _ = write!(
                svg,
                r#"<text class="{}" x="{:.1}" y="{:.1}" font-size="{}" fill="{}">{}</text>"#,
                if text.serif { "n" } else { "d" },
                text.x,
                text.y,
                text.size,
                text.colour,
                escaped(&text.words),
            );
        }
        svg + "</svg>"
    }

    /// The poster without anything written on it.
    pub fn drawing(&self, paper: Paper, faces: &BTreeMap<Id, String>) -> String {
        let (w, h) = (self.width, self.height);
        let ground = paper.ground();
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" class="river" viewBox="0 0 {w:.2} {h:.2}"><style>.river *{{stroke:none}}.river .n{{font-family:{};font-weight:600}}.river .d{{font-family:{}}}.river text{{paint-order:stroke;stroke:{ground};stroke-width:{}px;stroke-linejoin:round}}</style><rect x="-9" y="-9" width="{:.0}" height="{:.0}" fill="{ground}"/>"#,
            Text::SERIF,
            Text::PLAIN,
            Text::HALO,
            w + 18.0,
            h + 18.0,
        );
        self.waters(&mut svg, paper);
        for (key, place) in &self.places {
            self.spring(&mut svg, paper, faces, (key, place));
        }
        svg + "</svg>"
    }

    /// Everything that is written on the poster.
    pub fn texts(&self, paper: Paper, words: &Words, faces: &BTreeMap<Id, String>) -> Vec<Text> {
        let (ink, soft) = (paper.ink().to_string(), paper.soft().to_string());
        let text = |x, y, size, serif, words: &str| Text {
            x,
            y,
            size,
            serif,
            colour: if serif { ink.clone() } else { soft.clone() },
            words: words.to_owned(),
        };
        let mut legend = words.wide.clone();
        if self.places.values().any(|place| !place.card.proven) {
            legend = format!("{legend} {}", words.pale);
        }
        let mut texts = vec![
            text(MARGIN, MARGIN + 34.0, 44.0, true, &words.title),
            text(MARGIN, MARGIN + 66.0, 18.0, false, &words.subtitle),
            text(MARGIN, self.height - MARGIN + 8.0, 12.0, false, &legend),
        ];
        for place in self.places.values() {
            let g = place.generation;
            let half = self.half(place);
            let face = faces
                .get(&place.card.id)
                .map(|_| 2.0 * self.radius(place) + 10.0);
            let x = place.x + face.unwrap_or_default();
            let above = place.y - half - letters(g) * 0.42;
            let mut name = text(x, above, letters(g), true, &place.card.name);
            if place.nameless {
                name.colour.clone_from(&soft);
            }
            texts.push(name);
            let below = place.y + half + dates(g) * 1.2;
            texts.push(text(x, below, dates(g), false, &place.card.dates));
        }
        texts.retain(|text| !text.words.is_empty());
        texts
    }

    /// Of the portrait: a little larger than the stream is wide.
    fn radius(&self, place: &Place) -> f64 {
        let usual = face(place.generation);
        usual.max((self.half(place) + 5.0).min(usual * 1.5))
    }

    /// Every stream from where its person begins to where the one of their child does.
    fn waters(&self, svg: &mut String, paper: Paper) {
        // The uncertain ones first, so that they pass under the others.
        let mut order: Vec<(&String, &Place)> = self.places.iter().collect();
        order.sort_by_key(|(key, place)| (place.card.proven, key.len()));
        for (key, place) in order {
            let child = key
                .len()
                .checked_sub(1)
                .and_then(|end| self.places.get(&key[..end]));
            let half = self.half(place);
            let level = place.x + self.columns[place.generation];
            let slot = child.map(|child| (child, self.slot(key, child)));
            let source = !["f", "m"]
                .iter()
                .any(|step| self.places.contains_key(&format!("{key}{step}")));
            let mut from = 0.0;
            for (line, part) in &place.bands {
                let to = from + part;
                let at = |part: f64| place.y - half + 2.0 * half * part;
                let (top, bottom) = (at(from), at(to));
                let mut path = if source {
                    let (x, y) = (place.x, place.y);
                    let middle = x + SPRING / 2.0;
                    let end = x + SPRING;
                    format!(
                        "M{end:.1} {bottom:.2}C{middle:.1} {bottom:.2} {middle:.1} {y:.2} {x:.1} {y:.2}C{middle:.1} {y:.2} {middle:.1} {top:.2} {end:.1} {top:.2}"
                    )
                } else {
                    format!("M{:.1} {bottom:.2}V{top:.2}", place.x)
                };
                let water = paper.water(*line, place.card.proven);
                let mut fill = water.to_string();
                if let Some((child, (first, last))) = &slot {
                    let into = |part: f64| first + (last - first) * part;
                    let (above, below) = (into(from), into(to));
                    let (x, middle) = (child.x, f64::midpoint(level, child.x));
                    let _ = write!(
                        path,
                        "H{level:.1}C{middle:.1} {top:.2} {middle:.1} {above:.2} {x:.1} {above:.2}h{LAP}V{below:.2}h-{LAP}C{middle:.1} {below:.2} {middle:.1} {bottom:.2} {level:.1} {bottom:.2}Z"
                    );
                    if child.card.proven != place.card.proven {
                        // Pale water takes on the colour only where it joins what is certain.
                        let id = format!("w{key}{}", line.class());
                        let _ = write!(
                            svg,
                            r#"<linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{middle:.1}" x2="{x:.1}" y1="0" y2="0"><stop stop-color="{water}"/><stop offset="1" stop-color="{}"/></linearGradient>"#,
                            paper.water(*line, child.card.proven),
                        );
                        fill = format!("url(#{id})");
                    }
                } else {
                    // The one all of it leads to goes on, off the sheet.
                    let _ = write!(path, "H{:.1}V{bottom:.2}Z", self.width + 1.0);
                }
                let _ = write!(svg, r#"<path d="{path}" fill="{fill}"/>"#);
                from = to;
            }
        }
    }

    /// Where the stream of a parent enters that of `child`: the father's above, the mother's below. What the
    /// child adds is spread over both.
    fn slot(&self, key: &str, child: &Place) -> (f64, f64) {
        let half = self.half(child);
        let (top, bottom) = (child.y - half, child.y + half);
        let end = key.len() - 1;
        let people = |step: &str| {
            let parent = self.places.get(&format!("{}{step}", &key[..end]));
            parent.map_or(0.0, |p| f64::from(p.people))
        };
        let (father, mother) = (people("f"), people("m"));
        let border = top + (bottom - top) * father / (father + mother);
        if key.ends_with('f') {
            (top, border)
        } else {
            (border, bottom)
        }
    }

    /// What stands at the beginning of a stream: a portrait, or a dot where it springs.
    fn spring(
        &self,
        svg: &mut String,
        paper: Paper,
        faces: &BTreeMap<Id, String>,
        (key, place): (&str, &Place),
    ) {
        let (x, y) = (place.x, place.y);
        let water = place.bands.first().map_or(Line::Root, |b| b.0);
        let water = paper.water(water, place.card.proven);
        if let Some(address) = faces.get(&place.card.id) {
            let r = self.radius(place);
            let middle = x + r;
            let _ = write!(
                svg,
                r#"<clipPath id="c{key}"><circle cx="{middle:.1}" cy="{y:.1}" r="{r:.1}"/></clipPath><circle cx="{middle:.1}" cy="{y:.1}" r="{:.1}" fill="{water}"/><circle cx="{middle:.1}" cy="{y:.1}" r="{:.1}" fill="{}"/><image href="{}" x="{x:.1}" y="{:.1}" width="{:.1}" height="{:.1}" preserveAspectRatio="xMidYMid slice" clip-path="url(#c{key})"/>"#,
                r + 4.0,
                r + 2.0,
                paper.ground(),
                escaped(address),
                y - r,
                2.0 * r,
                2.0 * r,
            );
        } else if place.people == 1 {
            // Where more is known, the streams that come in say it.
            let _ = write!(
                svg,
                r#"<circle cx="{x:.1}" cy="{y:.1}" r="3.4" fill="{water}"/>"#
            );
        }
    }
}

/// Gives everybody above `key` a row and their waters, the father's side first.
fn flow(places: &mut BTreeMap<String, Place>, key: &str, rows: &mut f64) {
    let parents: Vec<String> = ["f", "m"]
        .iter()
        .map(|step| format!("{key}{step}"))
        .filter(|parent| places.contains_key(parent))
        .collect();
    for parent in &parents {
        flow(places, parent, rows);
    }
    let above: Vec<&Place> = parents.iter().map(|parent| &places[parent]).collect();
    let carried: u32 = above.iter().map(|p| p.people).sum();
    let mut bands: Vec<(Line, f64)> = Vec::new();
    for parent in &above {
        let share = f64::from(parent.people) / f64::from(carried);
        for (line, part) in &parent.bands {
            match bands.last_mut() {
                Some((last, sum)) if last == line => *sum += part * share,
                _ => bands.push((*line, part * share)),
            }
        }
    }
    let y = match above[..] {
        [] => {
            *rows += 1.0;
            *rows - 1.0
        }
        [one] => one.y,
        [first, .., last] => f64::midpoint(first.y, last.y),
    };
    if let Some(place) = places.get_mut(key) {
        if bands.is_empty() {
            bands.push((place.card.line, 1.0));
        }
        place.people = carried + 1;
        place.bands = bands;
        place.y = y;
    }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{
        chart::{Detail, chart},
        fixture,
    };

    fn river(depth: usize) -> River {
        let chart = chart(
            &fixture::project(),
            fixture::id("P1"),
            &BTreeSet::new(),
            Detail::default(),
        );
        River::new(&chart.unwrap(), depth, &BTreeMap::new(), "Private")
    }

    #[test]
    fn a_stream_carries_everybody_above_it() {
        let river = river(9);
        let people = |key: &str| river.places[key].people;
        assert_eq!(
            [people(""), people("f"), people("m"), people("mf")],
            [4, 1, 2, 1]
        );
        let whole: f64 = river.places[""].bands.iter().map(|b| b.1).sum();
        assert!((whole - 1.0).abs() < 1e-9);
        let (_, border) = river.slot("f", &river.places[""]);
        assert!((river.slot("m", &river.places[""]).0 - border).abs() < 1e-9);
        assert_eq!((river.people(), river.generations()), (4, 3));
    }

    #[test]
    fn fits_a_sheet_and_goes_back_as_far_as_asked() {
        let river = river(1);
        assert_eq!(river.people(), 3);
        assert!((river.width / river.height - SHEET).abs() < 1e-9);
        for place in river.places.values() {
            assert!(place.x >= MARGIN - 0.1 && place.y > HEAD && place.y < river.height);
        }
    }

    #[test]
    fn what_is_written_cannot_break_out_of_the_drawing() {
        let mut river = river(9);
        river.places.get_mut("f").unwrap().card.name = "<script>\"&".to_owned();
        let words = Words {
            title: "A <b> & \"c\"".to_owned(),
            pale: "Pale".to_owned(),
            ..Words::default()
        };
        let svg = river.svg(Paper::Day, &words, &BTreeMap::new());
        assert!(!svg.contains("<script") && !svg.contains("<b>"));
        // The grandfather is only possible.
        assert!(svg.contains("Pale") && svg.contains("linearGradient"));
    }
}
