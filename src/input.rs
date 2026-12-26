//! Reads an encoded image (PNG, PPM or JPEG) from stdin and decodes it to RGBA.

use std::io::{self, IsTerminal, Read};

use anyhow::{Context, Result, bail};
use image::RgbaImage;

/// Reads stdin to the end and decodes the bytes. Fails if no input is piped or redirected.
pub fn load_from_stdin() -> Result<RgbaImage> {
    let mut stdin = io::stdin().lock();
    if stdin.is_terminal() {
        bail!("no image given");
    }

    let mut bytes = Vec::new();
    stdin
        .read_to_end(&mut bytes)
        .context("could not read the piped image")?;
    decode(&bytes)
}

/// Detects the format from the leading bytes and converts to 8-bit RGBA.
fn decode(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.is_empty() {
        bail!("the image is empty");
    }
    let image = image::load_from_memory(bytes).context("could not decode the image")?;
    Ok(image.into_rgba8())
}

#[cfg(test)]
mod tests {
    use image::{ImageFormat, Rgb, RgbImage};

    use super::*;

    /// Encodes an 8x8 orange image in the given format.
    fn encode_orange(format: ImageFormat) -> Vec<u8> {
        let mut bytes = io::Cursor::new(Vec::new());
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
