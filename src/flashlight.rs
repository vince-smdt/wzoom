//! Darkens the screen except for a circle around the mouse.

use std::ops::RangeInclusive;
use std::time::Duration;

use crate::config::FlashlightConfig;
use crate::glide::Glide;
use crate::renderer::Spotlight;
use crate::scaling::Scale;

/// In logical pixels.
pub const RADIUS_LIMITS: RangeInclusive<f64> = 10.0..=3000.0;

/// Higher values make opening and closing faster at the start and gentler at the end.
const EASING_POWER: i32 = 3;

/// The circle is outside the screen.
const CLOSED: f64 = 0.0;
/// The circle has its normal size.
const OPEN: f64 = 1.0;

pub struct Flashlight {
    config: FlashlightConfig,
    on: bool,
    /// In logical pixels.
    radius: Glide,
    /// The openness when the light was last turned on or off.
    start_openness: f64,
    /// Progress of opening or closing, from 0 to 1.
    progress: f64,
}

impl Flashlight {
    pub fn new(config: FlashlightConfig) -> Self {
        Self {
            on: false,
            radius: Glide::new(config.radius, config.smoothing),
            start_openness: CLOSED,
            progress: 1.0,
            config,
        }
    }

    /// Starts opening or closing, from the current size.
    pub fn toggle(&mut self) {
        self.start_openness = self.openness();
        self.progress = if self.config.toggle.is_zero() {
            1.0
        } else {
            0.0
        };
        self.on = !self.on;
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Starts shrinking the circle for positive `scroll_steps` and growing it for negative.
    /// `advance` performs the change.
    pub fn resize(&mut self, scroll_steps: f64) {
        self.radius.scale_target(
            self.config.step.powf(-scroll_steps),
            *RADIUS_LIMITS.start(),
            *RADIUS_LIMITS.end(),
        );
    }

    pub fn is_moving(&self) -> bool {
        self.radius.is_moving() || self.progress < 1.0
    }

    pub fn advance(&mut self, elapsed: Duration) {
        self.radius.advance(elapsed);

        if self.progress < 1.0 {
            let change = elapsed.div_duration_f64(self.config.toggle);
            self.progress = (self.progress + change).min(1.0);
        }
    }

    /// The current state between `CLOSED` and `OPEN`.
    fn openness(&self) -> f64 {
        let target = if self.on { OPEN } else { CLOSED };
        let remaining = (1.0 - self.progress).powi(EASING_POWER);
        target + (self.start_openness - target) * remaining
    }

    /// What to draw with the mouse at `center`, in physical pixels. `None` when fully closed.
    pub fn spotlight(&self, center: [f64; 2], screen: [f64; 2], scale: Scale) -> Option<Spotlight> {
        if !self.on && self.progress == 1.0 {
            return None;
        }
        let radius = self.radius.value() * scale.factor();
        let enlargement = (distance_to_farthest_corner(center, screen) / radius).max(1.0);
        Some(Spotlight {
            center: center.map(|position| position as f32),
            radius: (radius * enlargement.powf(OPEN - self.openness())) as f32,
            darkness: self.config.darkness as f32,
        })
    }
}

fn distance_to_farthest_corner(position: [f64; 2], screen: [f64; 2]) -> f64 {
    let [x, y] = [0, 1].map(|axis| position[axis].max(screen[axis] - position[axis]));
    x.hypot(y)
}
