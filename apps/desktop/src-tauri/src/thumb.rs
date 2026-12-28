//! Upright pictures of photos: small ones for the list, and full ones for the photo window.
use anyhow::Result;
use base64::{engine::general_purpose::STANDARD, Engine};
use geosetter_core::exif;
use image::{
    codecs::jpeg::JpegEncoder, metadata::Orientation, DynamicImage, GenericImageView, ImageDecoder,
    ImageEncoder, ImageReader,
};
use std::io::{BufRead, Cursor, Seek};
use std::path::Path;

/// Longest side in pixels; enough for a sharp thumbnail on a high-density screen.
const SIZE: u32 = 320;

struct Picture {
    image: DynamicImage,
    profile: Option<Vec<u8>>,
}

fn decode<R: BufRead + Seek>(reader: ImageReader<R>) -> Option<Picture> {
    let mut decoder = reader.with_guessed_format().ok()?.into_decoder().ok()?;
    // Decoding converts to RGB, so a CMYK or grey profile no longer applies.
    let profile = decoder.icc_profile().ok().flatten();
    let profile = profile.filter(|p| p.get(16..20) == Some(b"RGB "));
    let image = DynamicImage::from_decoder(decoder).ok()?;
    Some(Picture { image, profile })
}

fn decode_base64(data: &str) -> Option<Picture> {
    decode(ImageReader::new(Cursor::new(STANDARD.decode(data).ok()?)))
}

/// A small JPEG of the photo as base64, or `None` if nothing in it can be shown.
pub fn jpeg(tool: &str, photo: &Path) -> Result<Option<String>> {
    let small = exif::thumbnail(tool, photo)?;
    let mut found = small.jpeg.as_deref().and_then(decode_base64);
    // Edited or exported photos and many RAW files have no thumbnail, so use larger images.
    if found.is_none() {
        found = ImageReader::open(photo).ok().and_then(decode);
    }
    for tag in ["PreviewImage", "JpgFromRaw", "OtherImage"] {
        if found.is_none() {
            found = exif::embedded(tool, photo, tag)?
                .and_then(|jpeg| decode(ImageReader::new(Cursor::new(jpeg))));
        }
    }
    let Some(Picture { mut image, profile }) = found else {
        return Ok(None);
    };
    if let Some(size) = small.size {
        image = without_bars(image, size);
    }
    if image.width().max(image.height()) > SIZE {
        image = image.thumbnail(SIZE, SIZE);
    }
    turn(&mut image, small.orientation, small.size);
    Ok(Some(STANDARD.encode(encode(&image, profile, 85)?)))
}

/// A JPEG with all the detail that can be shown, or `None` if there is nothing to show.
/// A window cannot show TIFF, so that is converted. RAW files give the largest JPEG inside them.
pub fn full(tool: &str, photo: &Path) -> Result<Option<Vec<u8>>> {
    let ext = photo.extension().and_then(|e| e.to_str()).unwrap_or("");
    if ["tif", "tiff"].iter().any(|t| ext.eq_ignore_ascii_case(t)) {
        if let Some(Picture { mut image, profile }) = ImageReader::open(photo).ok().and_then(decode)
        {
            let about = exif::thumbnail(tool, photo)?;
            turn(&mut image, about.orientation, about.size);
            return encode(&image, profile, 95).map(Some);
        }
    }
    exif::preview(tool, photo)
}

fn encode(image: &DynamicImage, profile: Option<Vec<u8>>, quality: u8) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, quality);
    if let Some(profile) = profile {
        // Colours are slightly off without it, which is better than no preview.
        let _ = encoder.set_icc_profile(profile);
    }
    image.to_rgb8().write_with_encoder(encoder)?;
    Ok(out)
}

/// Many cameras pad the embedded thumbnail with black bars to 4:3. Cuts them off, but only
/// where they really are black, because the stored photo size is not always right.
fn without_bars(image: DynamicImage, (width, height): (f64, f64)) -> DynamicImage {
    let (w, h) = image.dimensions();
    let wide = width / height > f64::from(w) / f64::from(h);
    let bar = if wide {
        (f64::from(h) - f64::from(w) * height / width) / 2.0
    } else {
        (f64::from(w) - f64::from(h) * width / height) / 2.0
    };
    // A bar's innermost pixels blend with the photo, so they are not looked at.
    let clear = bar.floor() as u32;
    if clear < 2 {
        return image;
    }
    let side = if wide { h } else { w };
    let black = image.to_rgb8().enumerate_pixels().all(|(x, y, p)| {
        let at = if wide { y } else { x };
        let inside = at >= clear - 1 && at < side - (clear - 1);
        inside || p.0.iter().all(|&c| c < 40)
    });
    let bar = bar.ceil() as u32;
    match (black, wide) {
        (false, _) => image,
        (true, true) => image.crop_imm(0, bar, w, h - 2 * bar),
        (true, false) => image.crop_imm(bar, 0, w - 2 * bar, h),
    }
}

/// Turns the image upright, unless the program that embedded it already did.
fn turn(image: &mut DynamicImage, orientation: Option<u8>, size: Option<(f64, f64)>) {
    let sideways = matches!(orientation, Some(5..=8));
    let turned = size.is_some_and(|(w, h)| {
        (w > h && image.width() < image.height()) || (w < h && image.width() > image.height())
    });
    if sideways && turned {
        return;
    }
    if let Some(o) = orientation.and_then(Orientation::from_exif) {
        image.apply_orientation(o);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    /// A 160x120 thumbnail with black bars of the given height.
    fn padded(bar: u32) -> DynamicImage {
        let pixel = |_, y| Rgb([if y < bar || y >= 120 - bar { 0 } else { 200 }; 3]);
        RgbImage::from_fn(160, 120, pixel).into()
    }

    #[test]
    fn cuts_off_black_bars_only() {
        let size = |bar, photo| without_bars(padded(bar), photo).dimensions();
        assert_eq!(size(7, (6000.0, 4000.0)), (160, 106));
        assert_eq!(size(0, (6000.0, 4000.0)), (160, 120));
        assert_eq!(size(7, (4000.0, 3000.0)), (160, 120));
    }

    #[test]
    fn turns_upright_once() {
        let size = |orientation, photo| {
            let mut image = padded(0);
            turn(&mut image, orientation, Some(photo));
            image.dimensions()
        };
        assert_eq!(size(Some(6), (4000.0, 3000.0)), (120, 160));
        assert_eq!(size(Some(6), (3000.0, 4000.0)), (160, 120));
        assert_eq!(size(Some(1), (4000.0, 3000.0)), (160, 120));
        assert_eq!(size(None, (4000.0, 3000.0)), (160, 120));
    }

    /// Needs ExifTool on the PATH.
    #[test]
    fn shows_a_tiff_in_full_size() {
        let file = std::env::temp_dir().join(format!("geosetter-full-{}.tif", std::process::id()));
        RgbImage::new(1500, 1000).save(&file).unwrap();
        let found = full("exiftool", &file).unwrap().unwrap();
        std::fs::remove_file(&file).unwrap();
        let shown = decode(ImageReader::new(Cursor::new(found))).unwrap();
        assert_eq!(shown.image.dimensions(), (1500, 1000));
    }

    /// Needs ExifTool on the PATH.
    #[test]
    fn shows_photos_without_an_embedded_thumbnail() {
        let file = std::env::temp_dir().join(format!("geosetter-plain-{}.jpg", std::process::id()));
        RgbImage::new(1500, 1000).save(&file).unwrap();
        let found = jpeg("exiftool", &file).unwrap().unwrap();
        std::fs::remove_file(&file).unwrap();
        assert_eq!(
            decode_base64(&found).unwrap().image.dimensions(),
            (320, 213)
        );
    }
}
