//! The map: a plane on which places lie, and what is drawn under them.

use serde::{Deserialize, Serialize};

/// Size of the world on the plane, which is Web Mercator at zoom level 10. One unit is 153 m on the equator
/// and 98 m in the middle of Europe.
pub const WORLD: f64 = 256.0 * 1024.0;
/// Circumference of the earth.
const EQUATOR: f64 = 40_075.017;
/// Mercator has no poles.
const MAX_LATITUDE: f64 = 85.0;

/// Latitude and longitude in degrees as a point of the plane; x grows eastwards and y southwards.
pub fn project([latitude, longitude]: [f64; 2]) -> [f64; 2] {
    let latitude = latitude.clamp(-MAX_LATITUDE, MAX_LATITUDE).to_radians();
    let north = latitude.tan().asinh() / std::f64::consts::PI;
    [
        (longitude + 180.0) / 360.0 * WORLD,
        (1.0 - north) / 2.0 * WORLD,
    ]
}

/// The inverse of [`project`].
pub fn unproject([x, y]: [f64; 2]) -> [f64; 2] {
    let north = (1.0 - 2.0 * y / WORLD) * std::f64::consts::PI;
    [north.sinh().atan().to_degrees(), x / WORLD * 360.0 - 180.0]
}

/// Units of the plane in a kilometre at the height `y`.
pub fn kilometre(y: f64) -> f64 {
    let latitude = unproject([0.0, y])[0].to_radians();
    WORLD / (EQUATOR * latitude.cos())
}

/// The land under the places of a project, as `map.json` in its folder describes it. Coordinates are units of
/// the plane from `origin`, because absolute ones are too large for the precision of graphics.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Landscape {
    pub format: u32,
    pub origin: [f64; 2],
    /// From the coarsest to the finest; a later one covers those before it.
    pub sheets: Vec<Sheet>,
    pub rivers: Vec<River>,
    pub towns: Vec<Town>,
}

impl Landscape {
    pub const FORMAT: u32 = 1;

    /// Whether a point of the plane lies on one of the sheets.
    pub fn covers(&self, point: [f64; 2]) -> bool {
        self.sheets
            .iter()
            .any(|sheet| sheet.contains(point, self.origin))
    }
}

impl Landscape {
    /// Only what lies around `points` of the plane, for somebody who may not learn that there are others.
    /// The outline of a sheet still depends on all places of its region.
    #[must_use]
    pub fn only(mut self, points: &[[f64; 2]]) -> Self {
        let origin = self.origin;
        let coarse = (self.sheets.len() > 1).then(|| self.sheets.remove(0));
        self.sheets
            .retain(|sheet| points.iter().any(|p| sheet.contains(*p, origin)));
        let sheets = &self.sheets;
        let covered = |point| sheets.iter().any(|sheet| sheet.contains(point, origin));
        // One region explains itself, and the coarse sheet would tell how far the others are.
        let whole = sheets.len() == 1 && points.iter().all(|p| covered(*p));
        let near = |x: f64, y: f64| covered([x + origin[0], y + origin[1]]);
        self.towns.retain(|t| near(t.x, t.y));
        self.rivers
            .retain(|r| r.label.is_some_and(|[x, y, _]| near(x, y)));
        if let Some(coarse) = coarse.filter(|_| !whole && !points.is_empty()) {
            self.sheets.insert(0, coarse);
        }
        self
    }
}

/// A drawn piece of land.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    /// Name of the file beside `map.json`.
    pub image: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Sheet {
    pub fn contains(&self, [x, y]: [f64; 2], origin: [f64; 2]) -> bool {
        let (x, y) = (x - origin[0] - self.x, y - origin[1] - self.y);
        (0.0..=self.width).contains(&x) && (0.0..=self.height).contains(&y)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct River {
    pub name: String,
    pub width: f64,
    /// Path data of SVG.
    pub path: String,
    /// Where the name stands and by how many degrees it is turned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<[f64; 3]>,
}

/// A town for orientation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Town {
    pub name: String,
    pub x: f64,
    pub y: f64,
    /// The largest are 0.
    pub rank: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_comes_back_from_the_plane() {
        let there = [50.2, 15.9];
        let [latitude, longitude] = unproject(project(there));
        assert!((latitude - there[0]).abs() < 1e-9 && (longitude - there[1]).abs() < 1e-9);
        // A degree of latitude is 111 km everywhere.
        let ([_, south], [_, north]) = (project([50.0, 0.0]), project([51.0, 0.0]));
        let km = (south - north) / kilometre(f64::midpoint(south, north));
        assert!((km - 111.2).abs() < 0.3, "{km}");
    }

    #[test]
    fn land_around_hidden_places_is_left_out() {
        let sheet = |image: &str, x: f64, width: f64| Sheet {
            image: image.into(),
            x,
            y: 0.0,
            width,
            height: 10.0,
        };
        let town = |name: &str, x: f64| Town {
            name: name.into(),
            x,
            y: 5.0,
            rank: 0,
        };
        let land = Landscape {
            sheets: vec![
                sheet("all", 0.0, 100.0),
                sheet("west", 0.0, 10.0),
                sheet("east", 90.0, 10.0),
            ],
            towns: vec![town("West", 5.0), town("East", 95.0)],
            ..Landscape::default()
        };
        let left = |points: &[[f64; 2]]| {
            let land = land.clone().only(points);
            let sheets: Vec<String> = land.sheets.into_iter().map(|s| s.image).collect();
            (sheets.join(" "), land.towns.len())
        };
        assert_eq!(left(&[[5.0, 5.0]]), ("west".into(), 1));
        assert_eq!(
            left(&[[5.0, 5.0], [95.0, 5.0]]),
            ("all west east".into(), 2)
        );
        assert_eq!(left(&[[5.0, 5.0], [50.0, 5.0]]), ("all west".into(), 1));
        assert_eq!(left(&[]), (String::new(), 0));
    }
}
