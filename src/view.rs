//! Tracks which part of the image is visible. Positions and sizes are `[x, y]` in physical pixels.

const ZOOM_PER_SCROLL_STEP: f64 = 1.25;
const ACTUAL_SIZE: f64 = 1.0;
const MAX_ZOOM: f64 = 64.0;

/// Where the image is drawn, as fractions of the screen: `[0, 0]` is the top left, `[1, 1]` the
/// bottom right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageRect {
    pub top_left: [f32; 2],
    pub size: [f32; 2],
}

pub struct View {
    image: [f64; 2],
    screen: [f64; 2],
    /// Screen pixels per image pixel.
    zoom: f64,
    /// Screen position of the top left corner of the image.
    top_left: [f64; 2],
}

impl View {
    pub fn new(image: [u32; 2]) -> Self {
        Self {
            image: image.map(f64::from),
            screen: [0.0; 2],
            zoom: ACTUAL_SIZE,
            top_left: [0.0; 2],
        }
    }

    /// Sets the screen size. When it changes, resets the zoom to show the whole image.
    pub fn set_screen(&mut self, screen: [u32; 2]) {
        let screen = screen.map(f64::from);
        if screen != self.screen {
            self.screen = screen;
            self.zoom = self.min_zoom();
            self.keep_on_screen();
        }
    }

    /// Zooms in for positive `scroll_steps` and out for negative, keeping the image point under
    /// `cursor` in place.
    pub fn zoom_at(&mut self, cursor: [f64; 2], scroll_steps: f64) {
        let old_zoom = self.zoom;
        self.zoom =
            (old_zoom * ZOOM_PER_SCROLL_STEP.powf(scroll_steps)).clamp(self.min_zoom(), MAX_ZOOM);

        let ratio = self.zoom / old_zoom;
        for (top_left, cursor) in self.top_left.iter_mut().zip(cursor) {
            *top_left = cursor - (cursor - *top_left) * ratio;
        }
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
        let mut view = View::new(image);
        view.set_screen(SCREEN);
        view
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
            view.zoom_at(cursor, 1.0);
            assert_close(image_position(&view, cursor), cursor);
        }
        assert_eq!(view.zoom, ZOOM_PER_SCROLL_STEP.powi(5));
    }

    #[test]
    fn zooming_out_elsewhere_returns_to_the_whole_image() {
        let mut view = view(SCREEN);

        view.zoom_at([100.0, 100.0], 6.0);
        view.zoom_at([3000.0, 2000.0], -20.0);

        assert_eq!(view.image_rect(), WHOLE_SCREEN);
    }

    #[test]
    fn zoom_stops_at_the_maximum() {
        let mut view = view(SCREEN);

        view.zoom_at(CENTER, 1000.0);

        assert_eq!(view.zoom, MAX_ZOOM);
        assert_close(image_position(&view, CENTER), CENTER);
    }

    #[test]
    fn setting_the_same_screen_size_keeps_the_zoom() {
        let mut view = view(SCREEN);

        view.zoom_at(CENTER, 3.0);
        let before = view.image_rect();
        view.set_screen(SCREEN);

        assert_eq!(view.image_rect(), before);
    }
}
