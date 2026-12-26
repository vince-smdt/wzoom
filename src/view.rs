//! Tracks which part of the image is visible. Positions and sizes are `[x, y]` in physical pixels.

use std::mem;
use std::time::Duration;

use crate::config::ZoomConfig;
use crate::glide::Glide;
use crate::transition::Transition;

const ACTUAL_SIZE: f64 = 1.0;

/// Where the image is drawn on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageRect {
    pub top_left: [f64; 2],
    pub size: [f64; 2],
}

pub struct View {
    config: ZoomConfig,
    image: [f64; 2],
    screen: [f64; 2],
    /// 1 is actual size, 2 is twice as large.
    zoom: Glide,
    /// Screen position that stays in place while zooming.
    zoom_center: [f64; 2],
    /// Screen position of the top left corner of the image.
    top_left: [f64; 2],
    /// The zoom that `top_left` was calculated for.
    placed_zoom: f64,
    /// Whether the image is at its starting place, or returning to it.
    at_start: bool,
    /// Set while the image returns to its starting place.
    reset: Option<Reset>,
}

/// A movement to the starting size in the middle of the screen.
struct Reset {
    transition: Transition,
    start_zoom: f64,
    /// Distance from the middle at the start.
    offset: [f64; 2],
}

impl View {
    pub fn new(image: [u32; 2], config: ZoomConfig) -> Self {
        Self {
            image: image.map(f64::from),
            screen: [0.0; 2],
            zoom: Glide::new(ACTUAL_SIZE, config.smoothing),
            zoom_center: [0.0; 2],
            top_left: [0.0; 2],
            placed_zoom: ACTUAL_SIZE,
            at_start: true,
            reset: None,
            config,
        }
    }

    /// Sets the screen size. When it changes, shows the whole image if it is at its starting place.
    /// Otherwise keeps the zoom and the image point in the middle of the screen.
    pub fn set_screen(&mut self, screen: [u32; 2]) {
        let screen = screen.map(f64::from);
        if screen == self.screen {
            return;
        }
        let previous = mem::replace(&mut self.screen, screen);
        if self.at_start {
            self.reset = None;
            self.zoom.jump_to(self.start_zoom());
            self.placed_zoom = self.zoom.value();
            self.top_left = self.centered();
        } else {
            for axis in [0, 1] {
                self.top_left[axis] += (screen[axis] - previous[axis]) / 2.0;
            }
            self.zoom_center = screen.map(|length| length / 2.0);
            self.zoom
                .scale_target(1.0, self.min_zoom(), self.config.max);
            self.place();
        }
    }

    /// Starts zooming in for positive `scroll_steps` and out for negative, keeping the image point
    /// under `cursor` in place. `advance` performs the movement.
    pub fn zoom_at(&mut self, cursor: [f64; 2], scroll_steps: f64) {
        self.at_start = false;
        self.reset = None;
        self.zoom_center = cursor;
        self.zoom.scale_target(
            self.config.step.powf(scroll_steps),
            self.min_zoom(),
            self.config.max,
        );
        self.place();
    }

    /// Starts moving to the starting size in the middle of the screen. `advance` performs the
    /// movement.
    pub fn reset_zoom(&mut self) {
        let centered = self.centered();
        let mut transition = Transition::new(self.config.smoothing);
        transition.restart();
        self.reset = Some(Reset {
            transition,
            start_zoom: self.zoom.value(),
            offset: [0, 1].map(|axis| self.top_left[axis] - centered[axis]),
        });
        self.at_start = true;
        self.zoom.move_to(self.start_zoom());
        self.place();
    }

    /// Moves the image by `distance`, stopping at the pan limits. Does nothing during a reset.
    pub fn pan(&mut self, distance: [f64; 2]) {
        if self.reset.is_some() {
            return;
        }
        self.at_start = false;
        for axis in [0, 1] {
            self.top_left[axis] += distance[axis];
            self.zoom_center[axis] += distance[axis];
        }
        self.keep_in_limits();
    }

    pub fn is_moving(&self) -> bool {
        self.zoom.is_moving() || self.reset.is_some()
    }

    /// Moves the zoom by the amount due after `elapsed`, keeping the image point at `zoom_center`
    /// in place.
    pub fn advance(&mut self, elapsed: Duration) {
        self.zoom.advance(elapsed);
        if let Some(reset) = &mut self.reset {
            reset.transition.advance(elapsed);
        }
        self.place();
    }

    pub fn screen(&self) -> [f64; 2] {
        self.screen
    }

    /// Screen pixels per image pixel.
    pub fn zoom(&self) -> f64 {
        self.zoom.value()
    }

    /// The image pixel at `position`, or `None` outside the image.
    pub fn pixel_at(&self, position: [f64; 2]) -> Option<[u32; 2]> {
        let pixel = [0, 1].map(|axis| (position[axis] - self.top_left[axis]) / self.zoom.value());
        let inside = [0, 1]
            .iter()
            .all(|&axis| (0.0..self.image[axis]).contains(&pixel[axis]));
        inside.then(|| pixel.map(|position| position as u32))
    }

    /// The screen position of the center of an image pixel.
    pub fn pixel_center(&self, pixel: [u32; 2]) -> [f64; 2] {
        [0, 1].map(|axis| self.top_left[axis] + (f64::from(pixel[axis]) + 0.5) * self.zoom.value())
    }

    pub fn image_rect(&self) -> ImageRect {
        ImageRect {
            top_left: self.top_left,
            size: self.image.map(|length| length * self.zoom.value()),
        }
    }

    /// The zoom that shows the whole image without enlarging it.
    fn start_zoom(&self) -> f64 {
        let [horizontal, vertical] = [0, 1].map(|axis| self.screen[axis] / self.image[axis]);
        horizontal.min(vertical).min(ACTUAL_SIZE)
    }

    fn min_zoom(&self) -> f64 {
        self.start_zoom() * self.config.min
    }

    /// The top left corner that puts the image in the middle of the screen.
    fn centered(&self) -> [f64; 2] {
        [0, 1].map(|axis| {
            let space = self.screen[axis] - self.image[axis] * self.zoom.value();
            (space / 2.0).round()
        })
    }

    /// Calculates `top_left` for the current zoom.
    fn place(&mut self) {
        let zoom = self.zoom.value();
        if let Some(reset) = &self.reset {
            let remaining = reset.remaining(zoom, self.start_zoom());
            let centered = self.centered();
            self.top_left = [0, 1].map(|axis| centered[axis] + reset.offset[axis] * remaining);
            if !self.zoom.is_moving() && !reset.transition.is_running() {
                self.reset = None;
            }
        } else {
            let ratio = zoom / self.placed_zoom;
            for (top_left, center) in self.top_left.iter_mut().zip(self.zoom_center) {
                *top_left = center - (center - *top_left) * ratio;
            }
        }
        self.placed_zoom = zoom;
        self.keep_in_limits();
    }

    /// Keeps the screen inside the area that is visible when fully zoomed out.
    fn keep_in_limits(&mut self) {
        let growth = self.zoom.value() / self.min_zoom();
        for axis in [0, 1] {
            let smallest = self.image[axis] * self.min_zoom();
            let margin = ((self.screen[axis] - smallest) / 2.0).round() * growth;
            let other_end = self.screen[axis] - self.image[axis] * self.zoom.value() - margin;
            self.top_left[axis] =
                self.top_left[axis].clamp(margin.min(other_end), margin.max(other_end));
        }
    }
}

impl Reset {
    /// Share of `offset` that is left at `zoom`, on the way to `target_zoom`.
    fn remaining(&self, zoom: f64, target_zoom: f64) -> f64 {
        if self.start_zoom == target_zoom {
            self.transition.remaining()
        } else {
            (zoom - target_zoom) / (self.start_zoom - target_zoom)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: [u32; 2] = [3840, 2160];
    const CENTER: [f64; 2] = [1920.0, 1080.0];
    const WHOLE_SCREEN: ImageRect = ImageRect {
        top_left: [0.0, 0.0],
        size: [3840.0, 2160.0],
    };

    fn view(image: [u32; 2]) -> View {
        let mut view = View::new(image, ZoomConfig::default());
        view.set_screen(SCREEN);
        view
    }

    fn zoom_fully(view: &mut View, cursor: [f64; 2], scroll_steps: f64) {
        view.zoom_at(cursor, scroll_steps);
        view.advance(Duration::from_secs(10));
        assert!(!view.is_moving());
    }

    /// The image position shown at `cursor`.
    fn image_position(view: &View, cursor: [f64; 2]) -> [f64; 2] {
        [0, 1].map(|axis| (cursor[axis] - view.top_left[axis]) / view.zoom.value())
    }

    fn assert_close(actual: [f64; 2], expected: [f64; 2]) {
        for axis in [0, 1] {
            assert!(
                (actual[axis] - expected[axis]).abs() < 1e-6,
                "{actual:?} is not close to {expected:?}"
            );
        }
    }

    #[test]
    fn screenshot_fills_the_screen() {
        assert_eq!(view(SCREEN).image_rect(), WHOLE_SCREEN);
    }

    #[test]
    fn small_image_is_centered_at_actual_size() {
        let view = view([1920, 1080]);

        assert_eq!(view.zoom.value(), 1.0);
        assert_eq!(view.top_left, [960.0, 540.0]);
    }

    #[test]
    fn large_image_is_shrunk_and_keeps_its_proportions() {
        let view = view([7680, 2160]);

        assert_eq!(view.zoom.value(), 0.5);
        assert_eq!(view.top_left, [0.0, 540.0]);
    }

    #[test]
    fn zoom_keeps_the_point_under_the_cursor() {
        let mut view = view(SCREEN);
        let cursor = [1000.0, 500.0];

        for _ in 0..5 {
            zoom_fully(&mut view, cursor, 1.0);
            assert_close(image_position(&view, cursor), cursor);
        }
        assert!((view.zoom.value() - view.config.step.powi(5)).abs() < 1e-9);
    }

    #[test]
    fn zooming_out_elsewhere_returns_to_the_whole_image() {
        let mut view = view(SCREEN);
        view.config.min = 1.0;

        zoom_fully(&mut view, [100.0, 100.0], 6.0);
        zoom_fully(&mut view, [3000.0, 2000.0], -20.0);

        assert_eq!(view.image_rect(), WHOLE_SCREEN);
    }

    #[test]
    fn reset_zoom_returns_to_the_whole_image() {
        let mut view = view(SCREEN);
        zoom_fully(&mut view, [100.0, 100.0], 10.0);
        view.pan([-500.0, -300.0]);

        view.reset_zoom();
        assert!(view.is_moving());
        view.advance(Duration::from_secs(10));

        assert_eq!(view.image_rect(), WHOLE_SCREEN);
    }

    #[test]
    fn zoom_stops_at_the_maximum() {
        let mut view = view(SCREEN);

        zoom_fully(&mut view, CENTER, 1000.0);

        assert_eq!(view.zoom.value(), view.config.max);
        assert_close(image_position(&view, CENTER), CENTER);
    }

    #[test]
    fn setting_the_same_screen_size_keeps_the_zoom() {
        let mut view = view(SCREEN);

        zoom_fully(&mut view, CENTER, 3.0);
        let before = view.image_rect();
        view.set_screen(SCREEN);

        assert_eq!(view.image_rect(), before);
    }

    #[test]
    fn resizing_shows_the_whole_image_at_the_starting_place() {
        let mut view = view(SCREEN);

        view.set_screen([1920, 1080]);

        assert_eq!(view.image_rect().size, [1920.0, 1080.0]);
        assert_eq!(view.image_rect().top_left, [0.0, 0.0]);
    }

    #[test]
    fn resizing_during_a_reset_shows_the_whole_image() {
        let mut view = view(SCREEN);
        zoom_fully(&mut view, [100.0, 100.0], 10.0);

        view.reset_zoom();
        view.set_screen([1920, 1080]);

        assert!(!view.is_moving());
        assert_eq!(view.image_rect().size, [1920.0, 1080.0]);
    }

    #[test]
    fn resizing_keeps_the_zoom_and_the_middle() {
        let mut view = view(SCREEN);
        zoom_fully(&mut view, [1000.0, 500.0], 5.0);
        let zoom = view.zoom();
        let middle = image_position(&view, CENTER);

        view.set_screen([1000, 1600]);

        assert_eq!(view.zoom(), zoom);
        assert_close(image_position(&view, [500.0, 800.0]), middle);
    }

    #[test]
    fn enlarging_the_screen_keeps_the_minimum_zoom() {
        let mut view = view(SCREEN);
        view.set_screen([384, 216]);
        zoom_fully(&mut view, [0.0, 0.0], -20.0);

        view.set_screen(SCREEN);
        view.advance(Duration::from_secs(10));

        assert_eq!(view.zoom(), view.min_zoom());
    }

    #[test]
    fn pan_moves_the_image_with_the_mouse() {
        let mut view = view(SCREEN);
        zoom_fully(&mut view, CENTER, 5.0);
        let grabbed = image_position(&view, [1000.0, 500.0]);

        view.pan([300.0, -200.0]);

        assert_close(image_position(&view, [1300.0, 300.0]), grabbed);
    }

    #[test]
    fn pan_stops_at_the_edges_without_extra_zoom() {
        let mut view = view(SCREEN);
        view.config.min = 1.0;
        zoom_fully(&mut view, CENTER, 5.0);

        view.pan([1e6, 1e6]);
        assert_close(image_position(&view, [0.0, 0.0]), [0.0, 0.0]);

        view.pan([-1e6, -1e6]);
        assert_close(image_position(&view, [3840.0, 2160.0]), [3840.0, 2160.0]);
    }

    #[test]
    fn pan_while_zooming_keeps_the_point_under_the_mouse() {
        let mut view = view(SCREEN);
        zoom_fully(&mut view, CENTER, 5.0);
        let start = [1000.0, 500.0];
        let grabbed = image_position(&view, start);

        view.zoom_at(start, 3.0);
        view.advance(Duration::from_millis(16));
        view.pan([50.0, 40.0]);
        view.advance(Duration::from_secs(10));

        assert_close(image_position(&view, [1050.0, 540.0]), grabbed);
    }

    #[test]
    fn pixel_at_finds_the_pixel_under_the_mouse() {
        let mut view = view([1920, 1080]);
        assert_eq!(view.pixel_at([960.0, 540.0]), Some([0, 0]));
        assert_eq!(view.pixel_at([2879.9, 1619.9]), Some([1919, 1079]));
        assert_eq!(view.pixel_at([959.9, 540.0]), None);
        assert_eq!(view.pixel_at([2880.0, 540.0]), None);

        view = self::view(SCREEN);
        zoom_fully(&mut view, [961.5, 541.5], 10.0);
        assert_eq!(view.pixel_at([961.5, 541.5]), Some([961, 541]));
    }

    #[test]
    fn pixel_center_is_inside_the_pixel() {
        let mut view = view(SCREEN);
        zoom_fully(&mut view, CENTER, 10.0);

        let center = view.pixel_center([1900, 1070]);

        assert_eq!(view.pixel_at(center), Some([1900, 1070]));
    }

    #[test]
    fn zooming_a_small_image_keeps_the_point_under_the_cursor() {
        for cursor in [[1620.0, 880.0], [1920.0, 1080.0], [2219.0, 900.0]] {
            let mut view = view([600, 400]);
            let start = view.image_rect();
            let point = image_position(&view, cursor);

            for _ in 0..12 {
                zoom_fully(&mut view, cursor, 1.0);
                assert_close(image_position(&view, cursor), point);
            }

            view.config.min = 1.0;
            zoom_fully(&mut view, [100.0, 2000.0], -20.0);
            assert_eq!(view.image_rect(), start);
        }
    }

    #[test]
    fn zoom_stops_at_the_minimum() {
        let mut view = view([7680, 2160]);

        zoom_fully(&mut view, CENTER, -20.0);

        assert_eq!(view.zoom.value(), 0.25);
        assert_close(image_position(&view, CENTER), [3840.0, 1080.0]);
    }

    #[test]
    fn pan_limits_are_the_same_at_every_zoom() {
        for scroll_steps in [-20.0, 0.0, 3.0, 12.0] {
            let mut view = view(SCREEN);
            zoom_fully(&mut view, CENTER, scroll_steps);

            view.pan([1e6, 1e6]);
            assert_close(image_position(&view, [0.0, 0.0]), [-1920.0, -1080.0]);

            view.pan([-1e6, -1e6]);
            assert_close(image_position(&view, [3840.0, 2160.0]), [5760.0, 3240.0]);
        }
    }

    #[test]
    fn zooming_in_always_keeps_the_point_under_the_cursor() {
        let mut view = view(SCREEN);
        zoom_fully(&mut view, CENTER, -20.0);
        let image_corner = [960.0, 540.0];
        let outside_the_image = [200.0, 2000.0];

        for cursor in [image_corner, outside_the_image] {
            let point = image_position(&view, cursor);
            for _ in 0..12 {
                zoom_fully(&mut view, cursor, 1.0);
                assert_close(image_position(&view, cursor), point);
            }
            zoom_fully(&mut view, cursor, -40.0);
        }
    }

    #[test]
    fn fully_zoomed_out_image_is_centered() {
        let mut view = view(SCREEN);
        zoom_fully(&mut view, [100.0, 100.0], 10.0);

        zoom_fully(&mut view, [3000.0, 100.0], -40.0);

        assert_close(view.top_left, [960.0, 540.0]);
    }

    #[test]
    fn reset_returns_to_the_start_from_anywhere() {
        for scroll_steps in [-20.0, -1.0, 0.0, 1.0, 12.0] {
            let mut view = view(SCREEN);
            zoom_fully(&mut view, [100.0, 100.0], scroll_steps);
            view.pan([500.0, 300.0]);

            view.reset_zoom();
            assert!(view.is_moving());
            view.advance(Duration::from_millis(50));
            view.advance(Duration::from_secs(10));

            assert_eq!(view.image_rect(), WHOLE_SCREEN);
            assert!(!view.is_moving());
        }
    }

    #[test]
    fn reset_moves_steadily_to_the_middle() {
        let mut view = view(SCREEN);
        view.pan([500.0, 0.0]);

        view.reset_zoom();
        let mut previous = view.top_left[0];
        while view.is_moving() {
            view.advance(Duration::from_millis(10));
            assert!(view.top_left[0] < previous || !view.is_moving());
            previous = view.top_left[0];
        }
        assert_eq!(view.top_left, [0.0, 0.0]);
    }

    #[test]
    fn zooming_without_animation_keeps_the_point_under_the_cursor() {
        let config = ZoomConfig {
            smoothing: Duration::ZERO,
            ..ZoomConfig::default()
        };
        let mut view = View::new(SCREEN, config);
        view.set_screen(SCREEN);
        let cursor = [1000.0, 500.0];

        view.zoom_at(cursor, 5.0);
        assert!(!view.is_moving());
        assert_close(image_position(&view, cursor), cursor);

        view.reset_zoom();
        assert!(!view.is_moving());
        assert_eq!(view.image_rect(), WHOLE_SCREEN);
    }
}
