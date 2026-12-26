//! Reads an encoded image (PNG, PPM, JPEG, WebP or GIF) from a file or stdin and decodes it to RGBA.

use std::fs;
use std::io::{self, Cursor, IsTerminal, Read};
use std::path::Path;

use anyhow::{Context, Result, bail};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, ImageResult, Limits, RgbaImage};

use crate::renderer::BACKGROUND;

/// Decodes the image in `file`, or from stdin without a file.
pub fn load(file: Option<&Path>) -> Result<RgbaImage> {
    let bytes = match file {
        Some(path) => {
            fs::read(path).with_context(|| format!("could not read {}", path.display()))?
        }
        None => read_stdin()?,
    };
    decode(&bytes)
}

/// Reads stdin to the end. Fails if no input is piped or redirected.
fn read_stdin() -> Result<Vec<u8>> {
    let mut stdin = io::stdin().lock();
    if stdin.is_terminal() {
        bail!("no image given");
    }

    let mut bytes = Vec::new();
    stdin
        .read_to_end(&mut bytes)
        .context("could not read the piped image")?;
    Ok(bytes)
}

/// Detects the format from the leading bytes, rotates photos upright and converts to solid 8-bit
/// RGBA.
fn decode(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.is_empty() {
        bail!("the image is empty");
    }
    let image = decode_upright(bytes).context("could not decode the image")?;
    let has_transparency = image.color().has_alpha();

    let mut image = image.into_rgba8();
    if has_transparency {
        fill_transparency(&mut image);
    }
    Ok(image)
}

/// Puts the image on the background color.
fn fill_transparency(image: &mut RgbaImage) {
    for pixel in image.pixels_mut() {
        let [red, green, blue, alpha] = pixel.0;
        let [r, g, b] = BACKGROUND.0;
        pixel.0 = [
            mix(r, red, alpha),
            mix(g, green, alpha),
            mix(b, blue, alpha),
            u8::MAX,
        ];
    }
}

/// Goes from `background` at alpha 0 to `color` at alpha 255.
fn mix(background: u8, color: u8, alpha: u8) -> u8 {
    let [background, color, alpha, max] = [background, color, alpha, u8::MAX].map(u32::from);
    let sum = color * alpha + background * (max - alpha);
    ((sum + max / 2) / max) as u8
}

/// Applies the rotation stored in the image. Unreadable rotations are ignored.
fn decode_upright(bytes: &[u8]) -> ImageResult<DynamicImage> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_decoder()?;
    Limits::default().reserve(decoder.total_bytes())?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);

    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

#[cfg(test)]
mod tests {
    use image::codecs::jpeg::JpegEncoder;
    use image::{ImageEncoder, ImageFormat, Rgb, RgbImage, Rgba};

    use super::*;

    /// Encodes an 8x8 orange image in the given format.
    fn encode_orange(format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        RgbImage::from_pixel(8, 8, Rgb([255, 128, 0]))
            .write_to(&mut bytes, format)
            .unwrap();
        bytes.into_inner()
    }

    #[test]
    fn decodes_png() {
        let image = decode(&encode_orange(ImageFormat::Png)).unwrap();

        assert_eq!(image.dimensions(), (8, 8));
        assert_eq!(image.get_pixel(4, 4).0, [255, 128, 0, 255]);
    }

    #[test]
    fn decodes_jpeg() {
        let image = decode(&encode_orange(ImageFormat::Jpeg)).unwrap();

        assert_eq!(image.dimensions(), (8, 8));
        // JPEG is lossy: compare each channel within a tolerance.
        let pixel = image.get_pixel(4, 4).0;
        for (actual, expected) in pixel.into_iter().zip([255, 128, 0, 255]) {
            assert!(
                actual.abs_diff(expected) <= 5,
                "unexpected color: {pixel:?}"
            );
        }
    }

    #[test]
    fn decodes_gif() {
        let image = decode(&encode_orange(ImageFormat::Gif)).unwrap();

        assert_eq!(image.dimensions(), (8, 8));
        assert_eq!(image.get_pixel(4, 4).0, [255, 128, 0, 255]);
    }

    #[test]
    fn decodes_webp() {
        let image = decode(&encode_orange(ImageFormat::WebP)).unwrap();

        assert_eq!(image.dimensions(), (8, 8));
        assert_eq!(image.get_pixel(4, 4).0, [255, 128, 0, 255]);
    }

    #[test]
    fn fills_transparent_parts_with_the_background() {
        let mut image = RgbaImage::new(3, 1);
        image.put_pixel(0, 0, Rgba([255, 0, 100, 255]));
        image.put_pixel(1, 0, Rgba([255, 0, 100, 51]));
        image.put_pixel(2, 0, Rgba([255, 0, 100, 0]));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, ImageFormat::Png).unwrap();

        let image = decode(&bytes.into_inner()).unwrap();

        // Alpha 51 is one fifth of the color and four fifths of the background.
        let expected = [[255, 0, 100, 255], [77, 26, 46, 255], [32, 32, 32, 255]];
        let actual: Vec<_> = image.pixels().map(|pixel| pixel.0).collect();
        assert_eq!(actual, expected);
    }

    /// Encodes a 32x16 JPEG, white on the left and black on the right, with the given metadata.
    fn encode_photo(exif: Vec<u8>) -> Vec<u8> {
        let photo = RgbImage::from_fn(32, 16, |x, _| Rgb([if x < 16 { 255 } else { 0 }; 3]));
        let mut bytes = Vec::new();
        let mut encoder = JpegEncoder::new(&mut bytes);
        encoder.set_exif_metadata(exif).unwrap();
        encoder.encode_image(&photo).unwrap();
        bytes
    }

    #[test]
    fn rotates_photos_upright() {
        // One tag, the orientation (0x0112), with the value 6: turn right by 90 degrees.
        let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let image = decode(&encode_photo(exif.to_vec())).unwrap();

        assert_eq!(image.dimensions(), (16, 32));
        assert!(image.get_pixel(8, 4).0[0] > 250);
        assert!(image.get_pixel(8, 28).0[0] < 5);
    }

    #[test]
    fn ignores_damaged_metadata() {
        let image = decode(&encode_photo(b"damaged".to_vec())).unwrap();

        assert_eq!(image.dimensions(), (32, 16));
    }

    #[test]
    fn decodes_ppm_with_colors_in_order() {
        // 2x1 image: red, blue.
        let ppm = b"P6\n2 1\n255\n\xff\x00\x00\x00\x00\xff";
        let image = decode(ppm).unwrap();

        assert_eq!(image.dimensions(), (2, 1));
        assert_eq!(image.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(1, 0).0, [0, 0, 255, 255]);
    }

    #[test]
    fn rejects_empty_and_invalid_input() {
        assert!(decode(b"").is_err());
        assert!(decode(b"not an image").is_err());
    }
}
