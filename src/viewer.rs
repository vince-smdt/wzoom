//! Reacts to the mouse and keys, and decides what to draw. Positions are `[x, y]` in physical
//! pixels.

use std::time::Duration;

use anyhow::Result;
use image::{Pixel, Rgb, RgbaImage};

use crate::config::{FlashlightConfig, PanConfig, PickerConfig, ZoomConfig};
use crate::flashlight::Flashlight;
use crate::momentum::Momentum;
use crate::picker::{self, Picker};
use crate::renderer::{Crosshair, Label, Scene};
use crate::scaling::Scale;
use crate::view::View;

/// Moving farther than this with the button held is a drag instead of a click. In logical pixels.
const MAX_CLICK_DISTANCE: f64 = 4.0;

pub struct Viewer {
    image: RgbaImage,
    view: View,
    momentum: Momentum,
    scale: Scale,
    flashlight: Flashlight,
    picker: Picker,
    /// Set once the mouse is over the surface.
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
    pub fn new(
        image: RgbaImage,
        zoom: ZoomConfig,
        pan: PanConfig,
        flashlight: FlashlightConfig,
        picker: PickerConfig,
    ) -> Self {
        Self {
            view: View::new([image.width(), image.height()], zoom),
            momentum: Momentum::new(pan.glide),
            scale: Scale::default(),
            image,
            flashlight: Flashlight::new(flashlight),
            picker: Picker::new(picker),
            mouse_position: None,
            press: None,
            ctrl_held: false,
        }
    }

    pub fn image_size(&self) -> [u32; 2] {
        self.image.dimensions().into()
    }

    pub fn set_screen(&mut self, screen: [u32; 2], scale: Scale) {
        self.view.set_screen(screen);
        self.scale = scale;
    }

    /// Starts a click or a drag. Catching the moving image counts as a drag.
    pub fn button_pressed(&mut self) {
        self.press = self.mouse_position.map(|start| Press {
            start,
            is_drag: self.momentum.is_moving(),
        });
        self.momentum.stop();
    }

    /// Lets the image keep moving after a drag. After a click with the picker on, returns the color
    /// to copy, such as `#1e1e2e`. `time` is in milliseconds.
    pub fn button_released(&mut self, time: u32) -> Option<String> {
        if self.press.take()?.is_drag {
            self.momentum.release(time);
            None
        } else if self.picker.is_on() {
            self.color_under_mouse().map(picker::hex)
        } else {
            None
        }
    }

    /// Shows that the color under the mouse was copied.
    pub fn show_copied(&mut self) {
        if let Some(color) = self.color_under_mouse() {
            self.picker.show_copied(color);
        }
    }

    /// Returns whether a redraw is needed.
    pub fn mouse_entered(&mut self, position: [f64; 2]) -> bool {
        self.mouse_position = Some(position);
        self.flashlight.is_on() || self.picker.is_on()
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

    pub fn toggle_picker(&mut self) -> Result<()> {
        self.picker.toggle()
    }

    pub fn picker_is_on(&self) -> bool {
        self.picker.is_on()
    }

    /// Moves the crosshair, the flashlight, and the image while the button is held. Returns whether
    /// a redraw is needed. `time` is in milliseconds.
    pub fn mouse_moved(&mut self, position: [f64; 2], time: u32) -> bool {
        let previous = self.mouse_position.replace(position);
        if let Some(press) = &mut self.press
            && let Some(previous) = previous
        {
            let [x, y] = [0, 1].map(|axis| position[axis] - press.start[axis]);
            press.is_drag |= x.hypot(y) > MAX_CLICK_DISTANCE * self.scale.factor();
            self.view
                .pan([0, 1].map(|axis| position[axis] - previous[axis]));
            self.momentum.track(position, time);
        }
        self.press.is_some() || self.flashlight.is_on() || self.picker.is_on()
    }

    /// Zooms at the mouse, or resizes the flashlight if it is on and Ctrl is held. Scrolling up
    /// gives positive `steps`.
    pub fn scrolled(&mut self, steps: f64) {
        if self.ctrl_held && self.flashlight.is_on() {
            self.flashlight.resize(steps);
        } else if let Some(position) = self.mouse_position {
            self.momentum.stop();
            self.view.zoom_at(position, steps);
        }
    }

    pub fn reset_zoom(&mut self) {
        self.momentum.stop();
        self.view.reset_zoom();
    }

    pub fn is_moving(&self) -> bool {
        self.view.is_moving()
            || self.momentum.is_moving()
            || self.flashlight.is_moving()
            || self.picker.is_moving()
    }

    /// Moves the animations by the amount due after `elapsed`.
    pub fn advance(&mut self, elapsed: Duration) {
        self.view.advance(elapsed);
        self.view.pan(self.momentum.advance(elapsed));
        self.flashlight.advance(elapsed);
        self.picker.advance(elapsed);
    }

    pub fn scene(&self) -> Scene {
        Scene {
            scale: self.scale.factor(),
            image: self.view.image_rect(),
            flashlight: self.mouse_position.and_then(|center| {
                self.flashlight
                    .circle(center, self.view.screen(), self.scale)
            }),
            crosshair: self
                .mouse_position
                .filter(|_| self.picker.is_on())
                .map(|position| self.crosshair(position)),
            label: self.label(),
        }
    }

    /// Marks the image pixel at `position`, or only the position itself outside the image.
    fn crosshair(&self, position: [f64; 2]) -> Crosshair {
        let (center, pixel_size) = match self.view.pixel_at(position) {
            Some(pixel) => (self.view.pixel_center(pixel), self.view.zoom()),
            None => (position, 0.0),
        };
        Crosshair { center, pixel_size }
    }

    fn label(&self) -> Option<Label> {
        let crosshair = self.crosshair(self.mouse_position?);
        let image = self.picker.label(self.color_under_mouse(), self.scale)?;
        let top_left = picker::label_position(
            [image.width(), image.height()],
            crosshair.center,
            crosshair.pixel_size,
            self.view.screen(),
            self.scale,
        );
        Some(Label { top_left, image })
    }

    fn color_under_mouse(&self) -> Option<Rgb<u8>> {
        let [x, y] = self.view.pixel_at(self.mouse_position?)?;
        Some(self.image.get_pixel(x, y).to_rgb())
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
        let mut viewer = Viewer::new(
            image,
            ZoomConfig::default(),
            PanConfig::default(),
            FlashlightConfig::default(),
            PickerConfig::default(),
        );
        viewer.set_screen([1000, 1000], Scale::default());
        viewer.mouse_moved([500.0, 500.0], 0);
        viewer
    }

    fn scroll(viewer: &mut Viewer, steps: f64) {
        viewer.scrolled(steps);
        viewer.advance(Duration::from_secs(10));
    }

    fn image_width(viewer: &Viewer) -> f64 {
        viewer.scene().image.size[0]
    }

    fn image_left(viewer: &Viewer) -> f64 {
        viewer.scene().image.top_left[0]
    }

    fn flashlight_radius(viewer: &Viewer) -> f64 {
        let scene = viewer.scene();
        scene.flashlight.expect("the flashlight is off").radius
    }

    #[test]
    fn scroll_zooms() {
        let mut viewer = viewer();
        viewer.toggle_flashlight();

        scroll(&mut viewer, 1.0);

        assert_eq!(image_width(&viewer), 1250.0);
        assert_eq!(flashlight_radius(&viewer), 150.0);
    }

    #[test]
    fn ctrl_scroll_resizes_the_flashlight() {
        let mut viewer = viewer();
        viewer.toggle_flashlight();
        viewer.set_ctrl_held(true);

        scroll(&mut viewer, 1.0);

        assert_eq!(image_width(&viewer), 1000.0);
        assert_eq!(flashlight_radius(&viewer), 120.0);

        scroll(&mut viewer, -2.0);
        assert_eq!(flashlight_radius(&viewer), 187.5);
    }

    #[test]
    fn ctrl_scroll_zooms_while_the_flashlight_is_off() {
        let mut viewer = viewer();
        viewer.set_ctrl_held(true);

        scroll(&mut viewer, 1.0);
        viewer.toggle_flashlight();
        viewer.advance(Duration::from_secs(10));

        assert_eq!(image_width(&viewer), 1250.0);
        assert_eq!(flashlight_radius(&viewer), 150.0);
    }

    #[test]
    fn mouse_drags_the_image_only_while_the_button_is_held() {
        let mut viewer = viewer();
        scroll(&mut viewer, 3.0);
        let start = image_left(&viewer);

        assert!(!viewer.mouse_moved([600.0, 500.0], 0));
        assert_eq!(image_left(&viewer), start);

        viewer.button_pressed();
        assert!(viewer.mouse_moved([700.0, 500.0], 0));
        assert!((image_left(&viewer) - (start + 100.0)).abs() < 1e-6);

        viewer.button_released(0);
        assert!(!viewer.mouse_moved([500.0, 500.0], 0));
        assert!((image_left(&viewer) - (start + 100.0)).abs() < 1e-6);
    }

    #[test]
    fn flashlight_follows_the_mouse() {
        let mut viewer = viewer();
        assert!(viewer.scene().flashlight.is_none());

        viewer.toggle_flashlight();
        assert!(viewer.mouse_moved([200.0, 300.0], 0));

        let flashlight = viewer.scene().flashlight.unwrap();
        assert_eq!(flashlight.center, [200.0, 300.0]);
    }

    #[test]
    fn click_picks_the_color_under_the_mouse() {
        let mut viewer = viewer();
        viewer.toggle_picker().unwrap();
        viewer.toggle_flashlight();
        viewer.mouse_moved([200.5, 300.5], 0);
        scroll(&mut viewer, 10.0);

        viewer.button_pressed();

        assert_eq!(viewer.button_released(0).as_deref(), Some("#1e0aff"));
    }

    #[test]
    fn slightly_shaky_click_still_picks() {
        let mut viewer = viewer();
        viewer.toggle_picker().unwrap();

        viewer.button_pressed();
        viewer.mouse_moved([503.0, 502.0], 0);

        assert_eq!(viewer.button_released(0).as_deref(), Some("#000000"));
    }

    #[test]
    fn drag_does_not_pick_even_when_it_returns_to_the_start() {
        let mut viewer = viewer();
        viewer.toggle_picker().unwrap();

        viewer.button_pressed();
        viewer.mouse_moved([600.0, 500.0], 0);
        viewer.mouse_moved([500.0, 500.0], 0);

        assert_eq!(viewer.button_released(0), None);
    }

    #[test]
    fn click_does_not_pick_while_the_picker_is_off() {
        let mut viewer = viewer();

        viewer.button_pressed();

        assert_eq!(viewer.button_released(0), None);
    }

    #[test]
    fn click_outside_the_image_picks_nothing() {
        let mut viewer = viewer();
        viewer.set_screen([2000, 1000], Scale::default());
        viewer.toggle_picker().unwrap();
        viewer.mouse_moved([100.0, 500.0], 0);

        viewer.button_pressed();

        assert_eq!(viewer.button_released(0), None);
    }

    #[test]
    fn crosshair_marks_the_center_of_the_pixel() {
        let mut viewer = viewer();
        assert!(viewer.scene().crosshair.is_none());

        viewer.toggle_picker().unwrap();
        assert!(viewer.mouse_moved([200.9, 300.1], 0));

        let crosshair = viewer.scene().crosshair.unwrap();
        assert_eq!(crosshair.center, [200.5, 300.5]);
        assert_eq!(crosshair.pixel_size, 1.0);
    }

    #[test]
    fn label_follows_the_mouse() {
        let mut viewer = viewer();
        assert!(viewer.scene().label.is_none());

        viewer.toggle_picker().unwrap();
        let before = viewer.scene().label.unwrap();
        viewer.mouse_moved([510.0, 520.0], 0);
        let after = viewer.scene().label.unwrap();

        assert_eq!(after.top_left[0] - before.top_left[0], 10.0);
        assert_eq!(after.top_left[1] - before.top_left[1], 20.0);
    }

    #[test]
    fn flashlight_opens_from_outside_the_screen() {
        let mut viewer = viewer();
        viewer.mouse_moved([100.0, 200.0], 0);

        viewer.toggle_flashlight();
        assert_eq!(flashlight_radius(&viewer), 900_f64.hypot(800.0));

        viewer.advance(FlashlightConfig::default().toggle);
        assert_eq!(flashlight_radius(&viewer), 150.0);
        assert!(!viewer.is_moving());
    }

    #[test]
    fn flashlight_closes_at_the_same_speed_as_it_opens() {
        let duration = FlashlightConfig::default().toggle;
        let mut opening = viewer();
        opening.toggle_flashlight();
        let mut closing = viewer();
        closing.toggle_flashlight();
        closing.advance(duration);
        closing.toggle_flashlight();

        for _ in 0..10 {
            let shrunk = 500_f64.hypot(500.0) / flashlight_radius(&opening);
            let grown = flashlight_radius(&closing) / 150.0;
            assert!((shrunk - grown).abs() < 0.001);
            opening.advance(duration / 10);
            closing.advance(duration / 10);
        }

        opening.advance(duration);
        closing.advance(duration);
        assert!(closing.scene().flashlight.is_none());
        assert!(!closing.is_moving() && !opening.is_moving());
    }

    #[test]
    fn toggling_the_flashlight_rapidly_never_jumps() {
        let mut viewer = viewer();
        viewer.toggle_flashlight();

        for milliseconds in [50, 20, 90, 10, 150, 30, 5, 200] {
            viewer.advance(Duration::from_millis(milliseconds));
            let radius = flashlight_radius(&viewer);
            viewer.toggle_flashlight();
            assert_eq!(flashlight_radius(&viewer), radius);
        }
    }

    #[test]
    fn flashlight_toggles_at_once_without_animation() {
        let mut viewer = viewer();
        viewer.flashlight = Flashlight::new(FlashlightConfig {
            toggle: Duration::ZERO,
            ..FlashlightConfig::default()
        });

        viewer.toggle_flashlight();
        assert_eq!(flashlight_radius(&viewer), 150.0);
        assert!(!viewer.is_moving());

        viewer.toggle_flashlight();
        assert!(viewer.scene().flashlight.is_none());
        assert!(!viewer.is_moving());
    }

    #[test]
    fn click_distance_follows_the_scale() {
        for (units, is_click) in [(120, false), (240, true)] {
            let mut viewer = viewer();
            viewer.set_screen([1000, 1000], Scale::from_units(units));
            viewer.toggle_picker().unwrap();

            viewer.button_pressed();
            viewer.mouse_moved([506.0, 500.0], 0);

            assert_eq!(viewer.button_released(0).is_some(), is_click);
        }
    }

    /// Zooms in and drags to the right for 40 ms at 1000 pixels per second, without letting go.
    fn drag(viewer: &mut Viewer) {
        scroll(viewer, 5.0);
        viewer.button_pressed();
        for step in 1..=4 {
            viewer.mouse_moved([500.0 + f64::from(step) * 10.0, 500.0], step * 10);
        }
    }

    #[test]
    fn image_keeps_moving_after_a_drag() {
        let mut viewer = viewer();
        drag(&mut viewer);
        let released_at = image_left(&viewer);

        viewer.button_released(40);
        assert!(viewer.is_moving());
        viewer.advance(Duration::from_millis(10));
        let moved = image_left(&viewer) - released_at;
        assert!((7.0..=10.0).contains(&moved), "moved {moved}");

        viewer.advance(Duration::from_secs(10));
        assert!(!viewer.is_moving());
    }

    #[test]
    fn pressing_catches_the_image_without_picking() {
        let mut viewer = viewer();
        viewer.toggle_picker().unwrap();
        drag(&mut viewer);
        viewer.button_released(40);
        viewer.advance(Duration::from_millis(10));
        let caught_at = image_left(&viewer);

        viewer.button_pressed();
        viewer.advance(Duration::from_secs(10));

        assert_eq!(image_left(&viewer), caught_at);
        assert_eq!(viewer.button_released(500), None);
        assert!(!viewer.is_moving());
    }

    #[test]
    fn zooming_stops_the_momentum() {
        let mut viewer = viewer();
        drag(&mut viewer);
        viewer.button_released(40);

        viewer.scrolled(1.0);
        assert!(!viewer.momentum.is_moving());

        drag(&mut viewer);
        viewer.button_released(40);
        viewer.reset_zoom();
        viewer.advance(Duration::from_secs(10));
        assert_eq!(image_width(&viewer), 1000.0);
        assert!(!viewer.is_moving());
    }
}
