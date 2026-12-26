//! Darkens the screen except for a circle around the mouse.

use crate::config::FlashlightConfig;
use crate::renderer::Spotlight;
use crate::scaling::Scale;

pub struct Flashlight {
    config: FlashlightConfig,
    on: bool,
}

impl Flashlight {
    pub fn new(config: FlashlightConfig) -> Self {
        Self { config, on: false }
    }

    pub fn toggle(&mut self) {
        self.on = !self.on;
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// What to draw with the mouse at `center`, in physical pixels. `None` when turned off.
    pub fn spotlight(&self, center: [f64; 2], scale: Scale) -> Option<Spotlight> {
        self.on.then(|| Spotlight {
            center: center.map(|position| position as f32),
            radius: (self.config.radius * scale.factor()) as f32,
            darkness: self.config.darkness as f32,
        })
    }
}
