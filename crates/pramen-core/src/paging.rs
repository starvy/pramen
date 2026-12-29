//! From a page number in an index to the scan that shows it.
//!
//! Indexes cite "fol. 214"; archives serve "scan 300". The offset differs between volumes and even within
//! one, because covers, blank leaves and separately numbered sections shift it. Each page that somebody
//! has actually seen becomes an [`Anchor`], and [`locate`] reads the rest off the nearest ones.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// A page as the volume numbers it: `393` for a page, `214r` or `214v` for one side of a leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageLabel {
    Page(u32),
    Recto(u32),
    Verso(u32),
}

impl PageLabel {
    /// Position counted in sides of paper.
    fn side(self) -> f64 {
        match self {
            Self::Page(n) => f64::from(n),
            Self::Recto(n) => f64::from(n) * 2.0,
            Self::Verso(n) => f64::from(n) * 2.0 + 1.0,
        }
    }

    const fn is_folio(self) -> bool {
        matches!(self, Self::Recto(_) | Self::Verso(_))
    }
}

impl fmt::Display for PageLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Page(n) => write!(f, "{n}"),
            Self::Recto(n) => write!(f, "{n}r"),
            Self::Verso(n) => write!(f, "{n}v"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a page; use 393 for a page, 214r or 214v for a side of a leaf (folio)")]
pub struct PageError(String);

impl FromStr for PageLabel {
    type Err = PageError;

    fn from_str(s: &str) -> Result<Self, PageError> {
        let s = s.trim();
        let (digits, make): (&str, fn(u32) -> Self) = if let Some(d) = s.strip_suffix('r') {
            (d, Self::Recto)
        } else if let Some(d) = s.strip_suffix('v') {
            (d, Self::Verso)
        } else {
            (s, Self::Page)
        };
        digits
            .parse()
            .map(make)
            .map_err(|_| PageError(s.to_owned()))
    }
}

impl Serialize for PageLabel {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for PageLabel {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(de::Error::custom)
    }
}

/// "This page is on this scan", as seen by somebody who opened it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub page: PageLabel,
    pub scan: u32,
    /// Part of the volume with its own page numbers, such as `marriages`. Empty if there is only one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub section: String,
}

/// Something other than a page number that was seen on a scan: the letter `W` of an index, `1772-06` in a
/// register without page numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub label: String,
    pub scan: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub section: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Location {
    pub scan: u32,
    /// How many scans the page may be away in either direction. Zero means it was seen there.
    pub margin: u32,
}

/// Scans usually show an open book, so one scan holds two sides of paper.
const SCANS_PER_SIDE: f64 = 0.5;
/// Beyond the known pages the result may be off by one more scan for this many sides of paper.
const UNSURE: f64 = 40.0;

/// Finds the scan of `page`, or `None` if the section has no comparable anchor yet.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // rounded and clamped to 1.. first
pub fn locate(anchors: &[Anchor], section: &str, page: PageLabel) -> Option<Location> {
    let mut known: Vec<(f64, u32)> = anchors
        .iter()
        .filter(|a| a.section == section && a.page.is_folio() == page.is_folio())
        .map(|a| (a.page.side(), a.scan))
        .collect();
    known.sort_by(|a, b| a.0.total_cmp(&b.0));

    let side = page.side();
    let seen = known
        .iter()
        .filter(|(s, _)| (s - side).abs() < f64::EPSILON);
    if let (Some(first), Some(last)) = (seen.clone().map(|a| a.1).min(), seen.map(|a| a.1).max()) {
        // Two anchors that contradict each other: at most one of them was really seen.
        return Some(Location {
            scan: first.midpoint(last),
            margin: (last - first).div_ceil(2),
        });
    }
    known.dedup_by(|a, b| a.0.total_cmp(&b.0).is_eq());
    let after = known.partition_point(|(s, _)| *s < side);
    // The result may be off by one more scan for every `reach` sides of paper.
    let (origin, slope, reach) = match known.len() {
        0 => return None,
        1 => (known[0], SCANS_PER_SIDE, UNSURE),
        n => {
            let right = after.clamp(1, n - 1);
            let (a, b) = (known[right - 1], known[right]);
            let nearest = if (side - a.0).abs() <= (b.0 - side).abs() {
                a
            } else {
                b
            };
            let (span, scans) = (b.0 - a.0, f64::from(b.1) - f64::from(a.1));
            if after > 0 && after < n {
                // Between two anchors an extra or missing leaf can shift the result only a little.
                (nearest, scans / span, 100.0)
            } else if (scans - span * SCANS_PER_SIDE).abs() <= 1.0 {
                // The usual density, as far as whole scans can tell. Neighbours such as both pages of an
                // open book would otherwise teach nonsense.
                (nearest, SCANS_PER_SIDE, UNSURE)
            } else {
                // Each scan is rounded, which weighs the more, the closer the two are.
                (nearest, scans / span, span.min(UNSURE))
            }
        }
    };
    let distance = (side - origin.0).abs();
    let scan = (f64::from(origin.1) + (side - origin.0) * slope)
        .round()
        .max(1.0) as u32;
    Some(Location {
        scan,
        margin: 1 + (distance / reach).floor() as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchors(list: &[(&str, u32)]) -> Vec<Anchor> {
        list.iter()
            .map(|(page, scan)| Anchor {
                page: page.parse().unwrap(),
                scan: *scan,
                section: String::new(),
            })
            .collect()
    }

    fn scan(list: &[(&str, u32)], page: &str) -> Location {
        locate(&anchors(list), "", page.parse().unwrap()).unwrap()
    }

    #[test]
    fn a_seen_page_is_exact() {
        assert_eq!(
            scan(&[("214r", 300)], "214r"),
            Location {
                scan: 300,
                margin: 0
            }
        );
    }

    #[test]
    fn one_anchor_assumes_two_pages_per_scan() {
        let found = scan(&[("173", 93)], "453");
        assert_eq!(found.scan, 233);
        assert!(found.margin > 1, "far away, so not certain");
        assert_eq!(scan(&[("30r", 35)], "31r").scan, 36);
    }

    #[test]
    fn two_anchors_teach_the_density() {
        // One page per scan, unlike the default.
        assert_eq!(scan(&[("136", 126), ("185", 176)], "160").scan, 150);
        assert_eq!(scan(&[("340", 175), ("540", 275)], "390").scan, 200);
    }

    #[test]
    fn neighbouring_anchors_do_not_mislead() {
        // Both pages of an open book, and two pages before and after turning a leaf.
        for known in [[("10", 20), ("11", 20)], [("11", 20), ("12", 21)]] {
            let found = scan(&known, "200");
            assert!((114..=115).contains(&found.scan), "{found:?}");
        }
        assert_eq!(scan(&[("10v", 20), ("11r", 20)], "100r").scan, 109);
        // One page per scan, but known from a few pages only.
        let found = scan(&[("10", 20), ("20", 30)], "220");
        assert_eq!((found.scan, found.margin), (230, 21));
    }

    #[test]
    fn contradicting_anchors_are_no_sight() {
        let found = scan(&[("10", 20), ("10", 90)], "10");
        assert_eq!((found.scan, found.margin), (55, 35));
    }

    #[test]
    fn sections_and_numbering_styles_do_not_mix() {
        let mut known = anchors(&[("10", 20)]);
        known[0].section = "deaths".into();
        assert!(locate(&known, "births", PageLabel::Page(12)).is_none());
        assert!(locate(&known, "deaths", PageLabel::Recto(12)).is_none());
        assert_eq!(
            locate(&known, "deaths", PageLabel::Page(12)).unwrap().scan,
            21
        );
    }

    #[test]
    fn never_points_before_the_first_scan() {
        assert_eq!(scan(&[("400", 20)], "1").scan, 1);
    }
}
