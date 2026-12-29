//! Which pieces of land to draw, and how finely.

use pramen_core::{
    Kind, Project,
    geo::{kilometre, project as on_plane},
};

/// Kilometres of land around the outermost places.
pub const MARGIN: f64 = 25.0;
/// Places this near to the one in the middle share its sheet, in kilometres.
const REACH: f64 = 110.0;
/// Pixels on the longer side of a sheet.
const FINE: f64 = 4000.0;
const COARSE: f64 = 2400.0;
/// More regions than this are only on the coarse sheet, those with the fewest claims first.
const MOST: usize = 12;
/// Zoom levels of the tiles. Finer ones show nothing more from this far above.
const ZOOMS: std::ops::RangeInclusive<u32> = 2..=11;

/// A piece of the plane, see [`pramen_core::geo`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Zoom level of the tiles it is drawn from.
    pub zoom: u32,
    /// Whether other sheets show parts of it more finely.
    pub coarse: bool,
}

impl Frame {
    fn around(points: &[[f64; 2]], coarse: bool) -> Self {
        let bounds = |axis: usize| {
            let of = points.iter().map(|p| p[axis]);
            let least = of.clone().fold(f64::INFINITY, f64::min);
            (least, of.fold(f64::NEG_INFINITY, f64::max))
        };
        let ((left, right), (top, bottom)) = (bounds(0), bounds(1));
        let margin = MARGIN * kilometre(f64::midpoint(top, bottom));
        let margin = if coarse {
            margin.max((right - left).max(bottom - top) * 0.08)
        } else {
            margin
        };
        let (width, height) = (right - left + 2.0 * margin, bottom - top + 2.0 * margin);
        // Screens are wide, and a village between two others would leave a narrow strip.
        let (wide, tall) = (width.max(height * 1.4), height.max(width * 0.55));
        let most = if coarse { COARSE } else { FINE };
        let fits = |zoom: &u32| wide.max(tall) * scale(*zoom) <= most;
        Self {
            x: left - margin - (wide - width) / 2.0,
            y: top - margin - (tall - height) / 2.0,
            width: wide,
            height: tall,
            zoom: ZOOMS.rev().find(fits).unwrap_or(*ZOOMS.start()),
            coarse,
        }
    }
}

/// Pixels of a zoom level in a unit of the plane.
pub fn scale(zoom: u32) -> f64 {
    2_f64.powi(zoom.cast_signed() - 10)
}

/// The sheets for all places with a point, the coarse one first if there is more than one region.
pub fn plan(project: &Project) -> Vec<Frame> {
    let mut left: Vec<([f64; 2], usize)> = project
        .places()
        .filter_map(|(id, place)| {
            let claims = project.referrers(id).filter(|r| r.kind == Kind::Claim);
            Some((on_plane(place.at?), claims.count()))
        })
        .collect();
    let all: Vec<[f64; 2]> = left.iter().map(|(point, _)| *point).collect();
    let mut frames = Vec::new();
    while !left.is_empty() && frames.len() < MOST {
        let near = |middle: [f64; 2], point: [f64; 2]| {
            let reach = REACH * kilometre(middle[1]);
            (middle[0] - point[0]).hypot(middle[1] - point[1]) <= reach
        };
        // Around the place with the most of the family within reach.
        let weight = |middle: [f64; 2]| {
            let there = left.iter().filter(|(point, _)| near(middle, *point));
            there.map(|(_, claims)| claims + 1).sum::<usize>()
        };
        let Some(middle) = left.iter().map(|(p, _)| *p).max_by_key(|p| weight(*p)) else {
            break;
        };
        let (here, others): (Vec<_>, Vec<_>) = left
            .into_iter()
            .partition(|(point, _)| near(middle, *point));
        let here: Vec<[f64; 2]> = here.into_iter().map(|(point, _)| point).collect();
        frames.push(Frame::around(&here, false));
        left = others;
    }
    if frames.len() > 1 {
        frames.insert(0, Frame::around(&all, true));
    }
    frames
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use pramen_core::{Entity, Id, model::Place, project::Stored};

    use super::*;

    fn at(places: &[[f64; 2]]) -> Vec<Frame> {
        let mut project = Project::default();
        for (n, at) in (1..).zip(places) {
            let place = Place {
                at: Some(*at),
                ..Place::default()
            };
            project.put(
                Id::new(Kind::Place, n),
                Some(Stored {
                    entity: Entity::Place(place),
                    rev: 1,
                    changed: 1,
                    fixed: BTreeSet::new(),
                }),
            );
        }
        plan(&project)
    }

    #[test]
    fn a_region_is_one_sheet_and_countries_get_one_each() {
        assert!(at(&[]).is_empty());
        let [one] = at(&[[50.2, 15.9], [49.9, 16.4]])[..] else {
            panic!("neighbours share a sheet")
        };
        assert!(one.zoom == 11 && !one.coarse);
        // Bohemia, Vienna and Chicago.
        let far = at(&[[50.2, 15.9], [49.9, 16.4], [48.2, 16.4], [41.9, -87.6]]);
        assert_eq!(far.len(), 4);
        assert!(far[0].coarse && far[0].zoom < 7 && far[1..].iter().all(|f| f.zoom == 11));
        let inside = |f: &Frame| f.x >= far[0].x && f.x + f.width <= far[0].x + far[0].width;
        assert!(far[1..].iter().all(inside));
        // One village alone still gets some land around it.
        let [alone] = at(&[[50.2, 15.9]])[..] else {
            panic!("a village has a sheet")
        };
        assert!(alone.width > 60.0 * kilometre(alone.y));
    }
}
