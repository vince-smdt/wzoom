//! Darkens the screen except for a circle around the mouse.

use std::ops::RangeInclusive;
use std::time::Duration;

use crate::config::FlashlightConfig;
use crate::glide::Glide;
use crate::renderer::Spotlight;
use crate::scaling::Scale;

/// In logical pixels.
pub const RADIUS_LIMITS: RangeInclusive<f64> = 10.0..=3000.0;

pub struct Flashlight {
    config: FlashlightConfig,
    on: bool,
    /// In logical pixels.
    radius: Glide,
}

impl Flashlight {
    pub fn new(config: FlashlightConfig) -> Self {
        Self {
            on: false,
            radius: Glide::new(config.radius, config.smoothing()),
            config,
        }
    }

    pub fn toggle(&mut self) {
        self.on = !self.on;
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Starts growing the circle for positive `scroll_steps` and shrinking it for negative.
    /// `advance` performs the change.
    pub fn resize(&mut self, scroll_steps: f64) {
        self.radius.scale_target(
            self.config.step.powf(scroll_steps),
            *RADIUS_LIMITS.start(),
            *RADIUS_LIMITS.end(),
        );
    }

    pub fn is_moving(&self) -> bool {
        self.radius.is_moving()
    }

    pub fn advance(&mut self, elapsed: Duration) {
        self.radius.advance(elapsed);
    }

    /// What to draw with the mouse at `center`, in physical pixels. `None` when turned off.
    pub fn spotlight(&self, center: [f64; 2], scale: Scale) -> Option<Spotlight> {
        self.on.then(|| Spotlight {
            center: center.map(|position| position as f32),
            radius: (self.radius.value() * scale.factor()) as f32,
            darkness: self.config.darkness as f32,
        })
    }
}
