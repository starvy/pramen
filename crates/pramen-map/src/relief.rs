//! Hills as on a printed map: paper in the lowlands, warmer towards the ridges, light from the north-west.

// Pixels and metres; a drawing needs no more precision.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::{sync::Mutex, thread};

use image::{RgbImage, codecs::jpeg::JpegEncoder};
use pramen_archive::{Address, Client};
use pramen_core::geo::unproject;

use crate::{Frame, MapError, Result, plan::scale};

/// "Terrain Tiles" of the open data on Amazon S3: metres above the sea in the colours of a picture.
const TILES: &str = "https://s3.amazonaws.com/elevation-tiles-prod/terrarium";
const TILE: usize = 256;
/// A tile is about 100 kB.
const LIMIT: u64 = 2 << 20;
const PARALLEL: usize = 8;
const QUALITY: u8 = 82;

/// Metres and their colour.
const RAMP: [(f32, [f32; 3]); 8] = [
    (0.0, [233.0, 232.0, 216.0]),
    (180.0, [236.0, 231.0, 212.0]),
    (260.0, [240.0, 233.0, 214.0]),
    (380.0, [234.0, 221.0, 194.0]),
    (550.0, [221.0, 201.0, 167.0]),
    (800.0, [203.0, 177.0, 141.0]),
    (1500.0, [176.0, 147.0, 116.0]),
    (3500.0, [214.0, 203.0, 190.0]),
];
const SEA: [f32; 3] = [196.0, 212.0, 211.0];
/// Reclaimed land lies below the sea without being water.
const SHORE: f32 = -8.0;

/// Heights of a frame, a value for every pixel.
struct Heights {
    width: usize,
    height: usize,
    metres: Vec<f32>,
}

pub fn draw(client: &Client, frame: &Frame) -> Result<Vec<u8>> {
    let mut fine = download(client, frame)?;
    fine.blur(1);
    let mut broad = Heights {
        metres: fine.metres.clone(),
        ..fine
    };
    broad.blur(7);

    let middle = unproject([0.0, frame.y + frame.height / 2.0])[0].to_radians();
    let metres = 40_075_017.0 * middle.cos() / (256.0 * 2_f64.powi(frame.zoom.cast_signed()));
    // From far above, slopes are gentle and have to be drawn steeper.
    let steeper = 1.45_f64.powi(11 - frame.zoom.cast_signed());
    let slope = (steeper / metres) as f32;
    let contours = !frame.coarse;
    let mut image = RgbImage::new(fine.width as u32, fine.height as u32);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let (x, y) = (x as usize, y as usize);
        let light = fine.light(x, y, 1.3 * slope) * 0.62 + broad.light(x, y, 2.5 * slope) * 0.6;
        let height = broad.at(x, y);
        let level = |h: f32| (h / 100.0).floor();
        let on_line = contours
            && height > 0.0
            && (level(height) - level(broad.at(x + 1, y))).abs()
                + (level(height) - level(broad.at(x, y + 1))).abs()
                > 0.0;
        let base = tint(height);
        let shadow = [0.72, 0.8, 0.82];
        for (k, channel) in pixel.0.iter_mut().enumerate() {
            let shaded = if light < 0.0 {
                base[k] * (1.0 + light * shadow[k])
            } else {
                base[k] + (255.0 - base[k]) * light * 0.7
            };
            let line = if on_line { 0.93 } else { 1.0 };
            *channel = (shaded * line).clamp(0.0, 255.0) as u8;
        }
    }
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, QUALITY)
        .encode_image(&image)
        .map_err(MapError::Tile)?;
    Ok(jpeg)
}

fn tint(height: f32) -> [f32; 3] {
    if height < SHORE {
        // Deeper water is a little darker.
        let deep = 1.0 - (-height / 6000.0).min(1.0) * 0.18;
        return SEA.map(|c| c * deep);
    }
    let above = RAMP.iter().position(|(h, _)| *h > height);
    let above = above.unwrap_or(RAMP.len() - 1).max(1);
    let ((low, from), (high, to)) = (RAMP[above - 1], RAMP[above]);
    let t = ((height - low) / (high - low)).clamp(0.0, 1.0);
    std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t)
}

fn download(client: &Client, frame: &Frame) -> Result<Heights> {
    let scale = scale(frame.zoom);
    let (left, top) = ((frame.x * scale) as i64, (frame.y * scale) as i64);
    let (width, height) = (
        (frame.width * scale) as usize,
        (frame.height * scale) as usize,
    );
    let tiles = 1_i64 << frame.zoom;
    let range = |start: i64, length: usize| {
        let size = TILE as i64;
        start.div_euclid(size)..=(start + length as i64 - 1).div_euclid(size)
    };
    let wanted: Vec<(i64, i64)> = range(top, height)
        .filter(|y| (0..tiles).contains(y))
        .flat_map(|y| range(left, width).map(move |x| (x, y)))
        .collect();
    let heights = Mutex::new(Heights {
        width,
        height,
        metres: vec![0.0; width * height],
    });
    let left_to_do = Mutex::new(wanted.into_iter());
    let next = || left_to_do.lock().ok()?.next();
    let work = || -> Result<()> {
        while let Some((x, y)) = next() {
            // The world goes on where the map of it ends.
            let address = format!("{TILES}/{}/{}/{y}.png", frame.zoom, x.rem_euclid(tiles));
            let png = client.get(&address.parse::<Address>()?, LIMIT)?;
            let tile = image::load_from_memory(&png).map_err(MapError::Tile)?;
            let (x, y) = (x * TILE as i64 - left, y * TILE as i64 - top);
            if let Ok(mut heights) = heights.lock() {
                heights.put(&tile.to_rgb8(), x, y);
            }
        }
        Ok(())
    };
    thread::scope(|scope| {
        let workers: Vec<_> = (0..PARALLEL).map(|_| scope.spawn(work)).collect();
        workers
            .into_iter()
            .try_for_each(|w| w.join().expect("drawing a tile does not panic"))
    })?;
    Ok(heights.into_inner().expect("drawing a tile does not panic"))
}

impl Heights {
    fn put(&mut self, tile: &RgbImage, left: i64, top: i64) {
        for (x, y, pixel) in tile.enumerate_pixels() {
            let (x, y) = (left + i64::from(x), top + i64::from(y));
            let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
                continue;
            };
            if x < self.width && y < self.height {
                let [large, small, part] = pixel.0.map(f32::from);
                self.metres[y * self.width + x] = large * 256.0 + small + part / 256.0 - 32768.0;
            }
        }
    }

    /// The nearest height on the sheet.
    fn at(&self, x: usize, y: usize) -> f32 {
        self.metres[y.min(self.height - 1) * self.width + x.min(self.width - 1)]
    }

    /// How much brighter than flat ground a point is.
    fn light(&self, x: usize, y: usize, slope: f32) -> f32 {
        let east = (self.at(x + 1, y) - self.at(x.saturating_sub(1), y)) * slope;
        let south = (self.at(x, y + 1) - self.at(x, y.saturating_sub(1))) * slope;
        (east * 0.55 + south * 0.55 + 0.63) / (east * east + south * south + 1.0).sqrt() - 0.63
    }

    /// Two passes of a box, which come close to the real thing and cost the same for any radius.
    fn blur(&mut self, radius: usize) {
        for _ in 0..2 {
            self.pass(radius, 1, self.width, self.width, self.height);
            self.pass(radius, self.width, self.height, 1, self.width);
        }
    }

    /// Averages along `lines` lines of `count` values that are `step` apart.
    fn pass(&mut self, radius: usize, step: usize, count: usize, line: usize, lines: usize) {
        let mut row = vec![0.0; count];
        for l in 0..lines {
            let start = l * line;
            for (n, value) in row.iter_mut().enumerate() {
                *value = self.metres[start + n * step];
            }
            let get = |n: usize| row[n.saturating_sub(radius).min(count - 1)];
            // `get(n)` is the value at `n - radius`, the first and last ones going on beyond the edge.
            let mut sum: f32 = (0..=2 * radius).map(get).sum();
            for n in 0..count {
                self.metres[start + n * step] = sum / (2 * radius + 1) as f32;
                sum += get(n + 2 * radius + 1) - get(n);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slope_towards_the_light_is_brighter_and_flat_ground_stays_as_it_is() {
        let hill = |x: usize| if x < 10 { x as f32 } else { 20.0 - x as f32 } * 20.0;
        let metres = (0..20 * 20).map(|n| hill(n % 20)).collect();
        let mut heights = Heights {
            width: 20,
            height: 20,
            metres,
        };
        assert!(heights.light(5, 10, 0.02) > 0.05 && heights.light(15, 10, 0.02) < -0.05);
        let before = heights.at(10, 10);
        heights.blur(1);
        assert!(heights.at(10, 10) < before);
        heights.metres.fill(300.0);
        heights.blur(3);
        assert!(heights.metres.iter().all(|m| (m - 300.0).abs() < 0.01));
        assert!(heights.light(3, 3, 1.0).abs() < 1e-6);
        // Deep water is darker than shallow, and both are bluer than land.
        let (deep, shallow, land) = (tint(-3000.0), tint(-20.0), tint(200.0));
        assert!(deep[2] < shallow[2] && shallow[2] > shallow[0] && land[2] < land[0]);
    }
}
