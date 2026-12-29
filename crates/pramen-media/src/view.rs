use std::{io, path::Path};

use image::{
    DynamicImage, GrayImage, ImageDecoder, ImageError, ImageReader, Limits,
    codecs::jpeg::JpegEncoder, imageops::FilterType,
};

use pramen_core::Region;

use crate::{MediaError, grid};

pub const JPEG_QUALITY: u8 = 85;
/// More enlargement adds pixels, not information.
pub const MAX_UPSCALE: u32 = 2;
/// Generous for a scan of a register, far too small for a decompression bomb.
const MAX_SIDE_PIXELS: u32 = 30_000;
const MAX_MEMORY: u64 = 768 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct ViewOptions {
    /// Part of the page to show; all of it if `None`.
    pub region: Option<Region>,
    /// Longer side of the result in pixels, 16 to 6000. Small regions are enlarged at most twice.
    pub max_side: u32,
    /// Grey with stretched contrast, for faded ink and dark paper.
    pub enhance: bool,
    /// Lines labelled with page coordinates, to name the region to look at next.
    pub grid: bool,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            region: None,
            max_side: 1500,
            enhance: false,
            grid: false,
        }
    }
}

/// An image ready to be shown.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// The parts of the page it shows.
    pub regions: Vec<Region>,
}

impl View {
    /// Its size and what it shows, for whoever chooses the next one.
    pub fn caption(&self) -> String {
        let regions: Vec<String> = self.regions.iter().map(ToString::to_string).collect();
        format!(
            "{}x{} px, region {}",
            self.width,
            self.height,
            regions.join(" and ")
        )
    }
}

/// Renders a scan, or a part of it, as JPEG.
pub fn view(path: &Path, options: &ViewOptions) -> Result<View, MediaError> {
    let region = options.region.unwrap_or(Region::FULL);
    let picture = render(&open(path)?, region, options);
    Ok(View {
        jpeg: encode(&picture, JPEG_QUALITY)?,
        width: picture.width(),
        height: picture.height(),
        regions: vec![region],
    })
}

/// The part of a page that `options` ask for, in grey or plain colours.
pub fn render(page: &DynamicImage, region: Region, options: &ViewOptions) -> DynamicImage {
    let (x, y, w, h) = region.pixels(page.width(), page.height());
    let mut picture = page.crop_imm(x, y, w, h);
    if options.enhance {
        // Before scaling, so that only one channel has to be scaled.
        picture = DynamicImage::ImageLuma8(picture.into_luma8());
    }
    picture = scale(picture, options.max_side.clamp(16, 6000));
    if options.enhance {
        let mut grey = picture.into_luma8();
        stretch_contrast(&mut grey);
        picture = DynamicImage::ImageLuma8(grey);
    }
    if options.grid {
        let mut rgb = picture.into_rgb8();
        grid::draw(&mut rgb, region);
        picture = DynamicImage::ImageRgb8(rgb);
    } else if !matches!(picture, DynamicImage::ImageLuma8(_)) {
        // JPEG has no transparency.
        picture = DynamicImage::ImageRgb8(picture.into_rgb8());
    }
    picture
}

pub fn encode(picture: &DynamicImage, quality: u8) -> Result<Vec<u8>, MediaError> {
    let mut jpeg = Vec::new();
    picture
        .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, quality))
        .map_err(MediaError::Encode)?;
    Ok(jpeg)
}

/// A photograph as JPEG without anything a camera or program wrote beside the picture, such as the place where
/// it was taken.
pub fn redrawn(path: &Path) -> Result<Vec<u8>, MediaError> {
    let mut picture = open(path)?;
    if !matches!(picture, DynamicImage::ImageLuma8(_)) {
        picture = DynamicImage::ImageRgb8(picture.into_rgb8());
    }
    encode(&picture, 92)
}

pub fn open(path: &Path) -> Result<DynamicImage, MediaError> {
    let decode = |source: ImageError| match source {
        ImageError::IoError(e) if e.kind() == io::ErrorKind::NotFound => {
            MediaError::Missing(path.to_owned())
        }
        source => MediaError::Decode {
            path: path.to_owned(),
            source,
        },
    };
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE_PIXELS);
    limits.max_image_height = Some(MAX_SIDE_PIXELS);
    limits.max_alloc = Some(MAX_MEMORY);

    let mut reader = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|e| decode(e.into()))?;
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(decode)?;
    let orientation = decoder.orientation().map_err(decode)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(decode)?;
    picture.apply_orientation(orientation);
    Ok(picture)
}

fn scale(picture: DynamicImage, max_side: u32) -> DynamicImage {
    let longer = picture.width().max(picture.height());
    let factor = (f64::from(max_side) / f64::from(longer)).min(f64::from(MAX_UPSCALE));
    if (factor - 1.0).abs() < 0.01 {
        return picture;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // at most twice the size
    let size = |side: u32| (f64::from(side) * factor).round().max(1.0) as u32;
    let (width, height) = (size(picture.width()), size(picture.height()));
    if factor <= 0.5 {
        // Averages whole blocks of pixels: as legible as a slower filter at this ratio.
        return picture.thumbnail_exact(width, height);
    }
    let filter = if factor < 1.0 {
        FilterType::Triangle
    } else {
        FilterType::CatmullRom
    };
    picture.resize_exact(width, height, filter)
}

/// Spreads the tones between ink and paper over the full range.
///
/// Percentiles rather than extremes: a black scan border or one white spot must not decide.
fn stretch_contrast(picture: &mut GrayImage) {
    let mut histogram = [0_u64; 256];
    for pixel in picture.pixels() {
        histogram[usize::from(pixel.0[0])] += 1;
    }
    let total: u64 = histogram.iter().sum();
    let percentile = |permille: u64| {
        let mut seen = 0;
        (0_u8..=255)
            .find(|tone| {
                seen += histogram[usize::from(*tone)];
                seen * 1000 >= total * permille
            })
            .unwrap_or(255)
    };
    // Writing covers a few percent of a page and paper most of it, hence the uneven cut.
    let (ink, paper) = (f32::from(percentile(10)), f32::from(percentile(800)));
    if paper - ink < 8.0 {
        return; // a blank page: only noise to amplify
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 0..=255
    let tones: Vec<u8> = (0_u8..=255)
        .map(|tone| ((f32::from(tone) - ink) / (paper - ink) * 255.0).clamp(0.0, 255.0) as u8)
        .collect();
    for pixel in picture.pixels_mut() {
        pixel.0[0] = tones[usize::from(pixel.0[0])];
    }
}

#[cfg(test)]
mod tests {
    use image::{Rgb, RgbImage};
    use tempfile::TempDir;

    use super::*;

    /// A page whose left half is red and right half blue.
    fn page(dir: &TempDir, width: u32, height: u32) -> std::path::PathBuf {
        let path = dir.path().join("page.png");
        RgbImage::from_fn(width, height, |x, _| {
            Rgb(if x < width / 2 {
                [200, 0, 0]
            } else {
                [0, 0, 200]
            })
        })
        .save(&path)
        .unwrap();
        path
    }

    fn decoded(view: &View) -> RgbImage {
        image::load_from_memory(&view.jpeg).unwrap().into_rgb8()
    }

    #[test]
    fn a_page_is_scaled_down_and_a_detail_up_at_most_twice() {
        let dir = TempDir::new().unwrap();
        let path = page(&dir, 1000, 500);
        let size = |options: &ViewOptions| {
            let v = view(&path, options).unwrap();
            assert_eq!(decoded(&v).dimensions(), (v.width, v.height));
            (v.width, v.height)
        };
        let small = ViewOptions {
            max_side: 400,
            ..ViewOptions::default()
        };
        assert_eq!(size(&small), (400, 200));
        let detail = ViewOptions {
            region: Some("0,0,0.1,0.1".parse().unwrap()),
            ..ViewOptions::default()
        };
        assert_eq!(size(&detail), (200, 100));
    }

    #[test]
    fn the_region_picks_the_right_part() {
        let dir = TempDir::new().unwrap();
        let options = ViewOptions {
            region: Some("0.6,0,0.4,1".parse().unwrap()),
            ..ViewOptions::default()
        };
        let v = view(&page(&dir, 400, 200), &options).unwrap();
        let pixel = decoded(&v)[(5, 5)];
        assert!(pixel[2] > 150 && pixel[0] < 50, "{pixel:?}");
    }

    #[test]
    fn enhancing_separates_faded_ink_from_dark_paper() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("faded.png");
        GrayImage::from_fn(200, 200, |x, _| {
            image::Luma([if x < 20 { 110 } else { 140 }])
        })
        .save(&path)
        .unwrap();
        let options = ViewOptions {
            enhance: true,
            ..ViewOptions::default()
        };
        let picture = decoded(&view(&path, &options).unwrap());
        assert!(picture[(8, 100)][0] < 20 && picture[(200, 100)][0] > 235);
    }

    #[test]
    fn the_grid_changes_the_picture_but_not_its_size() {
        let dir = TempDir::new().unwrap();
        let path = page(&dir, 800, 600);
        let plain = view(&path, &ViewOptions::default()).unwrap();
        let options = ViewOptions {
            grid: true,
            ..ViewOptions::default()
        };
        let grid = view(&path, &options).unwrap();
        assert_eq!((plain.width, plain.height), (grid.width, grid.height));
        assert_ne!(plain.jpeg, grid.jpeg);
        // Even a sliver must not panic.
        let sliver = ViewOptions {
            region: Some("0.5,0.5,0.001,0.4".parse().unwrap()),
            ..options
        };
        view(&path, &sliver).unwrap();
    }

    #[test]
    fn errors_name_the_file() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("0012.jpg");
        let error = view(&missing, &ViewOptions::default()).unwrap_err();
        assert!(matches!(error, MediaError::Missing(_)));
        assert!(error.to_string().contains("0012.jpg"));

        let broken = dir.path().join("broken.jpg");
        std::fs::write(&broken, "<html>try again later</html>").unwrap();
        let error = view(&broken, &ViewOptions::default()).unwrap_err();
        assert!(error.to_string().contains("broken.jpg"), "{error}");
    }

    #[test]
    fn oversized_images_are_refused_before_decoding() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("bomb.png");
        GrayImage::new(MAX_SIDE_PIXELS + 1, 1).save(&path).unwrap();
        assert!(matches!(
            view(&path, &ViewOptions::default()),
            Err(MediaError::Decode { .. })
        ));
    }
}
