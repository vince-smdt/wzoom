//! Moves a positive value smoothly to a target, quickly at first and then slowing down.

use std::time::Duration;

use crate::transition::Transition;

pub struct Glide {
    start: f64,
    target: f64,
    transition: Transition,
}

impl Glide {
    pub fn new(value: f64, duration: Duration) -> Self {
        Self {
            start: value,
            target: value,
            transition: Transition::new(duration),
        }
    }

    /// The current value. Equal amounts of the way multiply it by equal factors.
    pub fn value(&self) -> f64 {
        self.target * (self.start / self.target).powf(self.transition.remaining())
    }

    pub fn is_moving(&self) -> bool {
        self.transition.is_running()
    }

    /// Changes the value at once.
    pub fn jump_to(&mut self, value: f64) {
        self.start = value;
        self.target = value;
        self.transition.stop();
    }

    /// Starts moving from the current value to `target`. `advance` performs the movement.
    pub fn move_to(&mut self, target: f64) {
        if target != self.target {
            self.start = self.value();
            self.target = target;
            self.transition.restart();
        }
    }

    /// Multiplies the target by `factor`, keeping it between `min` and `max`.
    pub fn scale_target(&mut self, factor: f64, min: f64, max: f64) {
        self.move_to((self.target * factor).clamp(min, max));
    }

    pub fn advance(&mut self, elapsed: Duration) {
        self.transition.advance(elapsed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DURATION: Duration = Duration::from_millis(150);
    const FRAME: Duration = Duration::from_millis(15);

    /// A glide from 1 to 2.
    fn glide(duration: Duration) -> Glide {
        let mut glide = Glide::new(1.0, duration);
        glide.move_to(2.0);
        glide
    }

    #[test]
    fn approaches_the_target_without_overshooting() {
        let mut glide = glide(DURATION);

        for _ in 0..9 {
            let previous = glide.value();
            glide.advance(FRAME);
            assert!(glide.value() > previous && glide.value() < 2.0);
        }
        glide.advance(2 * FRAME);

        assert_eq!(glide.value(), 2.0);
        assert!(!glide.is_moving());
    }

    #[test]
    fn speed_does_not_depend_on_the_frame_rate() {
        let [mut slow, mut fast] = [DURATION; 2].map(glide);

        slow.advance(FRAME);
        fast.advance(FRAME / 2);
        fast.advance(FRAME / 2);

        assert!((slow.value() - fast.value()).abs() < 1e-9);
    }

    #[test]
    fn new_target_continues_from_the_current_value() {
        let mut glide = glide(DURATION);
        glide.advance(4 * FRAME);
        let value = glide.value();

        glide.move_to(0.5);
        assert!((glide.value() - value).abs() < 1e-9);

        glide.advance(DURATION);
        assert_eq!(glide.value(), 0.5);
    }

    #[test]
    fn same_target_does_not_restart_the_movement() {
        let mut glide = glide(DURATION);

        glide.advance(DURATION / 2);
        glide.move_to(2.0);
        glide.advance(DURATION / 2);

        assert!(!glide.is_moving());
    }

    #[test]
    fn zero_duration_arrives_at_once() {
        let glide = glide(Duration::ZERO);

        assert_eq!(glide.value(), 2.0);
        assert!(!glide.is_moving());
    }

    #[test]
    fn target_stays_within_its_limits() {
        let mut glide = glide(Duration::ZERO);

        glide.scale_target(1000.0, 0.5, 10.0);
        assert_eq!(glide.value(), 10.0);

        glide.scale_target(0.0001, 0.5, 10.0);
        assert_eq!(glide.value(), 0.5);
    }
}
