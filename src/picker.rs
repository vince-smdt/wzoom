//! The color picker's state, and the label next to the mouse that shows the color.

use std::time::Duration;

use anyhow::Result;
use image::{Rgb, Rgba, RgbaImage};

use crate::config::PickerConfig;
use crate::scaling::Scale;
use crate::text::{Font, TextImage};

const COPIED_TEXT: &str = "Copied";
const COPIED_DURATION: Duration = Duration::from_secs(1);

const BOX_COLOR: Rgb<u8> = Rgb([24, 24, 24]);
const BORDER_COLOR: Rgb<u8> = Rgb([128, 128, 128]);
const TEXT_COLOR: Rgb<u8> = Rgb([255, 255, 255]);

/// Space around the swatch and the text, as a fraction of the font size.
const PADDING_RATIO: f32 = 0.5;
/// In logical pixels.
const BORDER_WIDTH: u32 = 1;
/// Distance between the outlined pixel and the label, in logical pixels.
const DISTANCE_FROM_PIXEL: f64 = 14.0;

pub struct Picker {
    config: PickerConfig,
    on: bool,
    /// Loaded when the picker is first turned on.
    font: Option<Font>,
    copied: Option<Copied>,
}

/// The color copied last, while the label shows it.
struct Copied {
    color: Rgb<u8>,
    time_left: Duration,
}

impl Picker {
    pub fn new(config: PickerConfig) -> Self {
        Self {
            config,
            on: false,
            font: None,
            copied: None,
        }
    }

    pub fn toggle(&mut self) -> Result<()> {
        if self.font.is_none() {
            self.font = Some(Font::load(&self.config.font)?);
        }
        self.on = !self.on;
        self.copied = None;
        Ok(())
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Makes the label show that `color` was copied, for a short time.
    pub fn show_copied(&mut self, color: Rgb<u8>) {
        self.copied = Some(Copied {
            color,
            time_left: COPIED_DURATION,
        });
    }

    pub fn is_moving(&self) -> bool {
        self.copied.is_some()
    }

    pub fn advance(&mut self, elapsed: Duration) {
        self.copied = self.copied.take().and_then(|copied| {
            let time_left = copied.time_left.checked_sub(elapsed)?;
            Some(Copied {
                time_left,
                ..copied
            })
        });
    }

    /// Draws the label for the color under the mouse, or for the color that was just copied.
    /// `None` when turned off, or when there is no color to show.
    pub fn label(&self, color_under_mouse: Option<Rgb<u8>>, scale: Scale) -> Option<RgbaImage> {
        let font = self.font.as_ref().filter(|_| self.on)?;
        let size = self.config.font_size * scale.factor() as f32;
        let (color, text) = match &self.copied {
            Some(copied) => (copied.color, COPIED_TEXT.to_string()),
            None => (color_under_mouse?, hex(color_under_mouse?)),
        };
        let text_width = font.draw(&hex(color), size).width;
        let text = font.draw(&text, size);
        let border = scale.to_physical(BORDER_WIDTH);
        let padding = (size * PADDING_RATIO).round() as u32;
        Some(draw_label(color, &text, text_width, border, padding))
    }
}

/// Formats a color such as `#1e1e2e`.
pub fn hex(Rgb([red, green, blue]): Rgb<u8>) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// Draws a box with a color swatch on the left and text on the right.
fn draw_label(
    color: Rgb<u8>,
    text: &TextImage,
    min_text_width: u32,
    border: u32,
    padding: u32,
) -> RgbaImage {
    let swatch_size = text.height;
    let text_left = padding + swatch_size + padding;
    let width = text_left + text.width.max(min_text_width) + padding;
    let height = padding + text.height + padding;

    let mut label = RgbaImage::new(width, height);
    fill_bordered(&mut label, [0, 0], [width, height], border, BOX_COLOR);
    let swatch = [swatch_size, swatch_size];
    fill_bordered(&mut label, [padding, padding], swatch, border, color);
    for (index, &coverage) in (0..).zip(&text.coverage) {
        let (x, y) = (index % text.width, index / text.width);
        let pixel = opaque(mix(BOX_COLOR, TEXT_COLOR, coverage));
        label.put_pixel(text_left + x, padding + y, pixel);
    }
    label
}

fn fill_bordered(
    image: &mut RgbaImage,
    [left, top]: [u32; 2],
    [width, height]: [u32; 2],
    border: u32,
    color: Rgb<u8>,
) {
    for y in 0..height {
        for x in 0..width {
            let from_edge = x.min(y).min(width - 1 - x).min(height - 1 - y);
            let color = if from_edge < border {
                BORDER_COLOR
            } else {
                color
            };
            image.put_pixel(left + x, top + y, opaque(color));
        }
    }
}

/// Blends from `background` to `foreground` as `coverage` goes from 0 to 255.
fn mix(background: Rgb<u8>, foreground: Rgb<u8>, coverage: u8) -> Rgb<u8> {
    let coverage = u32::from(coverage);
    Rgb([0, 1, 2].map(|channel| {
        let from = u32::from(background[channel]) * (255 - coverage);
        let to = u32::from(foreground[channel]) * coverage;
        ((from + to) / 255) as u8
    }))
}

fn opaque(Rgb([red, green, blue]): Rgb<u8>) -> Rgba<u8> {
    Rgba([red, green, blue, 255])
}

/// Finds the top left corner of a label next to the image pixel at `center`: at the bottom right,
/// or on the opposite side where the screen ends.
pub fn label_position(
    label: [u32; 2],
    center: [f64; 2],
    pixel_size: f64,
    screen: [f64; 2],
    scale: Scale,
) -> [f64; 2] {
    let distance = pixel_size / 2.0 + DISTANCE_FROM_PIXEL * scale.factor();
    [0, 1].map(|axis| {
        let length = f64::from(label[axis]);
        let last_fit = (screen[axis] - length).max(0.0);
        let after = center[axis] + distance;
        let before = center[axis] - distance - length;
        let position = if after > last_fit && before >= 0.0 {
            before
        } else {
            after
        };
        position.clamp(0.0, last_fit).round()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLOR: Rgb<u8> = Rgb([0x1e, 0x0a, 0xff]);
    const LABEL: [u32; 2] = [100, 40];
    const SCREEN: [f64; 2] = [1000.0, 800.0];

    fn picker() -> Picker {
        let mut picker = Picker::new(PickerConfig::default());
        picker.toggle().unwrap();
        picker
    }

    fn position(center: [f64; 2], pixel_size: f64) -> [f64; 2] {
        label_position(LABEL, center, pixel_size, SCREEN, Scale::default())
    }

    #[test]
    fn label_shows_the_color() {
        let label = picker().label(Some(COLOR), Scale::default()).unwrap();

        assert!(label.pixels().any(|&pixel| pixel == opaque(COLOR)));
    }

    #[test]
    fn no_label_when_off_or_outside_the_image() {
        let mut picker = picker();
        assert!(picker.label(None, Scale::default()).is_none());

        picker.toggle().unwrap();
        assert!(picker.label(Some(COLOR), Scale::default()).is_none());
    }

    #[test]
    fn shows_copied_for_a_short_time() {
        let mut picker = picker();
        let scale = Scale::default();
        let normal = picker.label(Some(COLOR), scale);

        picker.show_copied(COLOR);
        assert!(picker.is_moving());
        assert_ne!(picker.label(Some(COLOR), scale), normal);

        picker.advance(COPIED_DURATION / 2);
        assert!(picker.is_moving());

        picker.advance(COPIED_DURATION);
        assert!(!picker.is_moving());
        assert_eq!(picker.label(Some(COLOR), scale), normal);
    }

    #[test]
    fn label_is_at_the_bottom_right() {
        assert_eq!(position([500.0, 400.0], 0.0), [514.0, 414.0]);
        assert_eq!(position([500.0, 400.0], 60.0), [544.0, 444.0]);
    }

    #[test]
    fn label_switches_sides_at_the_screen_edges() {
        assert_eq!(position([950.0, 400.0], 0.0), [836.0, 414.0]);
        assert_eq!(position([500.0, 790.0], 0.0), [514.0, 736.0]);
    }

    #[test]
    fn label_stays_on_screen_next_to_a_huge_pixel() {
        assert_eq!(position([500.0, 400.0], 2000.0), [900.0, 760.0]);
    }
}
