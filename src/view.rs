//! Tracks which part of the image is visible. Positions and sizes are `[x, y]` in physical pixels.

use std::time::Duration;

use crate::config::ZoomConfig;

const ZOOM_SNAP_RATIO: f64 = 1.0001;
const ACTUAL_SIZE: f64 = 1.0;

/// Where the image is drawn, as fractions of the screen: `[0, 0]` is the top left, `[1, 1]` the
/// bottom right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageRect {
    pub top_left: [f32; 2],
    pub size: [f32; 2],
}

pub struct View {
    config: ZoomConfig,
    image: [f64; 2],
    screen: [f64; 2],
    /// 1 is actual size, 2 is twice as large.
    zoom: f64,
    target_zoom: f64,
    /// Screen position that stays in place while zooming.
    zoom_center: [f64; 2],
    /// Screen position of the top left corner of the image.
    top_left: [f64; 2],
}

impl View {
    pub fn new(image: [u32; 2], config: ZoomConfig) -> Self {
        Self {
            config,
            image: image.map(f64::from),
            screen: [0.0; 2],
            zoom: ACTUAL_SIZE,
            target_zoom: ACTUAL_SIZE,
            zoom_center: [0.0; 2],
            top_left: [0.0; 2],
        }
    }

    /// Sets the screen size. When it changes, resets the zoom to show the whole image.
    pub fn set_screen(&mut self, screen: [u32; 2]) {
        let screen = screen.map(f64::from);
        if screen != self.screen {
            self.screen = screen;
            self.zoom = self.min_zoom();
            self.target_zoom = self.zoom;
            self.keep_on_screen();
        }
    }

    /// Starts zooming in for positive `scroll_steps` and out for negative, keeping the image point
    /// under `cursor` in place. `advance` performs the movement.
    pub fn zoom_at(&mut self, cursor: [f64; 2], scroll_steps: f64) {
        self.zoom_center = cursor;
        self.target_zoom = (self.target_zoom * self.config.step.powf(scroll_steps))
            .clamp(self.min_zoom(), self.config.max);
    }

    /// Moves the image by `distance`, stopping at its edges.
    pub fn pan(&mut self, distance: [f64; 2]) {
        for axis in [0, 1] {
            self.top_left[axis] += distance[axis];
            self.zoom_center[axis] += distance[axis];
        }
        self.keep_on_screen();
    }

    pub fn is_moving(&self) -> bool {
        self.zoom != self.target_zoom
    }

    /// Moves the zoom towards its target by the amount due after `elapsed`.
    pub fn advance(&mut self, elapsed: Duration) {
        let smoothing = self.config.smoothing();
        let remaining = if smoothing.is_zero() {
            0.0
        } else {
            (-elapsed.div_duration_f64(smoothing)).exp()
        };
        let mut distance_to_target = (self.zoom / self.target_zoom).powf(remaining);
        if (ZOOM_SNAP_RATIO.recip()..ZOOM_SNAP_RATIO).contains(&distance_to_target) {
            distance_to_target = 1.0;
        }
        self.set_zoom(self.target_zoom * distance_to_target);
    }

    /// Changes the zoom, keeping the image point at `zoom_center` in place.
    fn set_zoom(&mut self, zoom: f64) {
        let ratio = zoom / self.zoom;
        for (top_left, center) in self.top_left.iter_mut().zip(self.zoom_center) {
            *top_left = center - (center - *top_left) * ratio;
        }
        self.zoom = zoom;
        self.keep_on_screen();
    }

    pub fn image_rect(&self) -> ImageRect {
        ImageRect {
            top_left: [0, 1].map(|axis| (self.top_left[axis] / self.screen[axis]) as f32),
            size: [0, 1].map(|axis| (self.image[axis] * self.zoom / self.screen[axis]) as f32),
        }
    }

    /// The zoom that shows the whole image without enlarging it.
    fn min_zoom(&self) -> f64 {
        let [horizontal, vertical] = [0, 1].map(|axis| self.screen[axis] / self.image[axis]);
        horizontal.min(vertical).min(ACTUAL_SIZE)
    }

    /// On each axis, centers the image if it fits on the screen, and otherwise keeps it covering
    /// the screen.
    fn keep_on_screen(&mut self) {
        for axis in [0, 1] {
            let space = self.screen[axis] - self.image[axis] * self.zoom;
            self.top_left[axis] = if space >= 0.0 {
                (space / 2.0).round()
            } else {
                self.top_left[axis].clamp(space, 0.0)
            };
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
        size: [1.0, 1.0],
    };

    fn view(image: [u32; 2]) -> View {
        view_with(image, ZoomConfig::default())
    }

    fn view_with(image: [u32; 2], config: ZoomConfig) -> View {
        let mut view = View::new(image, config);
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
        [0, 1].map(|axis| (cursor[axis] - view.top_left[axis]) / view.zoom)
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

        assert_eq!(view.zoom, 1.0);
        assert_eq!(view.top_left, [960.0, 540.0]);
    }

    #[test]
    fn large_image_is_shrunk_and_keeps_its_proportions() {
        let view = view([7680, 2160]);

        assert_eq!(view.zoom, 0.5);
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
        assert!((view.zoom - view.config.step.powi(5)).abs() < 1e-9);
    }

    #[test]
    fn zooming_out_elsewhere_returns_to_the_whole_image() {
        let mut view = view(SCREEN);

        zoom_fully(&mut view, [100.0, 100.0], 6.0);
        zoom_fully(&mut view, [3000.0, 2000.0], -20.0);

        assert_eq!(view.image_rect(), WHOLE_SCREEN);
    }

    #[test]
    fn zoom_stops_at_the_maximum() {
        let mut view = view(SCREEN);

        zoom_fully(&mut view, CENTER, 1000.0);

        assert_eq!(view.zoom, view.config.max);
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
    fn zoom_glides_to_the_target() {
        let mut view = view(SCREEN);
        let cursor = [1000.0, 500.0];
        view.zoom_at(cursor, 3.0);

        let mut frames = 0;
        while view.is_moving() {
            let previous_zoom = view.zoom;
            view.advance(Duration::from_millis(16));
            assert!(view.zoom > previous_zoom && view.zoom <= view.target_zoom);
            assert_close(image_position(&view, cursor), cursor);
            frames += 1;
        }
        assert!((5..30).contains(&frames), "took {frames} frames");
    }

    #[test]
    fn zoom_speed_does_not_depend_on_the_frame_rate() {
        let [mut slow, mut fast] = [view(SCREEN), view(SCREEN)];
        slow.zoom_at(CENTER, 3.0);
        fast.zoom_at(CENTER, 3.0);

        slow.advance(Duration::from_millis(20));
        fast.advance(Duration::from_millis(10));
        fast.advance(Duration::from_millis(10));

        assert!((slow.zoom - fast.zoom).abs() < 1e-9);
    }

    #[test]
    fn zero_smoothing_zooms_at_once() {
        let config = ZoomConfig {
            step: 2.0,
            smoothing_ms: 0,
            ..Default::default()
        };
        let mut view = view_with(SCREEN, config);

        view.zoom_at(CENTER, 2.0);
        view.advance(Duration::ZERO);

        assert_eq!(view.zoom, 4.0);
        assert!(!view.is_moving());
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
    fn pan_stops_at_the_edges() {
        let mut view = view(SCREEN);
        zoom_fully(&mut view, CENTER, 5.0);

        view.pan([1e6, 1e6]);
        assert_close(image_position(&view, [0.0, 0.0]), [0.0, 0.0]);

        view.pan([-1e6, -1e6]);
        assert_close(image_position(&view, [3840.0, 2160.0]), [3840.0, 2160.0]);
    }

    #[test]
    fn pan_does_not_move_an_image_that_fits() {
        let mut view = view([1920, 1080]);
        let before = view.image_rect();

        view.pan([300.0, 200.0]);

        assert_eq!(view.image_rect(), before);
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
}
