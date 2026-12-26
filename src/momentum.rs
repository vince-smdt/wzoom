//! Keeps the image moving after a drag, slowing down to a stop.

use std::collections::VecDeque;
use std::time::Duration;

use crate::transition::Transition;

/// The speed at the end of a drag is measured over this time.
const SPEED_WINDOW_MS: u32 = 50;

pub struct Momentum {
    transition: Transition,
    /// Distance from letting go to the stop.
    distance: [f64; 2],
    /// Mouse movements of the last `SPEED_WINDOW_MS`, oldest first.
    movements: VecDeque<Movement>,
}

struct Movement {
    position: [f64; 2],
    time: u32,
}

impl Momentum {
    pub fn new(duration: Duration) -> Self {
        Self {
            transition: Transition::new(duration),
            distance: [0.0; 2],
            movements: VecDeque::new(),
        }
    }

    /// Stops moving and forgets the drag so far.
    pub fn stop(&mut self) {
        self.transition.stop();
        self.movements.clear();
    }

    /// Records a mouse movement of a drag. `time` is in milliseconds.
    pub fn track(&mut self, position: [f64; 2], time: u32) {
        self.movements.push_back(Movement { position, time });
        self.forget_old_movements(time);
    }

    /// Starts moving at the speed of the mouse. `advance` performs the movement.
    pub fn release(&mut self, time: u32) {
        self.forget_old_movements(time);
        let (Some(first), Some(last)) = (self.movements.front(), self.movements.back()) else {
            return;
        };
        let elapsed = Duration::from_millis(time.wrapping_sub(first.time).into());
        if elapsed.is_zero() || first.position == last.position {
            return;
        }
        self.distance = [0, 1].map(|axis| {
            let speed = (last.position[axis] - first.position[axis]) / elapsed.as_secs_f64();
            self.transition.distance_from(speed)
        });
        self.transition.restart();
    }

    pub fn is_moving(&self) -> bool {
        self.transition.is_running()
    }

    /// Returns the distance to move after `elapsed`.
    pub fn advance(&mut self, elapsed: Duration) -> [f64; 2] {
        let before = self.transition.remaining();
        self.transition.advance(elapsed);
        let covered = before - self.transition.remaining();
        self.distance.map(|distance| distance * covered)
    }

    fn forget_old_movements(&mut self, now: u32) {
        self.movements
            .retain(|movement| now.wrapping_sub(movement.time) <= SPEED_WINDOW_MS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DURATION: Duration = Duration::from_millis(300);

    /// Drags for 100 ms at 1000 pixels per second to the right and 500 up, starting at `start_time`.
    fn drag(start_time: u32) -> Momentum {
        let mut momentum = Momentum::new(DURATION);
        for step in 0..=10 {
            let distance = f64::from(step) * 10.0;
            let time = start_time.wrapping_add(step * 10);
            momentum.track([distance, -distance / 2.0], time);
        }
        momentum
    }

    #[test]
    fn continues_at_the_speed_of_the_mouse() {
        let mut momentum = drag(0);

        momentum.release(100);
        let [x, y] = momentum.advance(Duration::from_millis(1));

        assert!((x - 1.0).abs() < 0.01, "moved {x}");
        assert!((y + 0.5).abs() < 0.01, "moved {y}");
    }

    #[test]
    fn slows_down_and_stops_on_time() {
        let mut momentum = drag(0);
        momentum.release(100);

        let mut previous = f64::INFINITY;
        let mut total = 0.0;
        for _ in 0..10 {
            let [x, _] = momentum.advance(DURATION / 10);
            assert!(x > 0.0 && x < previous);
            previous = x;
            total += x;
        }
        momentum.advance(DURATION);

        assert!((total - 100.0).abs() < 0.01, "moved {total}");
        assert!(!momentum.is_moving());
        assert_eq!(momentum.advance(DURATION), [0.0, 0.0]);
    }

    #[test]
    fn does_not_move_when_the_mouse_stopped_before_letting_go() {
        let mut momentum = drag(0);

        momentum.release(200);

        assert!(!momentum.is_moving());
    }

    #[test]
    fn works_when_the_time_starts_over() {
        let mut momentum = drag(u32::MAX - 60);

        momentum.release(39);
        let [x, _] = momentum.advance(Duration::from_millis(1));

        assert!((x - 1.0).abs() < 0.01, "moved {x}");
    }

    #[test]
    fn zero_duration_turns_it_off() {
        let mut momentum = drag(0);
        momentum.transition = Transition::new(Duration::ZERO);

        momentum.release(100);

        assert!(!momentum.is_moving());
        assert_eq!(momentum.advance(DURATION), [0.0, 0.0]);
    }
}
