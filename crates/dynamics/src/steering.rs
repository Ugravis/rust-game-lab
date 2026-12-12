//! Steering: rate-limited command and Ackermann geometry.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteeringParams {
    /// Angle of the virtual center wheel at full lock, rad. The inner wheel turns more.
    pub max_angle: f32,
    /// Command speed towards a lock, full locks per second.
    pub rate: f32,
    /// Command speed back to center, full locks per second.
    pub return_rate: f32,
}

/// Current steering command, in [-1, 1] (positive: left).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steering {
    pub command: f32,
}

impl Steering {
    /// Moves the command towards `target` (in [-1, 1]) at the rate limits.
    pub fn update(&mut self, params: &SteeringParams, target: f32, dt: f32) {
        let target = target.clamp(-1.0, 1.0);
        let returning = target.abs() < self.command.abs() || target * self.command < 0.0;
        let rate = if returning {
            params.return_rate
        } else {
            params.rate
        };
        let step = rate * dt;
        self.command += (target - self.command).clamp(-step, step);
    }

    /// Angle of the virtual center wheel, rad (positive: left).
    pub fn angle(&self, params: &SteeringParams) -> f32 {
        self.command * params.max_angle
    }
}

/// Ackermann steer angle (rad, positive: left) of a wheel at lateral position `lateral`
/// (m, +x right) and `ahead` meters in front of the turn center's axle, for a virtual
/// center wheel at `wheelbase` turned by `angle`.
pub fn ackermann(angle: f32, wheelbase: f32, lateral: f32, ahead: f32) -> f32 {
    if angle.abs() < 1e-6 {
        return 0.0;
    }
    // Signed turn radius at the turn center's axle: positive turns left, center at -x.
    let radius = wheelbase / angle.tan();
    (ahead / (lateral + radius)).atan()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inner_wheel_turns_more() {
        let angle = 0.5;
        let left = ackermann(angle, 3.2, -0.84, 3.2);
        let right = ackermann(angle, 3.2, 0.84, 3.2);
        assert!(left > angle && right < angle && right > 0.0);
        // Mirror for a right turn.
        assert!((ackermann(-angle, 3.2, 0.84, 3.2) + left).abs() < 1e-6);
    }

    #[test]
    fn command_is_rate_limited() {
        let params = SteeringParams {
            max_angle: 0.5,
            rate: 2.0,
            return_rate: 4.0,
        };
        let mut steering = Steering::default();
        steering.update(&params, 1.0, 0.1);
        assert!((steering.command - 0.2).abs() < 1e-6);
        steering.update(&params, 0.0, 0.1);
        assert_eq!(steering.command, 0.0);
    }
}
