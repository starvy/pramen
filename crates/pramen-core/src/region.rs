//! Part of a page or picture.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// Part of a page as fractions of its width and height, so it holds at any resolution.
///
/// Text form: `x,y,w,h`, for example `0.05,0.3,0.9,0.12`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "`{0}` is not a region; use `x,y,w,h` as fractions of the page, such as 0.05,0.3,0.9,0.12 for a strip starting 30 % from the top"
)]
pub struct RegionError(String);

impl Region {
    pub const FULL: Self = Self {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };

    /// The region cut to the page. Fails if it is empty, off the page or clearly not in fractions.
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Result<Self, RegionError> {
        let error = || RegionError(format!("{x},{y},{w},{h}"));
        // Estimates by eye may reach a little over the edge; pixel coordinates are a mistake.
        let plausible = |v: f64| v.is_finite() && (-1.0..=2.0).contains(&v);
        if ![x, y, w, h].into_iter().all(plausible) || w <= 0.0 || h <= 0.0 {
            return Err(error());
        }
        let (left, top) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
        let (right, bottom) = ((x + w).min(1.0), (y + h).min(1.0));
        if right <= left || bottom <= top {
            return Err(error());
        }
        Ok(Self {
            x: left,
            y: top,
            w: right - left,
            h: bottom - top,
        })
    }

    /// Maps `inner`, picked on a view of `self`, back to the page.
    #[must_use]
    pub fn within(self, inner: Self) -> Self {
        Self {
            x: self.x + inner.x * self.w,
            y: self.y + inner.y * self.h,
            w: inner.w * self.w,
            h: inner.h * self.h,
        }
    }

    /// `(x, y, width, height)` in pixels of an image, never empty and never outside.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to the image
    pub fn pixels(self, width: u32, height: u32) -> (u32, u32, u32, u32) {
        let span = |start: f64, length: f64, size: u32| {
            let full = f64::from(size);
            let from = (start * full).floor().clamp(0.0, full - 1.0) as u32;
            let to = ((start + length) * full).ceil().clamp(0.0, full) as u32;
            (from, to.max(from + 1) - from)
        };
        let (left, columns) = span(self.x, self.w, width);
        let (top, rows) = span(self.y, self.h, height);
        (left, top, columns, rows)
    }
}

impl fmt::Display for Region {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Four decimals are less than a pixel on any scan.
        let round = |v: f64| (v * 10_000.0).round() / 10_000.0;
        write!(
            f,
            "{},{},{},{}",
            round(self.x),
            round(self.y),
            round(self.w),
            round(self.h)
        )
    }
}

impl FromStr for Region {
    type Err = RegionError;

    fn from_str(text: &str) -> Result<Self, RegionError> {
        let error = || RegionError(text.to_owned());
        let numbers = text
            .split(',')
            .map(|part| part.trim().parse::<f64>().map_err(|_| error()))
            .collect::<Result<Vec<_>, _>>()?;
        let [x, y, w, h] = numbers[..] else {
            return Err(error());
        };
        Self::new(x, y, w, h).map_err(|_| error())
    }
}

impl Serialize for Region {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Region {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(s: &str) -> Region {
        s.parse().unwrap()
    }

    #[test]
    fn text_and_json_round_trip() {
        let r = region("0.05, 0.3,0.9,0.12");
        assert_eq!(r.to_string(), "0.05,0.3,0.9,0.12");
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(json, "\"0.05,0.3,0.9,0.12\"");
        assert_eq!(
            serde_json::from_str::<Region>(&json).unwrap().to_string(),
            r.to_string()
        );
    }

    #[test]
    fn estimates_over_the_edge_are_cut_to_the_page() {
        assert_eq!(region("-0.1,0.9,1.5,0.3").to_string(), "0,0.9,1,0.1");
    }

    #[test]
    fn nonsense_is_refused() {
        for bad in [
            "",
            "0.1,0.2,0.3",
            "0,0,0,1",
            "0,0,-1,1",
            "70,262,660,80",
            "1.2,0,0.5,0.5",
            "NaN,0,1,1",
            "0,0,inf,1",
        ] {
            assert!(bad.parse::<Region>().is_err(), "{bad}");
        }
    }

    #[test]
    fn a_region_of_a_view_maps_back_to_the_page() {
        let view = region("0.5,0.2,0.5,0.4");
        assert_eq!(
            view.within(region("0.5,0.5,0.5,0.25")).to_string(),
            "0.75,0.4,0.25,0.1"
        );
        assert_eq!(Region::FULL.within(view), view);
    }

    #[test]
    fn pixels_stay_inside_and_are_never_empty() {
        assert_eq!(Region::FULL.pixels(300, 200), (0, 0, 300, 200));
        assert_eq!(region("0.9999,0.9999,1,1").pixels(10, 10), (9, 9, 1, 1));
        assert_eq!(region("0,0,0.00001,1").pixels(10, 10), (0, 0, 1, 10));
    }
}
