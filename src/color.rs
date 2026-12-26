//! Blends colors.

use image::Rgb;

/// Goes from `background` at amount 0 to `foreground` at amount 255.
pub fn mix(background: Rgb<u8>, foreground: Rgb<u8>, amount: u8) -> Rgb<u8> {
    let [amount, max] = [amount, u8::MAX].map(u32::from);
    Rgb([0, 1, 2].map(|channel| {
        let from = u32::from(background[channel]) * (max - amount);
        let to = u32::from(foreground[channel]) * amount;
        ((from + to + max / 2) / max) as u8
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_from_background_to_foreground() {
        let [background, foreground] = [Rgb([32, 32, 32]), Rgb([255, 0, 100])];

        assert_eq!(mix(background, foreground, 0), background);
        assert_eq!(mix(background, foreground, 51), Rgb([77, 26, 46]));
        assert_eq!(mix(background, foreground, 255), foreground);
    }
}
