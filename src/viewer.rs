//! Reacts to the mouse and keys, and decides what to draw. Positions are `[x, y]` in physical
//! pixels.

use std::time::Duration;

use image::RgbaImage;

use crate::config::{FlashlightConfig, ZoomConfig};
use crate::flashlight::Flashlight;
use crate::renderer::{Crosshair, Scene};
use crate::scaling::Scale;
use crate::view::View;

/// Moving farther than this with the button held is a drag instead of a click.
const MAX_CLICK_DISTANCE: f64 = 6.0;

pub struct Viewer {
    image: RgbaImage,
    view: View,
    flashlight: Flashlight,
    picker_on: bool,
    /// Set once the mouse is over the overlay.
    mouse_position: Option<[f64; 2]>,
    /// Set while the left button is held.
    press: Option<Press>,
    ctrl_held: bool,
}

struct Press {
    start: [f64; 2],
    is_drag: bool,
}

impl Viewer {
    pub fn new(image: RgbaImage, zoom: ZoomConfig, flashlight: FlashlightConfig) -> Self {
        Self {
            view: View::new([image.width(), image.height()], zoom),
            image,
            picker_on: false,
            flashlight: Flashlight::new(flashlight),
            mouse_position: None,
            press: None,
            ctrl_held: false,
        }
    }

    pub fn set_screen(&mut self, screen: [u32; 2]) {
        self.view.set_screen(screen);
    }

    pub fn button_pressed(&mut self) {
        self.press = self.mouse_position.map(|start| Press {
            start,
            is_drag: false,
        });
    }

    /// Returns the color to copy, such as `#1e1e2e`, if this was a click with the picker on.
    pub fn button_released(&mut self) -> Option<String> {
        let was_click = self.press.take().is_some_and(|press| !press.is_drag);
        if was_click && self.picker_on {
            self.color_under_mouse()
        } else {
            None
        }
    }

    pub fn mouse_left(&mut self) {
        self.press = None;
    }

    pub fn set_ctrl_held(&mut self, held: bool) {
        self.ctrl_held = held;
    }

    pub fn toggle_flashlight(&mut self) {
        self.flashlight.toggle();
    }

    pub fn toggle_picker(&mut self) {
        self.picker_on = !self.picker_on;
    }

    pub fn picker_is_on(&self) -> bool {
        self.picker_on
    }

    /// Moves the crosshair, the flashlight, and the image while the button is held. Returns whether
    /// a redraw is needed.
    pub fn mouse_moved(&mut self, position: [f64; 2]) -> bool {
        let previous = self.mouse_position.replace(position);
        if let Some(press) = &mut self.press
            && let Some(previous) = previous
        {
            let [x, y] = [0, 1].map(|axis| position[axis] - press.start[axis]);
            press.is_drag |= x.hypot(y) > MAX_CLICK_DISTANCE;
            self.view
                .pan([0, 1].map(|axis| position[axis] - previous[axis]));
        }
        self.press.is_some() || self.flashlight.is_on() || self.picker_on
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
            crosshair: self
                .mouse_position
                .filter(|_| self.picker_on)
                .map(|position| self.crosshair(position)),
        }
    }

    /// Marks the image pixel at `position`, or only the position itself outside the image.
    fn crosshair(&self, position: [f64; 2]) -> Crosshair {
        let (center, pixel_size) = match self.view.pixel_at(position) {
            Some(pixel) => (self.view.pixel_center(pixel), self.view.zoom()),
            None => (position, 0.0),
        };
        Crosshair {
            center: center.map(|position| position as f32),
            pixel_size: pixel_size as f32,
        }
    }

    fn color_under_mouse(&self) -> Option<String> {
        let [x, y] = self.view.pixel_at(self.mouse_position?)?;
        let [red, green, blue, _] = self.image.get_pixel(x, y).0;
        Some(format!("#{red:02x}{green:02x}{blue:02x}"))
    }
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;

    /// A viewer for a black 1000x1000 screenshot with one colored pixel, and the mouse in the
    /// middle.
    fn viewer() -> Viewer {
        let mut image = RgbaImage::new(1000, 1000);
        image.put_pixel(200, 300, Rgba([0x1e, 0x0a, 0xff, 255]));
        let mut viewer = Viewer::new(image, ZoomConfig::default(), FlashlightConfig::default());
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
    fn mouse_drags_the_image_only_while_the_button_is_held() {
        let mut viewer = viewer();
        scroll(&mut viewer, 3.0);
        let start = image_left(&viewer);

        assert!(!viewer.mouse_moved([600.0, 500.0]));
        assert_eq!(image_left(&viewer), start);

        viewer.button_pressed();
        assert!(viewer.mouse_moved([700.0, 500.0]));
        assert!((image_left(&viewer) - (start + 0.1)).abs() < 1e-6);

        viewer.button_released();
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

    #[test]
    fn click_picks_the_color_under_the_mouse() {
        let mut viewer = viewer();
        viewer.toggle_picker();
        viewer.toggle_flashlight();
        viewer.mouse_moved([200.5, 300.5]);
        scroll(&mut viewer, 10.0);

        viewer.button_pressed();

        assert_eq!(viewer.button_released().as_deref(), Some("#1e0aff"));
    }

    #[test]
    fn slightly_shaky_click_still_picks() {
        let mut viewer = viewer();
        viewer.toggle_picker();

        viewer.button_pressed();
        viewer.mouse_moved([503.0, 502.0]);

        assert_eq!(viewer.button_released().as_deref(), Some("#000000"));
    }

    #[test]
    fn drag_does_not_pick_even_when_it_returns_to_the_start() {
        let mut viewer = viewer();
        viewer.toggle_picker();

        viewer.button_pressed();
        viewer.mouse_moved([600.0, 500.0]);
        viewer.mouse_moved([500.0, 500.0]);

        assert_eq!(viewer.button_released(), None);
    }

    #[test]
    fn click_does_not_pick_while_the_picker_is_off() {
        let mut viewer = viewer();

        viewer.button_pressed();

        assert_eq!(viewer.button_released(), None);
    }

    #[test]
    fn click_outside_the_image_picks_nothing() {
        let mut viewer = viewer();
        viewer.set_screen([2000, 1000]);
        viewer.toggle_picker();
        viewer.mouse_moved([100.0, 500.0]);

        viewer.button_pressed();

        assert_eq!(viewer.button_released(), None);
    }

    #[test]
    fn crosshair_marks_the_center_of_the_pixel() {
        let mut viewer = viewer();
        assert!(viewer.scene(Scale::default()).crosshair.is_none());

        viewer.toggle_picker();
        assert!(viewer.mouse_moved([200.9, 300.1]));

        let crosshair = viewer.scene(Scale::default()).crosshair.unwrap();
        assert_eq!(crosshair.center, [200.5, 300.5]);
        assert_eq!(crosshair.pixel_size, 1.0);
    }
}
