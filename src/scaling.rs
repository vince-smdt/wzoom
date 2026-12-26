//! Converts between logical and physical pixels.

const UNITS_PER_SCALE_1: u32 = 120;

/// Physical pixels per logical pixel, in units of 1/120.
#[derive(Clone, Copy)]
pub struct Scale(u32);

impl Default for Scale {
    fn default() -> Self {
        Self(UNITS_PER_SCALE_1)
    }
}

impl Scale {
    /// Takes the scale in units of 1/120.
    pub fn from_units(units: u32) -> Self {
        Self(units)
    }

    /// Converts a logical position to physical pixels.
    pub fn position_to_physical(self, logical: (f64, f64)) -> [f64; 2] {
        [logical.0 * self.factor(), logical.1 * self.factor()]
    }

    /// Physical pixels per logical pixel.
    pub fn factor(self) -> f64 {
        f64::from(self.0) / f64::from(UNITS_PER_SCALE_1)
    }

    /// Converts a logical length to physical pixels, rounding half up.
    pub fn to_physical(self, logical: u32) -> u32 {
        (logical * self.0 + UNITS_PER_SCALE_1 / 2) / UNITS_PER_SCALE_1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_logical_to_physical() {
        assert_eq!(Scale::default().to_physical(2560), 2560);
        assert_eq!(Scale(180).to_physical(2560), 3840);
        assert_eq!(Scale(180).to_physical(1440), 2160);
    }

    #[test]
    fn converts_positions() {
        assert_eq!(
            Scale(180).position_to_physical((100.0, 50.5)),
            [150.0, 75.75]
        );
    }

    #[test]
    fn rounds_half_up() {
        assert_eq!(Scale(180).to_physical(3), 5);
        assert_eq!(Scale(150).to_physical(3), 4);
    }
}
