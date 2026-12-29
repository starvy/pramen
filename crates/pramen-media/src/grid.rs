//! Coordinate lines drawn over a view.

use image::{Rgb, RgbImage};

use pramen_core::Region;

const LINE: [f32; 3] = [0.0, 110.0, 255.0];
const LINE_OPACITY: f32 = 0.35;
const INK: Rgb<u8> = Rgb([0, 60, 170]);
const PAPER: Rgb<u8> = Rgb([255, 255, 255]);

const GLYPH_WIDTH: u32 = 3;
const GLYPH_HEIGHT: u32 = 5;

/// Three by five pixels, one row per entry, the leftmost pixel being the highest bit.
const fn glyph(c: u8) -> [u8; 5] {
    match c {
        b'0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        b'1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        b'2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        b'3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        b'4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        b'5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        b'6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        b'7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        b'8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        b'9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        b'.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        _ => [0; 5],
    }
}

/// Draws lines labelled with *page* coordinates, so a region read off a detail needs no conversion.
///
/// A full page gets a line every 0.1; a detail gets finer steps.
pub fn draw(picture: &mut RgbImage, region: Region) {
    let (width, height) = picture.dimensions();
    let scale = (width.max(height) / 500).clamp(2, 4);
    for (value, label) in ticks(region.x, region.w) {
        let x = position(value, region.x, region.w, width);
        for y in 0..height {
            blend(picture, x, y);
        }
        write(picture, x + 2, 2, scale, &label);
    }
    for (value, label) in ticks(region.y, region.h) {
        let y = position(value, region.y, region.h, height);
        for x in 0..width {
            blend(picture, x, y);
        }
        write(picture, 2, y + 2, scale, &label);
    }
}

/// Multiples of a round step inside the span, without its edges, with their labels.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // the span lies within 0..=1
fn ticks(start: f64, length: f64) -> Vec<(f64, String)> {
    let (per_page, decimals) = [(10, 1), (20, 2), (50, 2), (100, 2), (200, 3), (500, 3)]
        .into_iter()
        .find(|(n, _)| length * f64::from(*n) >= 5.0)
        .unwrap_or((1000, 3));
    let steps = f64::from(per_page);
    let margin = length / 50.0;
    let first = ((start + margin) * steps).ceil() as u32;
    let last = ((start + length - margin) * steps).floor() as u32;
    (first..=last)
        .map(|i| f64::from(i) / steps)
        .map(|value| (value, format!("{value:.decimals$}")))
        .collect()
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to the picture
fn position(value: f64, start: f64, length: f64, size: u32) -> u32 {
    let pixel = (value - start) / length * f64::from(size);
    pixel.round().clamp(0.0, f64::from(size - 1)) as u32
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a mix of two colour values
fn blend(picture: &mut RgbImage, x: u32, y: u32) {
    let pixel = picture.get_pixel_mut(x, y);
    for (channel, line) in pixel.0.iter_mut().zip(LINE) {
        *channel = (f32::from(*channel) * (1.0 - LINE_OPACITY) + line * LINE_OPACITY) as u8;
    }
}

/// Writes digits on a white patch, clipped at the edges.
pub fn write(picture: &mut RgbImage, left: u32, top: u32, scale: u32, text: &str) {
    let mut put = |x: u32, y: u32, colour| {
        if let Some(pixel) = picture.get_pixel_mut_checked(left + x, top + y) {
            *pixel = colour;
        }
    };
    let length = u32::try_from(text.len()).unwrap_or(0);
    let advance = GLYPH_WIDTH + 1;
    for y in 0..(GLYPH_HEIGHT + 2) * scale {
        for x in 0..(length * advance + 1) * scale {
            let (column, row) = (x / scale, y / scale);
            let set = column >= 1 && (1..=GLYPH_HEIGHT).contains(&row) && {
                let (index, bit) = ((column - 1) / advance, (column - 1) % advance);
                let rows = text
                    .as_bytes()
                    .get(index as usize)
                    .map_or([0; 5], |c| glyph(*c));
                bit < GLYPH_WIDTH && rows[row as usize - 1] >> (GLYPH_WIDTH - 1 - bit) & 1 == 1
            };
            put(x, y, if set { INK } else { PAPER });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(start: f64, length: f64) -> Vec<String> {
        ticks(start, length).into_iter().map(|(_, l)| l).collect()
    }

    #[test]
    fn a_page_is_labelled_in_tenths() {
        let expected: Vec<String> = (1..10).map(|n| format!("0.{n}")).collect();
        assert_eq!(labels(0.0, 1.0), expected);
    }

    #[test]
    fn a_detail_keeps_page_coordinates_with_finer_steps() {
        assert_eq!(labels(0.6, 0.12), ["0.62", "0.64", "0.66", "0.68", "0.70"]);
    }

    #[test]
    fn lines_fall_where_the_labels_say() {
        assert_eq!(position(0.5, 0.0, 1.0, 1000), 500);
        assert_eq!(position(0.65, 0.6, 0.1, 1000), 500);
    }
}
