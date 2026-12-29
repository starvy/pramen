//! Rivers and towns from `OpenStreetMap`, asked through the Overpass service.

use std::{collections::BTreeMap, fmt::Write as _};

use pramen_archive::{Client, Request};
use pramen_core::geo::{River, Town, project, unproject};
use serde::Deserialize;

use crate::{Frame, MapError, Result};

const SERVICE: &str = "https://overpass-api.de/api/interpreter";
/// All rivers of a region are about 10 MB.
const LIMIT: u64 = 96 << 20;
/// Units of the plane, about 15 km. Shorter rivers would only be noise.
const SHORTEST: f64 = 150.0;
/// Deviation from the true line that nobody sees.
const TOLERANCE: f64 = 0.45;
const MOST_RIVERS: usize = 60;
const MOST_TOWNS: usize = 90;

#[derive(Deserialize)]
struct Answer {
    elements: Vec<Element>,
}

#[derive(Deserialize)]
struct Element {
    #[serde(default)]
    tags: BTreeMap<String, String>,
    #[serde(default)]
    geometry: Vec<Point>,
    lat: Option<f64>,
    lon: Option<f64>,
}

#[derive(Deserialize, Clone, Copy)]
struct Point {
    lat: f64,
    lon: f64,
}

type Line = Vec<[f64; 2]>;

pub fn ask(client: &Client, frame: &Frame, origin: [f64; 2]) -> Result<(Vec<River>, Vec<Town>)> {
    let [north, west] = unproject([frame.x, frame.y]);
    let [south, east] = unproject([frame.x + frame.width, frame.y + frame.height]);
    let what = if frame.coarse {
        r#"node["place"="city"]["name"];"#
    } else {
        r#"way["waterway"="river"]["name"];node["place"~"^(city|town)$"]["name"];"#
    };
    // Rounded outwards, because nobody needs to know it better.
    let bounds = [
        (south * 10.0).floor() / 10.0,
        (west * 10.0).floor() / 10.0,
        (north * 10.0).ceil() / 10.0,
        (east * 10.0).ceil() / 10.0,
    ]
    .map(|degrees| format!("{degrees:.1}"))
    .join(",");
    let query = format!("[out:json][timeout:90][bbox:{bounds}];({what});out geom;");
    let request = Request::post(SERVICE)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(form(&query))
        .expect("the address is fixed");
    let body = client.send(request, LIMIT)?;
    let answer: Answer = serde_json::from_slice(&body).map_err(MapError::Answer)?;
    Ok(read(answer, origin))
}

/// The query as the field of a web form.
fn form(query: &str) -> String {
    query.bytes().fold("data=".to_owned(), |mut out, byte| {
        if byte.is_ascii_alphanumeric() {
            out.push(char::from(byte));
        } else {
            // Writing to a string cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
        out
    })
}

fn read(answer: Answer, origin: [f64; 2]) -> (Vec<River>, Vec<Town>) {
    let place = |p: Point| {
        let [x, y] = project([p.lat, p.lon]);
        [x - origin[0], y - origin[1]]
    };
    let mut rivers: BTreeMap<String, Vec<Line>> = BTreeMap::new();
    let mut towns: Vec<(u64, Town)> = Vec::new();
    for element in answer.elements {
        let Some(name) = element.tags.get("name") else {
            continue;
        };
        // Along a border both languages are given.
        let name = name.split(" / ").next().unwrap_or(name).to_owned();
        if let (Some(lat), Some(lon)) = (element.lat, element.lon) {
            let [x, y] = place(Point { lat, lon });
            let people = element.tags.get("population");
            let people = people.and_then(|p| p.replace([' ', ',', '.'], "").parse().ok());
            let rank = u32::from(element.tags.get("place").is_none_or(|p| p != "city"));
            let town = Town {
                name,
                x: tenth(x),
                y: tenth(y),
                rank,
            };
            towns.push((people.unwrap_or(0), town));
        } else if element.geometry.len() > 1 {
            let line: Line = element.geometry.into_iter().map(place).collect();
            rivers.entry(name).or_default().push(line);
        }
    }
    towns.sort_by_key(|(people, town)| (town.rank, std::cmp::Reverse(*people)));
    towns.truncate(MOST_TOWNS);
    let towns = towns.into_iter().map(|(_, town)| town).collect();

    let mut long: Vec<(f64, River)> = rivers
        .into_iter()
        .map(|(name, lines)| (lines.iter().map(|l| length(l)).sum(), name, lines))
        .filter(|(length, ..): &(f64, _, _)| *length > SHORTEST)
        .map(|(length, name, lines)| (length, river(name, &lines, length)))
        .collect();
    long.sort_by(|a, b| b.0.total_cmp(&a.0));
    long.truncate(MOST_RIVERS);
    (long.into_iter().map(|(_, river)| river).collect(), towns)
}

fn river(name: String, lines: &[Line], length: f64) -> River {
    let mut path = String::new();
    for line in lines {
        for (n, [x, y]) in simplify(line).into_iter().enumerate() {
            let command = if n == 0 { 'M' } else { 'L' };
            // Writing to a string cannot fail.
            let _ = write!(path, "{command}{} {}", tenth(x), tenth(y));
        }
    }
    River {
        name,
        width: tenth((0.8 + length / 900.0).min(3.0)),
        path,
        label: label(lines),
    }
}

/// In the middle of the longest part, turned as the river flows there, but never upside down.
fn label(lines: &[Line]) -> Option<[f64; 3]> {
    let line = lines
        .iter()
        .max_by(|a, b| length(a).total_cmp(&length(b)))?;
    let middle = line.len() / 2;
    let around = line.len() / 8 + 1;
    let from = line[middle.saturating_sub(around)];
    let to = line[(middle + around).min(line.len() - 1)];
    let angle = (to[1] - from[1]).atan2(to[0] - from[0]).to_degrees();
    let upright = if angle.abs() > 90.0 {
        angle - 180.0 * angle.signum()
    } else {
        angle
    };
    let [x, y] = line[middle];
    Some([tenth(x), tenth(y), upright.round()])
}

fn length(line: &[[f64; 2]]) -> f64 {
    let step = |p: &[[f64; 2]]| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]);
    line.windows(2).map(step).sum()
}

fn tenth(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// Leaves out the points that lie on the line between their neighbours (Douglas and Peucker).
fn simplify(line: &[[f64; 2]]) -> Line {
    let (Some(&first), Some(&last)) = (line.first(), line.last()) else {
        return Vec::new();
    };
    let (dx, dy) = (last[0] - first[0], last[1] - first[1]);
    let long = dx.hypot(dy);
    let off = |p: &[f64; 2]| {
        let (x, y) = (p[0] - first[0], p[1] - first[1]);
        // A loop comes back to where it began.
        if long < f64::EPSILON {
            x.hypot(y)
        } else {
            (dx * y - x * dy).abs() / long
        }
    };
    let far =
        (1..line.len().saturating_sub(1)).max_by(|a, b| off(&line[*a]).total_cmp(&off(&line[*b])));
    match far {
        Some(at) if off(&line[at]) > TOLERANCE => {
            let mut points = simplify(&line[..=at]);
            points.pop();
            points.extend(simplify(&line[at..]));
            points
        }
        _ if line.len() > 1 => vec![first, last],
        _ => vec![first],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_rivers_and_large_towns_are_read() {
        let bend = |n: u32| {
            let n = f64::from(n);
            format!(
                r#"{{"lat": {}, "lon": {}}}"#,
                50.0 + (n / 9.0).sin() / 90.0,
                15.0 + n / 100.0
            )
        };
        let course = (0..60).map(bend).collect::<Vec<_>>().join(",");
        let answer = format!(
            r#"{{"elements": [
                {{"type": "way", "tags": {{"name": "Long / Dlouhá"}}, "geometry": [{course}]}},
                {{"type": "way", "tags": {{"name": "Brook"}}, "geometry": [{{"lat": 50, "lon": 15}}, {{"lat": 50, "lon": 15.01}}]}},
                {{"type": "node", "lat": 50, "lon": 15, "tags": {{"name": "Small", "place": "town", "population": "900"}}}},
                {{"type": "node", "lat": 50, "lon": 15.2, "tags": {{"name": "Large", "place": "city", "population": "90 000"}}}}
            ]}}"#
        );
        let (rivers, towns) = read(
            serde_json::from_str(&answer).unwrap(),
            project([50.1, 14.9]),
        );
        assert_eq!(rivers.len(), 1);
        assert_eq!(rivers[0].name, "Long");
        assert!(rivers[0].path.starts_with('M') && rivers[0].path.matches('L').count() < 59);
        assert!(
            rivers[0]
                .label
                .is_some_and(|[.., angle]| angle.abs() <= 90.0)
        );
        let names: Vec<&str> = towns.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Large", "Small"]);
    }
}
