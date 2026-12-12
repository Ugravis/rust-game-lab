//! Driveline: engine, torque converter, automatic gearbox, final drive.
//!
//! The engine is a torque source whose speed follows the driven wheels through the
//! gearbox, never below what the converter lets it reach (idle, stall speed at full
//! throttle). The converter multiplies torque while it slips. Torque is split equally
//! between driven wheels: what open differentials do. No engine inertia yet: it matters
//! with a clutch or locked differentials, out of the current scope.

use std::f32::consts::TAU;

/// rad/s → rpm.
const RAD_TO_RPM: f32 = 60.0 / TAU;

#[derive(Clone, Debug, PartialEq)]
pub struct EngineParams {
    /// Full-throttle torque curve: (rpm, N·m), sorted by rpm. Linear in between.
    pub torque_curve: Vec<(f32, f32)>,
    pub idle_rpm: f32,
    /// Rev limiter: no torque above.
    pub max_rpm: f32,
    /// Engine braking at closed throttle: base + per_rpm × rpm, N·m.
    pub drag_torque: f32,
    pub drag_per_rpm: f32,
}

impl EngineParams {
    /// Full-throttle torque at `rpm`, N·m.
    pub fn torque_at(&self, rpm: f32) -> f32 {
        let curve = &self.torque_curve;
        let (Some(first), Some(last)) = (curve.first(), curve.last()) else {
            return 0.0;
        };
        if rpm >= self.max_rpm {
            return 0.0;
        }
        if rpm <= first.0 {
            return first.1;
        }
        if rpm >= last.0 {
            return last.1;
        }
        let i = curve.partition_point(|point| point.0 <= rpm);
        let (a, b) = (curve[i - 1], curve[i]);
        a.1 + (b.1 - a.1) * (rpm - a.0) / (b.0 - a.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConverterParams {
    /// Engine speed reached at full throttle with the output held, rpm.
    pub stall_rpm: f32,
    /// Torque multiplication with the output held.
    pub max_torque_ratio: f32,
    /// Output / engine speed ratio from which the converter no longer multiplies.
    pub coupling_speed_ratio: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GearboxParams {
    /// Forward ratios, first gear first.
    pub forward: Vec<f32>,
    pub reverse: f32,
    pub final_drive: f32,
    /// Fraction of the torque reaching the wheels.
    pub efficiency: f32,
    /// Upshift engine speed at light and full throttle, rpm.
    pub upshift_rpm: (f32, f32),
    /// Downshift engine speed at light and full throttle, rpm.
    pub downshift_rpm: (f32, f32),
    /// Minimum time between two shifts, s.
    pub shift_delay: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DrivelineParams {
    pub engine: EngineParams,
    pub converter: ConverterParams,
    pub gearbox: GearboxParams,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Forward,
    Reverse,
}

#[derive(Clone, Debug)]
pub struct Driveline {
    pub params: DrivelineParams,
    pub direction: Direction,
    /// Forward gear index, 0: first.
    pub gear: usize,
    /// Engine speed of the last substep, rpm.
    pub engine_rpm: f32,
    shift_timer: f32,
}

impl Driveline {
    pub fn new(params: DrivelineParams) -> Self {
        let engine_rpm = params.engine.idle_rpm;
        Self {
            params,
            direction: Direction::Forward,
            gear: 0,
            engine_rpm,
            shift_timer: 0.0,
        }
    }

    /// Selects forward or reverse. Starts from first gear.
    pub fn set_direction(&mut self, direction: Direction) {
        if self.direction != direction {
            self.direction = direction;
            self.gear = 0;
        }
    }

    /// Overall ratio from the engine to the wheels, signed (negative in reverse).
    pub fn ratio(&self) -> f32 {
        let gearbox = &self.params.gearbox;
        match self.direction {
            Direction::Forward => gearbox.forward[self.gear] * gearbox.final_drive,
            Direction::Reverse => -gearbox.reverse * gearbox.final_drive,
        }
    }

    /// Automatic shifting, once per physics step. `wheel_omega`: mean driven wheel speed.
    pub fn update_gear(&mut self, wheel_omega: f32, throttle: f32, dt: f32) {
        self.shift_timer = (self.shift_timer - dt).max(0.0);
        if self.direction == Direction::Reverse || self.shift_timer > 0.0 {
            return;
        }
        let gearbox = &self.params.gearbox;
        let rpm = wheel_omega * self.ratio() * RAD_TO_RPM;
        let lerp = |(light, full): (f32, f32)| light + (full - light) * throttle;
        if rpm > lerp(gearbox.upshift_rpm) && self.gear + 1 < gearbox.forward.len() {
            self.gear += 1;
        } else if rpm < lerp(gearbox.downshift_rpm) && self.gear > 0 {
            self.gear -= 1;
        } else {
            return;
        }
        self.shift_timer = gearbox.shift_delay;
    }

    /// Total torque delivered to the driven wheels, N·m, for their mean speed
    /// `wheel_omega` (rad/s) and `throttle` in [0, 1]. Updates [`Self::engine_rpm`].
    pub fn wheel_torque(&mut self, wheel_omega: f32, throttle: f32) -> f32 {
        let DrivelineParams {
            engine, converter, ..
        } = &self.params;
        let ratio = self.ratio();
        let output_rpm = wheel_omega * ratio * RAD_TO_RPM;
        let floor = engine.idle_rpm + (converter.stall_rpm - engine.idle_rpm) * throttle;
        let rpm = output_rpm.max(floor);
        self.engine_rpm = rpm;

        let speed_ratio = (output_rpm / rpm).clamp(0.0, 1.0);
        let coupling = (speed_ratio / converter.coupling_speed_ratio).min(1.0);
        let multiplication =
            converter.max_torque_ratio + (1.0 - converter.max_torque_ratio) * coupling;
        let mut engine_torque = throttle * engine.torque_at(rpm) * multiplication;
        // Engine braking reaches the wheels only when they drive the engine above idle.
        if output_rpm > engine.idle_rpm {
            engine_torque -=
                (1.0 - throttle) * (engine.drag_torque + engine.drag_per_rpm * output_rpm);
        }
        engine_torque * ratio * self.params.gearbox.efficiency
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> DrivelineParams {
        DrivelineParams {
            engine: EngineParams {
                torque_curve: vec![(1_000.0, 200.0), (3_000.0, 300.0)],
                idle_rpm: 800.0,
                max_rpm: 6_000.0,
                drag_torque: 20.0,
                drag_per_rpm: 0.01,
            },
            converter: ConverterParams {
                stall_rpm: 2_000.0,
                max_torque_ratio: 2.0,
                coupling_speed_ratio: 0.8,
            },
            gearbox: GearboxParams {
                forward: vec![4.0, 2.0, 1.0],
                reverse: 3.0,
                final_drive: 4.0,
                efficiency: 1.0,
                upshift_rpm: (2_000.0, 5_000.0),
                downshift_rpm: (900.0, 2_400.0),
                shift_delay: 0.5,
            },
        }
    }

    #[test]
    fn curve_interpolates_and_limits() {
        let engine = params().engine;
        assert_eq!(engine.torque_at(2_000.0), 250.0);
        assert_eq!(engine.torque_at(500.0), 200.0);
        assert_eq!(engine.torque_at(6_500.0), 0.0);
    }

    #[test]
    fn converter_multiplies_at_stall() {
        let mut driveline = Driveline::new(params());
        let torque = driveline.wheel_torque(0.0, 1.0);
        assert_eq!(driveline.engine_rpm, 2_000.0);
        // 250 N·m at stall, ×2 converter, ×16 overall ratio.
        assert!((torque - 250.0 * 2.0 * 16.0).abs() < 1e-2);
    }

    #[test]
    fn reverse_pushes_backwards_and_engine_brakes() {
        let mut driveline = Driveline::new(params());
        driveline.set_direction(Direction::Reverse);
        assert!(driveline.wheel_torque(0.0, 1.0) < 0.0);
        driveline.set_direction(Direction::Forward);
        // Wheels driving the engine at 3200 rpm, throttle closed: braking torque.
        assert!(driveline.wheel_torque(3_200.0 / RAD_TO_RPM / 16.0, 0.0) < 0.0);
    }

    #[test]
    fn shifts_up_then_waits() {
        let mut driveline = Driveline::new(params());
        let omega = 5_500.0 / RAD_TO_RPM / 16.0;
        driveline.update_gear(omega, 1.0, 0.01);
        assert_eq!(driveline.gear, 1);
        driveline.update_gear(omega * 4.0, 1.0, 0.01);
        assert_eq!(driveline.gear, 1, "shift delay");
    }
}
