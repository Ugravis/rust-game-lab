//! Suspension spring and damper, with its end stops.

/// A spring and a damper between a chassis mount and a moving part, along one axis.
///
/// Extension: 0 at full bump (part against the chassis), `travel` at full droop. Beyond
/// either end, a stiff stop (bump stop, droop strap) takes over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringParams {
    /// Usable travel, m.
    pub travel: f32,
    /// N/m.
    pub rate: f32,
    /// Spring force at full droop, N.
    pub preload: f32,
    /// N·s/m, while compressing.
    pub bump_damping: f32,
    /// N·s/m, while extending.
    pub rebound_damping: f32,
    /// Stiffness of the bump stop and of the droop strap, N/m.
    pub stop_rate: f32,
    /// Damping of the stops, N·s/m. Keeps them from bouncing.
    pub stop_damping: f32,
}

impl SpringParams {
    /// Force pushing the part away from the chassis (towards droop), N. `rate` is the
    /// extension speed, m/s. Negative when the droop strap pulls the part back.
    pub fn force(&self, extension: f32, rate: f32) -> f32 {
        let spring = self.preload + self.rate * (self.travel - extension);
        let damping = if rate > 0.0 {
            self.rebound_damping
        } else {
            self.bump_damping
        };
        let mut force = spring - damping * rate;
        if extension < 0.0 {
            force += -extension * self.stop_rate - rate * self.stop_damping;
        } else if extension > self.travel {
            force -= (extension - self.travel) * self.stop_rate + rate * self.stop_damping;
        }
        force
    }

    /// Spring force at rest at `extension`, N (no damping, no stop).
    pub fn static_force(&self, extension: f32) -> f32 {
        self.preload + self.rate * (self.travel - extension)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPRING: SpringParams = SpringParams {
        travel: 0.2,
        rate: 30_000.0,
        preload: 1_000.0,
        bump_damping: 2_000.0,
        rebound_damping: 4_000.0,
        stop_rate: 300_000.0,
        stop_damping: 3_000.0,
    };

    #[test]
    fn preload_at_full_droop_and_rate_inside_travel() {
        assert_eq!(SPRING.force(0.2, 0.0), 1_000.0);
        assert!((SPRING.force(0.1, 0.0) - 4_000.0).abs() < 1e-3);
    }

    #[test]
    fn damping_depends_on_direction() {
        let base = SPRING.force(0.1, 0.0);
        assert!((SPRING.force(0.1, -0.1) - (base + 200.0)).abs() < 1e-3);
        assert!((SPRING.force(0.1, 0.1) - (base - 400.0)).abs() < 1e-3);
    }

    #[test]
    fn stops_take_over_beyond_travel() {
        assert!(SPRING.force(-0.01, 0.0) > SPRING.force(0.0, 0.0) + 2_900.0);
        // Strap: pulls the part back once past full droop.
        assert!(SPRING.force(0.21, 0.0) < SPRING.force(0.2, 0.0) - 2_900.0);
    }
}
