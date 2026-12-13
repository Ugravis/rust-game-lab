//! Steering: rate-limited command, lock reduced with speed, and Ackermann geometry.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteeringParams {
    /// Angle of the virtual center wheel at full lock, rad. The inner wheel turns more.
    pub max_angle: f32,
    /// Command speed towards a lock, full locks per second.
    pub rate: f32,
    /// Command speed back to center, full locks per second.
    pub return_rate: f32,
    /// Speed from which the lock is reduced to `high_speed_lock`, m/s; 0: never reduced.
    /// A driver assist (speed-sensitive steering ratio): a full key press at speed asks
    /// for a usable angle, and the wheels turn slower.
    pub high_speed: f32,
    /// Share of the lock left at `high_speed` and above, in (0, 1].
    pub high_speed_lock: f32,
}

impl SteeringParams {
    /// Share of the lock available at `speed` (m/s): 1 at rest, down to `high_speed_lock`
    /// at `high_speed`, smoothly.
    pub fn lock_at(&self, speed: f32) -> f32 {
        if self.high_speed <= 0.0 {
            return 1.0;
        }
        let x = (speed.abs() / self.high_speed).min(1.0);
        1.0 - (1.0 - self.high_speed_lock) * x * x * (3.0 - 2.0 * x)
    }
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

    /// Angle of the virtual center wheel at `speed` (m/s), rad (positive: left).
    pub fn angle(&self, params: &SteeringParams, speed: f32) -> f32 {
        self.command * params.max_angle * params.lock_at(speed)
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
            high_speed: 0.0,
            high_speed_lock: 1.0,
        };
        let mut steering = Steering::default();
        steering.update(&params, 1.0, 0.1);
        assert!((steering.command - 0.2).abs() < 1e-6);
        steering.update(&params, 0.0, 0.1);
        assert_eq!(steering.command, 0.0);
    }

    #[test]
    fn lock_shrinks_with_speed() {
        let params = SteeringParams {
            max_angle: 0.5,
            rate: 2.0,
            return_rate: 4.0,
            high_speed: 25.0,
            high_speed_lock: 0.3,
        };
        let steering = Steering { command: 1.0 };
        assert_eq!(steering.angle(&params, 0.0), 0.5);
        let mid = steering.angle(&params, 12.5);
        assert!(mid < 0.5 && mid > 0.15);
        assert!(
            (steering.angle(&params, -40.0) - 0.15).abs() < 1e-6,
            "reverse too"
        );
    }
}
