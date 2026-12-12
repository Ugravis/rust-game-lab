//! Wheel spin.

/// Advances a wheel's rotation speed (rad/s) by `dt`.
///
/// `torque`: driving torques (engine, ground reaction), N·m, signed. `friction`: magnitude
/// of the resisting torques (brakes, rolling resistance), N·m. Friction can stop the wheel
/// and hold it, never spin it the other way: a held wheel stays exactly at 0.
pub fn integrate_spin(omega: f32, inertia: f32, torque: f32, friction: f32, dt: f32) -> f32 {
    let free = omega + torque * dt / inertia;
    let stop = friction * dt / inertia;
    if free.abs() <= stop {
        0.0
    } else {
        free - stop * free.signum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friction_stops_without_reversing() {
        assert_eq!(integrate_spin(1.0, 1.0, 0.0, 1_000.0, 0.01), 0.0);
        assert_eq!(integrate_spin(-1.0, 1.0, 0.0, 1_000.0, 0.01), 0.0);
    }

    #[test]
    fn friction_holds_against_a_smaller_torque() {
        assert_eq!(integrate_spin(0.0, 1.0, 50.0, 100.0, 0.01), 0.0);
        assert!(integrate_spin(0.0, 1.0, 150.0, 100.0, 0.01) > 0.0);
    }
}
