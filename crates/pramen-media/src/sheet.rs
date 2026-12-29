//! Several scans in one picture, to leaf through a volume.

use std::path::PathBuf;

use image::{DynamicImage, Rgb, RgbImage, imageops};

use pramen_core::Region;

use crate::{
    MediaError, View, ViewOptions, grid,
    view::{JPEG_QUALITY, encode, open, render},
};

/// More pages than this are too small to recognise anything.
pub const MAX_PAGES: usize = 40;
const GAP: u32 = 4;
const PAPER: Rgb<u8> = Rgb([255, 255, 255]);

/// Shows the same region of several scans side by side, in reading order and each with its number.
///
/// `max_side` is that of the whole sheet.
pub fn sheet(scans: &[(u32, PathBuf)], options: &ViewOptions) -> Result<View, MediaError> {
    if !(2..=MAX_PAGES).contains(&scans.len()) {
        return Err(MediaError::SheetSize(scans.len()));
    }
    let region = options.region.unwrap_or(Region::FULL);
    let max_side = options.max_side.clamp(400, 6000);
    let count = u32::try_from(scans.len()).unwrap_or(u32::MAX);

    let mut layout = None;
    let mut sheet = RgbImage::new(0, 0);
    for (n, (scan, path)) in (0..).zip(scans) {
        let page = open(path)?;
        let (_, _, width, height) = region.pixels(page.width(), page.height());
        // The scans of a volume are much alike, so the first one decides.
        let (columns, cell) = *layout.get_or_insert_with(|| {
            let (columns, cell) = arrange(count, (width, height), max_side);
            let rows = count.div_ceil(columns);
            let side = |cells: u32, size: u32| cells * (size + GAP) - GAP;
            sheet = RgbImage::from_pixel(side(columns, cell.0), side(rows, cell.1), PAPER);
            (columns, cell)
        });
        let options = ViewOptions {
            max_side: fit((width, height), cell),
            ..options.clone()
        };
        let tile = render(&page, region, &options).into_rgb8();
        let (x, y) = (n % columns * (cell.0 + GAP), n / columns * (cell.1 + GAP));
        imageops::replace(&mut sheet, &tile, x.into(), y.into());
        grid::write(&mut sheet, x, y, 3, &scan.to_string());
    }
    let (width, height) = sheet.dimensions();
    Ok(View {
        jpeg: encode(&DynamicImage::ImageRgb8(sheet), JPEG_QUALITY)?,
        width,
        height,
        region,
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

/// The longer side of a page once it fits into the cell.
fn fit(page: (u32, u32), cell: (u32, u32)) -> u32 {
    let longer = u64::from(page.0.max(page.1));
    let side = |cell: u32, page: u32| longer * u64::from(cell) / u64::from(page.max(1));
    let side = side(cell.0, page.0).min(side(cell.1, page.1));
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
        let view = sheet(&scans, &options).unwrap();
        assert_eq!((view.width, view.height), (804, 604));
        let picture = image::load_from_memory(&view.jpeg).unwrap().into_rgb8();
        for ((x, y), channel) in [((300, 200), 0), ((700, 200), 1), ((300, 500), 2)] {
            let pixel = picture[(x, y)].0;
            assert!(pixel[channel] > 150, "{x},{y}: {pixel:?}");
        }
        assert!(matches!(
            sheet(&scans[..1], &options),
            Err(MediaError::SheetSize(1))
        ));
    }
}
