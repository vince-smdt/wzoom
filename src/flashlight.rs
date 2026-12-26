//! Darkens the screen except for a circle around the mouse.

use std::ops::RangeInclusive;
use std::time::Duration;

use crate::config::FlashlightConfig;
use crate::glide::Glide;
use crate::renderer::FlashlightCircle;
use crate::scaling::Scale;
use crate::transition::Transition;

/// In logical pixels.
pub const RADIUS_LIMITS: RangeInclusive<f64> = 10.0..=3000.0;

/// The circle is outside the screen.
const CLOSED: f64 = 0.0;
/// The circle has its normal size.
const OPEN: f64 = 1.0;

pub struct Flashlight {
    config: FlashlightConfig,
    on: bool,
    /// In logical pixels.
    radius: Glide,
    /// The openness when the flashlight was last turned on or off.
    start_openness: f64,
    transition: Transition,
}

impl Flashlight {
    pub fn new(config: FlashlightConfig) -> Self {
        Self {
            on: false,
            radius: Glide::new(config.radius, config.smoothing),
            start_openness: CLOSED,
            transition: Transition::new(config.toggle),
            config,
        }
    }

    /// Starts opening or closing, from the current size.
    pub fn toggle(&mut self) {
        self.start_openness = self.openness();
        self.transition.restart();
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
        self.radius.is_moving() || self.transition.is_running()
    }

    pub fn advance(&mut self, elapsed: Duration) {
        self.radius.advance(elapsed);
        self.transition.advance(elapsed);
    }

    /// The current state between `CLOSED` and `OPEN`.
    fn openness(&self) -> f64 {
        let target = if self.on { OPEN } else { CLOSED };
        target + (self.start_openness - target) * self.transition.remaining()
    }

    /// What to draw with the mouse at `center`, in physical pixels. `None` when fully closed.
    pub fn circle(
        &self,
        center: [f64; 2],
        screen: [f64; 2],
        scale: Scale,
    ) -> Option<FlashlightCircle> {
        if !self.on && !self.transition.is_running() {
            return None;
        }
        let radius = self.radius.value() * scale.factor();
        let enlargement = (distance_to_farthest_corner(center, screen) / radius).max(1.0);
        Some(FlashlightCircle {
            center,
            radius: radius * enlargement.powf(OPEN - self.openness()),
            darkness: self.config.darkness,
        })
    }
}

fn distance_to_farthest_corner(position: [f64; 2], screen: [f64; 2]) -> f64 {
    let [x, y] = [0, 1].map(|axis| position[axis].max(screen[axis] - position[axis]));
    x.hypot(y)
}
