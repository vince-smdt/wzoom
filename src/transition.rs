//! Times a movement that starts fast, slows down, and ends after a fixed duration.

use std::time::Duration;

/// Higher values make the start faster and the end gentler.
const EASING_POWER: i32 = 3;

pub struct Transition {
    duration: Duration,
    /// Share of the duration that has passed, from 0 to 1.
    progress: f64,
}

impl Transition {
    /// Creates a transition that has already ended.
    pub fn new(duration: Duration) -> Self {
        Self {
            duration,
            progress: 1.0,
        }
    }

    pub fn restart(&mut self) {
        self.progress = if self.duration.is_zero() { 1.0 } else { 0.0 };
    }

    pub fn stop(&mut self) {
        self.progress = 1.0;
    }

    pub fn is_running(&self) -> bool {
        self.progress < 1.0
    }

    pub fn advance(&mut self, elapsed: Duration) {
        if self.is_running() {
            self.progress += elapsed.div_duration_f64(self.duration);
            self.progress = self.progress.min(1.0);
        }
    }

    /// The distance covered when starting at `speed`, in units per second.
    pub fn distance_from(&self, speed: f64) -> f64 {
        speed * self.duration.as_secs_f64() / f64::from(EASING_POWER)
    }

    /// Share of the distance that is left, from 1 at the start to 0 at the end.
    pub fn remaining(&self) -> f64 {
        (1.0 - self.progress).powi(EASING_POWER)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_fast_and_ends_on_time() {
        let mut transition = Transition::new(Duration::from_millis(100));
        assert!(!transition.is_running());

        transition.restart();
        assert_eq!(transition.remaining(), 1.0);

        transition.advance(Duration::from_millis(50));
        assert!(transition.is_running());
        assert_eq!(transition.remaining(), 0.125);

        transition.advance(Duration::from_millis(50));
        assert!(!transition.is_running());
        assert_eq!(transition.remaining(), 0.0);
    }

    #[test]
    fn zero_duration_ends_at_once() {
        let mut transition = Transition::new(Duration::ZERO);

        transition.restart();

        assert!(!transition.is_running());
        assert_eq!(transition.remaining(), 0.0);
    }
}
