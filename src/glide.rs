//! Moves a positive value smoothly towards a target, quickly at first and then slowing down.

use std::time::Duration;

const SNAP_RATIO: f64 = 1.0001;

pub struct Glide {
    value: f64,
    target: f64,
    /// Each time this passes, the remaining distance shrinks to about a third.
    smoothing: Duration,
}

impl Glide {
    pub fn new(value: f64, smoothing: Duration) -> Self {
        Self {
            value,
            target: value,
            smoothing,
        }
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn is_moving(&self) -> bool {
        self.value != self.target
    }

    /// Changes the value at once.
    pub fn jump_to(&mut self, value: f64) {
        self.value = value;
        self.target = value;
    }

    /// Starts moving towards `target`. `advance` performs the movement.
    pub fn move_to(&mut self, target: f64) {
        self.target = target;
    }

    /// Multiplies the target by `factor`, keeping it between `min` and `max`.
    pub fn scale_target(&mut self, factor: f64, min: f64, max: f64) {
        self.target = (self.target * factor).clamp(min, max);
    }

    /// Moves the value by the amount due after `elapsed`.
    pub fn advance(&mut self, elapsed: Duration) {
        let remaining = if self.smoothing.is_zero() {
            0.0
        } else {
            (-elapsed.div_duration_f64(self.smoothing)).exp()
        };
        let distance = (self.value / self.target).powf(remaining);
        let arrived = (SNAP_RATIO.recip()..SNAP_RATIO).contains(&distance);
        self.value = if arrived {
            self.target
        } else {
            self.target * distance
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_millis(16);

    /// A glide from 1 to 2.
    fn glide(smoothing: Duration) -> Glide {
        let mut glide = Glide::new(1.0, smoothing);
        glide.scale_target(2.0, 0.5, 10.0);
        glide
    }

    #[test]
    fn approaches_the_target_without_overshooting() {
        let mut glide = glide(Duration::from_millis(40));

        let mut frames = 0;
        while glide.is_moving() {
            let previous = glide.value();
            glide.advance(FRAME);
            assert!(glide.value() > previous && glide.value() <= 2.0);
            frames += 1;
        }

        assert_eq!(glide.value(), 2.0);
        assert!((5..30).contains(&frames), "took {frames} frames");
    }

    #[test]
    fn speed_does_not_depend_on_the_frame_rate() {
        let [mut slow, mut fast] = [FRAME; 2].map(|_| glide(Duration::from_millis(40)));

        slow.advance(FRAME);
        fast.advance(FRAME / 2);
        fast.advance(FRAME / 2);

        assert!((slow.value() - fast.value()).abs() < 1e-9);
    }

    #[test]
    fn zero_smoothing_arrives_at_once() {
        let mut glide = glide(Duration::ZERO);

        glide.advance(Duration::ZERO);

        assert_eq!(glide.value(), 2.0);
        assert!(!glide.is_moving());
    }

    #[test]
    fn target_stays_within_its_limits() {
        let mut glide = glide(Duration::ZERO);

        glide.scale_target(1000.0, 0.5, 10.0);
        glide.advance(FRAME);
        assert_eq!(glide.value(), 10.0);

        glide.scale_target(0.0001, 0.5, 10.0);
        glide.advance(FRAME);
        assert_eq!(glide.value(), 0.5);
    }
}
