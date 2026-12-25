//! Spring animation. A spring always starts from where things are right now, so any
//! movement can be interrupted or turned around without a jump.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    velocity: f32,
    /// 1 settles without overshoot; lower bounces.
    damping: f32,
    /// Roughly how long it takes to get there, in seconds.
    response: f32,
}

impl Spring {
    pub fn new(value: f32) -> Spring {
        Spring { value, target: value, velocity: 0.0, damping: 1.0, response: 0.32 }
    }

    pub fn to(&mut self, target: f32, damping: f32, response: f32) {
        (self.target, self.damping, self.response) = (target, damping, response);
    }

    pub fn jump(&mut self, value: f32) {
        (self.value, self.target, self.velocity) = (value, value, 0.0);
    }

    pub fn moving(&self) -> bool {
        self.value != self.target || self.velocity != 0.0
    }

    /// Advances the spring. `precision` is the distance that no longer shows on screen.
    pub fn step(&mut self, dt: f32, precision: f32) {
        if !self.moving() {
            return;
        }
        let omega = std::f32::consts::TAU / self.response;
        let (stiffness, friction) = (omega * omega, 2.0 * self.damping * omega);
        // Small steps keep a stiff spring stable even after a slow frame.
        let mut left = dt.clamp(0.0, 0.05);
        while left > 0.0 {
            let h = left.min(0.004);
            self.velocity += (stiffness * (self.target - self.value) - friction * self.velocity) * h;
            self.value += self.velocity * h;
            left -= h;
        }
        if (self.target - self.value).abs() < precision && self.velocity.abs() < precision * 12.0 {
            self.jump(self.target);
        }
    }
}

/// The values that drawings animate, such as a switch knob or a progress bar.
/// Each belongs to an owner (one window), which is redrawn while it moves.
#[derive(Default)]
pub struct Motion {
    springs: RefCell<HashMap<(String, String), Spring>>,
    /// Windows' "show animations" setting is off.
    pub reduced: bool,
}

impl Motion {
    pub fn new(reduced: bool) -> Motion {
        Motion { reduced, ..Motion::default() }
    }

    /// The value to draw now. The first time a name is seen it starts at `initial`.
    pub fn value(&self, owner: &str, name: &str, target: f32, initial: f32) -> f32 {
        if self.reduced {
            return target;
        }
        let mut springs = self.springs.borrow_mut();
        let s = springs.entry((owner.into(), name.into())).or_insert_with(|| Spring::new(initial));
        if s.target != target {
            s.to(target, 0.86, 0.32);
        }
        s.value
    }

    /// Puts a value somewhere, so that it animates from there.
    pub fn jump(&self, owner: &str, name: &str, value: f32) {
        self.springs.borrow_mut().insert((owner.into(), name.into()), Spring::new(value));
    }

    pub fn moving(&self) -> bool {
        self.springs.borrow().values().any(Spring::moving)
    }

    /// Advances everything and says which owners need redrawing.
    pub fn step(&self, dt: f32) -> HashSet<String> {
        let mut changed = HashSet::new();
        for ((owner, _), s) in self.springs.borrow_mut().iter_mut() {
            if s.moving() {
                s.step(dt, 0.004);
                changed.insert(owner.clone());
            }
        }
        changed
    }

    pub fn forget(&self, owner: &str, prefix: &str) {
        self.springs.borrow_mut().retain(|(o, n), _| o != owner || !n.starts_with(prefix));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut Spring) -> (f32, usize) {
        let (mut peak, mut frames) = (s.value, 0);
        while s.moving() && frames < 1000 {
            s.step(1.0 / 60.0, 0.001);
            peak = peak.max(s.value);
            frames += 1;
        }
        (peak, frames)
    }

    #[test]
    fn a_calm_spring_arrives_without_overshoot() {
        let mut s = Spring::new(0.0);
        s.to(1.0, 1.0, 0.3);
        let (peak, frames) = run(&mut s);
        assert_eq!(s.value, 1.0);
        assert!(peak <= 1.001 && frames < 60, "peak {peak}, {frames} frames");
    }

    #[test]
    fn a_bouncy_spring_overshoots_then_settles() {
        let mut s = Spring::new(0.0);
        s.to(1.0, 0.7, 0.3);
        let (peak, _) = run(&mut s);
        assert!(peak > 1.01 && s.value == 1.0);
    }

    #[test]
    fn a_slow_frame_does_not_blow_up() {
        let mut s = Spring::new(0.0);
        s.to(1.0, 0.8, 0.12);
        for _ in 0..100 {
            s.step(3.0, 0.001);
        }
        assert_eq!(s.value, 1.0);
    }
}
