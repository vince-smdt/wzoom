//! Finds fonts with Fontconfig and turns text into images.

use std::ffi::CString;
use std::fs;
use std::ops::RangeInclusive;

use ab_glyph::{Font as _, FontVec, PxScale, ScaleFont, point};
use anyhow::{Context, Result};
use fontconfig::{FC_FAMILY, Fontconfig, ObjectSet, Pattern, list_fonts};

/// Font sizes in pixels.
pub const SIZE_LIMITS: RangeInclusive<f32> = 6.0..=200.0;

/// Names that Fontconfig always replaces with an installed font.
const GENERIC_FAMILIES: [&str; 6] = [
    "monospace",
    "mono",
    "sans-serif",
    "sans",
    "serif",
    "system-ui",
];

/// Fontconfig puts the number of a variable font's style in the upper bits.
const FACE_INDEX_BITS: i32 = 0xFFFF;

pub struct Font {
    font: FontVec,
}

/// One line of text without colors.
pub struct TextImage {
    pub width: u32,
    pub height: u32,
    /// How much of each pixel is covered by text, from 0 to 255, row by row.
    pub coverage: Vec<u8>,
}

impl Font {
    /// Loads the font that Fontconfig picks for `family`. Prints a warning if `family` is not
    /// installed.
    pub fn load(family: &str) -> Result<Self> {
        let fontconfig = Fontconfig::new().context("could not start Fontconfig")?;
        let found = fontconfig
            .find(family, None)
            .with_context(|| format!("could not find the font `{family}`"))?;
        if !is_generic(family) && !is_installed(&fontconfig, family)? {
            eprintln!(
                "Warning: the font `{family}` is not installed, using `{}`",
                found.name
            );
        }

        let path = found.path.display();
        let data = fs::read(&found.path).with_context(|| format!("could not read {path}"))?;
        let face_index = found.index.unwrap_or(0) & FACE_INDEX_BITS;
        let font = FontVec::try_from_vec_and_index(data, face_index as u32)
            .with_context(|| format!("could not load the font {path}"))?;
        Ok(Self { font })
    }

    /// Draws one line of text, with `size` in pixels.
    pub fn draw(&self, text: &str, size: f32) -> TextImage {
        let font = self.font.as_scaled(self.scale(size));
        let mut glyphs = Vec::new();
        let mut x = 0.0;
        for character in text.chars() {
            let mut glyph = font.scaled_glyph(character);
            glyph.position = point(x, font.ascent());
            x += font.h_advance(glyph.id);
            glyphs.push(glyph);
        }

        let mut image = TextImage::empty(x.ceil() as u32, font.height().ceil() as u32);
        for outline in glyphs
            .into_iter()
            .filter_map(|glyph| font.outline_glyph(glyph))
        {
            let corner = outline.px_bounds().min;
            outline.draw(|x, y, coverage| {
                image.add(
                    corner.x as i32 + x as i32,
                    corner.y as i32 + y as i32,
                    coverage,
                );
            });
        }
        image
    }

    /// Converts a font size to the line height that `ab_glyph` expects.
    fn scale(&self, size: f32) -> PxScale {
        let units_per_size = self
            .font
            .units_per_em()
            .unwrap_or(self.font.height_unscaled());
        PxScale::from(size * self.font.height_unscaled() / units_per_size)
    }
}

impl TextImage {
    fn empty(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            coverage: vec![0; (width * height) as usize],
        }
    }

    /// Adds to the pixel at `x`, `y`. Does nothing outside the image.
    fn add(&mut self, x: i32, y: i32, coverage: f32) {
        if (0..self.width as i32).contains(&x) && (0..self.height as i32).contains(&y) {
            let pixel = &mut self.coverage[y as usize * self.width as usize + x as usize];
            *pixel = pixel.saturating_add((coverage * 255.0).round() as u8);
        }
    }
}

fn is_generic(family: &str) -> bool {
    GENERIC_FAMILIES
        .iter()
        .any(|generic| generic.eq_ignore_ascii_case(family))
}

fn is_installed(fontconfig: &Fontconfig, family: &str) -> Result<bool> {
    let mut pattern = Pattern::new(fontconfig)?;
    pattern.add_string(FC_FAMILY, &CString::new(family)?)?;
    let mut properties = ObjectSet::new(fontconfig)?;
    properties.add(FC_FAMILY)?;
    let fonts = list_fonts(&pattern, Some(&properties))?;
    Ok(fonts.iter().next().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font() -> Font {
        Font::load("monospace").unwrap()
    }

    #[test]
    fn draws_visible_text() {
        let image = font().draw("#1e1e2e", 24.0);

        assert_eq!(image.coverage.len() as u32, image.width * image.height);
        assert!(image.coverage.iter().any(|&coverage| coverage > 200));
    }

    #[test]
    fn spaces_are_empty() {
        let image = font().draw("   ", 24.0);

        assert!(image.width > 0);
        assert!(image.coverage.iter().all(|&coverage| coverage == 0));
    }

    #[test]
    fn empty_text_has_no_width() {
        assert_eq!(font().draw("", 24.0).width, 0);
    }

    #[test]
    fn image_grows_with_the_text_and_the_size() {
        let font = font();
        let short = font.draw("#1e", 20.0);
        let long = font.draw("#1e1e2e", 20.0);
        let large = font.draw("#1e", 40.0);

        assert!(long.width > short.width);
        assert_eq!(long.height, short.height);
        assert!(large.width.abs_diff(2 * short.width) <= 1);
        assert!(large.height.abs_diff(2 * short.height) <= 1);
    }

    #[test]
    fn recognizes_missing_fonts() {
        let fontconfig = Fontconfig::new().unwrap();
        let installed = fontconfig.find("monospace", None).unwrap().name;

        assert!(is_installed(&fontconfig, "wzoom no such font").is_ok_and(|found| !found));
        assert!(Font::load("wzoom no such font").is_ok());
        assert!(is_generic("Monospace"));
        assert!(!is_generic(&installed));
    }
}
