//! Reacts to the mouse and keys, and decides what to draw. Positions are `[x, y]` in physical
//! pixels.

use std::time::Duration;

use crate::config::{FlashlightConfig, ZoomConfig};
use crate::flashlight::Flashlight;
use crate::renderer::Scene;
use crate::scaling::Scale;
use crate::view::View;

pub struct Viewer {
    view: View,
    flashlight: Flashlight,
    /// Set once the mouse is over the overlay.
    mouse_position: Option<[f64; 2]>,
    dragging: bool,
    ctrl_held: bool,
}

impl Viewer {
    pub fn new(image: [u32; 2], zoom: ZoomConfig, flashlight: FlashlightConfig) -> Self {
        Self {
            view: View::new(image, zoom),
            flashlight: Flashlight::new(flashlight),
            mouse_position: None,
            dragging: false,
            ctrl_held: false,
        }
    }

    pub fn set_screen(&mut self, screen: [u32; 2]) {
        self.view.set_screen(screen);
    }

    pub fn set_dragging(&mut self, dragging: bool) {
        self.dragging = dragging;
    }

    pub fn set_ctrl_held(&mut self, held: bool) {
        self.ctrl_held = held;
    }

    pub fn toggle_flashlight(&mut self) {
        self.flashlight.toggle();
    }

    /// Moves the flashlight, and the image if it is being dragged. Returns whether a redraw is
    /// needed.
    pub fn mouse_moved(&mut self, position: [f64; 2]) -> bool {
        let previous = self.mouse_position.replace(position);
        if self.dragging
            && let Some(previous) = previous
        {
            self.view
                .pan([0, 1].map(|axis| position[axis] - previous[axis]));
        }
        self.dragging || self.flashlight.is_on()
    }

    /// Zooms at the mouse, or resizes the flashlight if it is on and Ctrl is held. Scrolling up
    /// gives positive `steps`.
    pub fn scrolled(&mut self, steps: f64) {
        if self.ctrl_held && self.flashlight.is_on() {
            self.flashlight.resize(steps);
        } else if let Some(position) = self.mouse_position {
            self.view.zoom_at(position, steps);
        }
    }

    pub fn is_moving(&self) -> bool {
        self.view.is_moving() || self.flashlight.is_moving()
    }

    /// Moves the animations by the amount due after `elapsed`.
    pub fn advance(&mut self, elapsed: Duration) {
        self.view.advance(elapsed);
        self.flashlight.advance(elapsed);
    }

    pub fn scene(&self, scale: Scale) -> Scene {
        Scene {
            image: self.view.image_rect(),
            flashlight: self
                .mouse_position
                .and_then(|center| self.flashlight.spotlight(center, scale)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A viewer for a 1000x1000 screenshot, with the mouse in the middle.
    fn viewer() -> Viewer {
        let mut viewer = Viewer::new(
            [1000, 1000],
            ZoomConfig::default(),
            FlashlightConfig::default(),
        );
        viewer.set_screen([1000, 1000]);
        viewer.mouse_moved([500.0, 500.0]);
        viewer
    }

    fn scroll(viewer: &mut Viewer, steps: f64) {
        viewer.scrolled(steps);
        viewer.advance(Duration::from_secs(10));
    }

    fn image_width(viewer: &Viewer) -> f32 {
        viewer.scene(Scale::default()).image.size[0]
    }

    fn image_left(viewer: &Viewer) -> f32 {
        viewer.scene(Scale::default()).image.top_left[0]
    }

    fn flashlight_radius(viewer: &Viewer) -> f32 {
        let scene = viewer.scene(Scale::default());
        scene.flashlight.expect("the flashlight is off").radius
    }

    #[test]
    fn scroll_zooms() {
        let mut viewer = viewer();
        viewer.toggle_flashlight();

        scroll(&mut viewer, 1.0);

        assert_eq!(image_width(&viewer), 1.25);
        assert_eq!(flashlight_radius(&viewer), 150.0);
    }

    #[test]
    fn ctrl_scroll_resizes_the_flashlight() {
        let mut viewer = viewer();
        viewer.toggle_flashlight();
        viewer.set_ctrl_held(true);

        scroll(&mut viewer, 1.0);

        assert_eq!(image_width(&viewer), 1.0);
        assert_eq!(flashlight_radius(&viewer), 187.5);
    }

    #[test]
    fn ctrl_scroll_zooms_while_the_flashlight_is_off() {
        let mut viewer = viewer();
        viewer.set_ctrl_held(true);

        scroll(&mut viewer, 1.0);
        viewer.toggle_flashlight();

        assert_eq!(image_width(&viewer), 1.25);
        assert_eq!(flashlight_radius(&viewer), 150.0);
    }

    #[test]
    fn mouse_drags_the_image_only_while_dragging() {
        let mut viewer = viewer();
        scroll(&mut viewer, 3.0);
        let start = image_left(&viewer);

        assert!(!viewer.mouse_moved([600.0, 500.0]));
        assert_eq!(image_left(&viewer), start);

        viewer.set_dragging(true);
        assert!(viewer.mouse_moved([700.0, 500.0]));
        assert!((image_left(&viewer) - (start + 0.1)).abs() < 1e-6);

        viewer.set_dragging(false);
        assert!(!viewer.mouse_moved([500.0, 500.0]));
        assert!((image_left(&viewer) - (start + 0.1)).abs() < 1e-6);
    }

    #[test]
    fn flashlight_follows_the_mouse() {
        let mut viewer = viewer();
        assert!(viewer.scene(Scale::default()).flashlight.is_none());

        viewer.toggle_flashlight();
        assert!(viewer.mouse_moved([200.0, 300.0]));

        let flashlight = viewer.scene(Scale::default()).flashlight.unwrap();
        assert_eq!(flashlight.center, [200.0, 300.0]);
    }
}
