//! Several scans in one picture, to leaf through a volume.

use std::path::PathBuf;

use image::{DynamicImage, Rgb, RgbImage, imageops};

use pramen_core::Region;

use crate::{
    MediaError, View, ViewOptions, grid,
    view::{JPEG_QUALITY, MAX_UPSCALE, encode, open, render},
};

/// More pages than this are too small to recognise anything.
pub const MAX_PAGES: usize = 40;
const GAP: u32 = 4;
const PAPER: Rgb<u8> = Rgb([255, 255, 255]);

/// Shows the same `regions` of several scans side by side, in reading order and each with the number of its
/// scan: with two regions the left and the right page of the first, then those of the second. No region is
/// the whole page.
///
/// `max_side` is that of the whole sheet; the region of `options` does not count.
pub fn sheet(
    scans: &[(u32, PathBuf)],
    regions: &[Region],
    options: &ViewOptions,
) -> Result<View, MediaError> {
    let regions = if regions.is_empty() {
        &[Region::FULL]
    } else {
        regions
    };
    let tiles = scans.len() * regions.len();
    if !(2..=MAX_PAGES).contains(&tiles) {
        return Err(MediaError::SheetSize(tiles));
    }
    let max_side = options.max_side.clamp(400, 6000);
    let count = u32::try_from(tiles).unwrap_or(u32::MAX);

    let mut layout = None;
    let mut sheet = RgbImage::new(0, 0);
    let mut n = 0;
    for (scan, path) in scans {
        let page = open(path)?;
        let sizes = regions.iter().map(|region| {
            let (_, _, width, height) = region.pixels(page.width(), page.height());
            (width, height)
        });
        // The scans of a volume are much alike, so the first one decides.
        let (columns, cell) = *layout.get_or_insert_with(|| {
            let largest = sizes
                .clone()
                .fold((1, 1), |(w, h), size| (size.0.max(w), size.1.max(h)));
            let (columns, cell) = arrange(count, largest, max_side);
            let rows = count.div_ceil(columns);
            let side = |cells: u32, size: u32| cells * (size + GAP) - GAP;
            sheet = RgbImage::from_pixel(side(columns, cell.0), side(rows, cell.1), PAPER);
            (columns, cell)
        });
        for (region, size) in regions.iter().zip(sizes) {
            let options = ViewOptions {
                max_side: fit(size, cell),
                ..options.clone()
            };
            let tile = render(&page, *region, &options).into_rgb8();
            let (x, y) = (n % columns * (cell.0 + GAP), n / columns * (cell.1 + GAP));
            imageops::replace(&mut sheet, &tile, x.into(), y.into());
            grid::write(&mut sheet, x, y, 3, &scan.to_string());
            n += 1;
        }
    }
    let (width, height) = sheet.dimensions();
    Ok(View {
        jpeg: encode(&DynamicImage::ImageRgb8(sheet), JPEG_QUALITY)?,
        width,
        height,
        regions: regions.to_vec(),
    })
}

/// The number of columns that shows pages of this size largest, and the size they get.
fn arrange(count: u32, page: (u32, u32), max_side: u32) -> (u32, (u32, u32)) {
    let cell = |columns: u32| {
        let room = |cells: u32| (max_side.saturating_sub(GAP * (cells - 1)) / cells).max(1);
        let (width, height) = (room(columns), room(count.div_ceil(columns)));
        let longer = u64::from(fit(page, (width, height)));
        let of = |side: u32| {
            let scaled = u64::from(side) * longer / u64::from(page.0.max(page.1));
            u32::try_from(scaled).unwrap_or(max_side).max(1)
        };
        (of(page.0), of(page.1))
    };
    (1..=count)
        .map(|columns| (columns, cell(columns)))
        // The first of equals, so that a sheet is rather tall than wide.
        .rev()
        .max_by_key(|(_, (width, height))| u64::from(*width) * u64::from(*height))
        .unwrap_or((1, page))
}

/// The longer side of a page once it fits into the cell, enlarged no more than a view is.
fn fit(page: (u32, u32), cell: (u32, u32)) -> u32 {
    let longer = u64::from(page.0.max(page.1));
    let side = |cell: u32, page: u32| longer * u64::from(cell) / u64::from(page.max(1));
    let side = side(cell.0, page.0)
        .min(side(cell.1, page.1))
        .min(longer * u64::from(MAX_UPSCALE));
    u32::try_from(side).unwrap_or(u32::MAX).max(1)
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn pages_are_arranged_to_be_as_large_as_possible() {
        let columns = |count, page| arrange(count, page, 2000).0;
        assert_eq!(columns(4, (1000, 800)), 2);
        assert_eq!(columns(6, (800, 1000)), 3);
        // Strips of a margin stand side by side, lines lie below each other.
        assert_eq!(columns(10, (100, 1000)), 10);
        assert_eq!(columns(10, (1000, 100)), 1);
    }

    #[test]
    fn a_sheet_shows_every_scan_in_its_place() {
        let dir = TempDir::new().unwrap();
        let tones = [[200, 0, 0], [0, 200, 0], [0, 0, 200]];
        let scans: Vec<(u32, PathBuf)> = (7..)
            .zip(tones)
            .map(|(scan, tone)| {
                let path = dir.path().join(format!("{scan}.png"));
                // One page is a little larger than the others, as in every volume.
                let size = if scan == 8 { 420 } else { 400 };
                RgbImage::from_pixel(size, 300, Rgb(tone))
                    .save(&path)
                    .unwrap();
                (scan, path)
            })
            .collect();
        let options = ViewOptions {
            max_side: 804,
            ..ViewOptions::default()
        };
        let view = sheet(&scans, &[], &options).unwrap();
        assert_eq!((view.width, view.height), (804, 604));
        let picture = image::load_from_memory(&view.jpeg).unwrap().into_rgb8();
        for ((x, y), channel) in [((300, 200), 0), ((700, 200), 1), ((300, 500), 2)] {
            let pixel = picture[(x, y)].0;
            assert!(pixel[channel] > 150, "{x},{y}: {pixel:?}");
        }
        assert!(matches!(
            sheet(&scans[..1], &[], &options),
            Err(MediaError::SheetSize(1))
        ));
    }

    #[test]
    fn both_pages_of_a_scan_stand_side_by_side() {
        let dir = TempDir::new().unwrap();
        let scans: Vec<(u32, PathBuf)> = [(7, 60), (9, 120)]
            .map(|(scan, tone)| {
                let path = dir.path().join(format!("{scan}.png"));
                // Red on the left, blue on the right.
                RgbImage::from_fn(400, 300, |x, _| {
                    Rgb(if x < 200 { [tone, 0, 0] } else { [0, 0, tone] })
                })
                .save(&path)
                .unwrap();
                (scan, path)
            })
            .into();
        let halves = ["0.125,0,0.25,1", "0.625,0,0.25,1"].map(|r| r.parse().unwrap());
        let view = sheet(&scans, &halves, &ViewOptions::default()).unwrap();
        assert!(
            view.caption()
                .ends_with("region 0.125,0,0.25,1 and 0.625,0,0.25,1")
        );
        let picture = image::load_from_memory(&view.jpeg).unwrap().into_rgb8();
        // Two by two, each enlarged twice and no room left empty.
        assert_eq!((view.width, view.height), (2 * 200 + GAP, 2 * 600 + GAP));
        for (n, channel, tone) in [(0, 0, 60), (1, 2, 60), (2, 0, 120), (3, 2, 120_u8)] {
            let pixel = picture[(n % 2 * 204 + 100, n / 2 * 604 + 300)].0;
            assert!(pixel[channel].abs_diff(tone) < 12, "tile {n}: {pixel:?}");
        }
        // One scan is enough if two parts of it are asked for.
        assert!(sheet(&scans[..1], &halves, &ViewOptions::default()).is_ok());
    }
}
