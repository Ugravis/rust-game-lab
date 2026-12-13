//! Driveline: engine, torque converter, automatic gearbox, final drive.
//!
//! The engine is a flywheel: its speed is integrated from its own torque (throttle, drag,
//! idle governor) and the load of the converter's pump. Ignition off, only its drag is
//! left; on, the governor brings it to idle (no separate starter). The converter couples
//! it to the gearbox through its fluid: it slips, multiplies torque while it slips a lot,
//! and transmits nothing at equal speeds. Hence revs that lag the throttle, and a free
//! engine in neutral. Throttle closed, a launch clutch behind the converter opens as soon
//! as the engine would drive: no idle creep, a released vehicle rolls to a stop; engine
//! braking stays. From a given gear and speed, the lock-up clutch ties the engine to the
//! gearbox: direct drive, and real engine braking. Torque is split equally between driven
//! wheels: what open differentials do.

use std::f32::consts::TAU;

/// rad/s → rpm.
const RAD_TO_RPM: f32 = 60.0 / TAU;
/// Below idle, the idle governor opens the throttle fully over this many rpm.
const IDLE_GOVERNOR_RPM: f32 = 300.0;
/// Slip of the lock-up clutch at its full torque, rad/s: a stiff but smooth clutch.
const LOCKUP_FULL_SLIP: f32 = 8.0;
/// The lock-up clutch releases below this share of its engagement speed: no hunting.
const LOCKUP_RELEASE: f32 = 0.85;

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
    /// Rotating inertia of the crankshaft, flywheel and converter pump, kg·m².
    pub inertia: f32,
}

impl EngineParams {
    /// Internal friction and pumping losses at `rpm`, N·m.
    pub fn drag_at(&self, rpm: f32) -> f32 {
        self.drag_torque + self.drag_per_rpm * rpm
    }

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
    /// Output / engine speed ratio from which the converter no longer multiplies. Above
    /// it, the transmitted torque falls to 0 at equal speeds.
    pub coupling_speed_ratio: f32,
    /// Lowest forward gear (1: first) where the lock-up clutch engages; 0: never.
    pub lockup_gear: usize,
    /// Gearbox input speed from which it engages, rpm.
    pub lockup_rpm: f32,
    /// Torque the lock-up clutch transmits before slipping, N·m.
    pub lockup_torque: f32,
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
    Forward,
    Reverse,
    /// Gearbox disconnected: the engine turns free, the wheels too.
    #[default]
    Neutral,
}

/// What the driveline sends to the driven wheels over one substep.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriveTorque {
    /// Total torque, N·m, to split between the driven wheels.
    pub torque: f32,
    /// How fast that torque drops as their mean speed rises, N·m per rad/s: lets the
    /// wheels integrate the converter implicitly, as they do their tires.
    pub damping: f32,
}

/// Converter torques for one pair of speeds, and their slopes.
#[derive(Clone, Copy, Debug, Default)]
struct Coupling {
    /// Load on the engine, N·m.
    pump: f32,
    /// Torque into the gearbox, N·m.
    turbine: f32,
    /// d pump / d engine speed, ≥ 0.
    pump_slope: f32,
    /// −d turbine / d turbine speed, ≥ 0.
    turbine_slope: f32,
}

#[derive(Clone, Debug)]
pub struct Driveline {
    pub params: DrivelineParams,
    pub direction: Direction,
    /// Forward gear index, 0: first.
    pub gear: usize,
    /// Engine speed, rpm.
    pub engine_rpm: f32,
    /// Engine running (combustion, idle governor).
    pub ignition: bool,
    /// Lock-up clutch engaged.
    pub locked_up: bool,
    /// Engine load: share of its full torque asked for, idle governor included, [0, 1].
    pub load: f32,
    shift_timer: f32,
    /// Engine speed, rad/s: the integrated state.
    engine_speed: f32,
    /// Converter capacity: pump torque = capacity × engine speed² while the turbine is
    /// held. Set by the stall speed: there, it matches the engine's full torque.
    capacity: f32,
}

impl Driveline {
    /// Engine stopped, neutral, first gear.
    pub fn new(params: DrivelineParams) -> Self {
        let mut driveline = Self {
            params,
            direction: Direction::default(),
            gear: 0,
            engine_rpm: 0.0,
            ignition: false,
            locked_up: false,
            load: 0.0,
            shift_timer: 0.0,
            engine_speed: 0.0,
            capacity: 0.0,
        };
        driveline.set_params(driveline.params.clone());
        driveline
    }

    /// Swaps the parameters (live tuning), keeping the state.
    pub fn set_params(&mut self, params: DrivelineParams) {
        let stall = params.converter.stall_rpm / RAD_TO_RPM;
        self.capacity = if stall > 0.0 {
            params.engine.torque_at(params.converter.stall_rpm) / (stall * stall)
        } else {
            0.0
        };
        self.gear = self
            .gear
            .min(params.gearbox.forward.len().saturating_sub(1));
        self.params = params;
    }

    /// Selects forward, reverse or neutral. Starts from first gear.
    pub fn set_direction(&mut self, direction: Direction) {
        if self.direction != direction {
            self.direction = direction;
            self.gear = 0;
        }
    }

    /// Overall ratio from the engine to the wheels, signed (negative in reverse, 0 in
    /// neutral).
    pub fn ratio(&self) -> f32 {
        let gearbox = &self.params.gearbox;
        match self.direction {
            Direction::Forward => gearbox.forward[self.gear] * gearbox.final_drive,
            Direction::Reverse => -gearbox.reverse * gearbox.final_drive,
            Direction::Neutral => 0.0,
        }
    }

    /// Automatic shifting, once per physics step. `wheel_omega`: mean driven wheel speed.
    pub fn update_gear(&mut self, wheel_omega: f32, throttle: f32, dt: f32) {
        self.shift_timer = (self.shift_timer - dt).max(0.0);
        if self.direction != Direction::Forward || self.shift_timer > 0.0 {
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

    /// Advances the engine by `dt` and returns the torque to the driven wheels, for
    /// their mean speed `wheel_omega` (rad/s) and `throttle` in [0, 1].
    pub fn wheel_torque(&mut self, wheel_omega: f32, throttle: f32, dt: f32) -> DriveTorque {
        let ratio = self.ratio();
        let turbine = wheel_omega * ratio;
        self.update_lockup(turbine);
        let engine = &self.params.engine;
        let rpm = self.engine_rpm;
        let pedal = throttle;
        let throttle = if self.ignition {
            let governor = ((engine.idle_rpm - rpm) / IDLE_GOVERNOR_RPM).clamp(0.0, 1.0);
            throttle.clamp(0.0, 1.0).max(governor)
        } else {
            0.0
        };
        self.load = throttle;
        let engine_torque =
            throttle * engine.torque_at(rpm) - (1.0 - throttle) * engine.drag_at(rpm);

        let coupling = if ratio == 0.0 {
            Coupling::default()
        } else {
            let mut coupling = self.converter(self.engine_speed, turbine);
            if self.locked_up {
                self.lockup(&mut coupling, self.engine_speed - turbine);
            }
            // Launch clutch: throttle closed, it passes engine braking only.
            if pedal <= 0.0 && coupling.turbine > 0.0 {
                Coupling::default()
            } else {
                coupling
            }
        };
        // Implicit in the engine speed through the pump load: stable on a light engine.
        let inertia = engine.inertia + dt * coupling.pump_slope;
        self.engine_speed =
            (self.engine_speed + dt * (engine_torque - coupling.pump) / inertia).max(0.0);
        self.engine_rpm = self.engine_speed * RAD_TO_RPM;

        let efficiency = self.params.gearbox.efficiency;
        DriveTorque {
            torque: coupling.turbine * ratio * efficiency,
            damping: coupling.turbine_slope * ratio * ratio * efficiency,
        }
    }

    fn update_lockup(&mut self, turbine: f32) {
        let converter = &self.params.converter;
        let allowed = self.direction == Direction::Forward
            && converter.lockup_gear > 0
            && self.gear + 1 >= converter.lockup_gear;
        let rpm = turbine * RAD_TO_RPM;
        self.locked_up = allowed
            && if self.locked_up {
                rpm > converter.lockup_rpm * LOCKUP_RELEASE
            } else {
                rpm > converter.lockup_rpm
            };
    }

    /// Adds the lock-up clutch to the converter: torque proportional to the slip up to
    /// its capacity, in parallel with the fluid.
    fn lockup(&self, coupling: &mut Coupling, slip: f32) {
        let capacity = self.params.converter.lockup_torque;
        let stiffness = capacity / LOCKUP_FULL_SLIP;
        let torque = (stiffness * slip).clamp(-capacity, capacity);
        coupling.pump += torque;
        coupling.turbine += torque;
        if torque.abs() < capacity {
            coupling.pump_slope += stiffness;
            coupling.turbine_slope += stiffness;
        }
    }

    /// Converter torques for pump (engine) and turbine (gearbox input) speeds, rad/s.
    ///
    /// Below the coupling speed ratio: the pump absorbs capacity × pump², the turbine gets
    /// it multiplied (up to `max_torque_ratio` with the turbine held). Above: the torque
    /// falls linearly to 0 at equal speeds. Turbine faster than the pump (engine braking):
    /// the mirror image, driven by the turbine.
    fn converter(&self, pump: f32, turbine: f32) -> Coupling {
        let ConverterParams {
            max_torque_ratio,
            coupling_speed_ratio: knee,
            ..
        } = self.params.converter;
        let c = self.capacity;
        let span = (1.0 - knee).max(1e-3);
        if turbine >= pump {
            // Overrun: the wheels drive the engine.
            let slip = (turbine - pump) / (span * turbine.max(1e-3));
            if slip >= 1.0 {
                let torque = -c * turbine * turbine;
                return Coupling {
                    pump: torque,
                    turbine: torque,
                    pump_slope: 0.0,
                    turbine_slope: 2.0 * c * turbine,
                };
            }
            let torque = -c * turbine * (turbine - pump) / span;
            return Coupling {
                pump: torque,
                turbine: torque,
                pump_slope: c * turbine / span,
                turbine_slope: c * (2.0 * turbine - pump) / span,
            };
        }
        let speed_ratio = turbine / pump;
        if speed_ratio >= knee {
            let torque = c * pump * (pump - turbine) / span;
            return Coupling {
                pump: torque,
                turbine: torque,
                pump_slope: c * (2.0 * pump - turbine) / span,
                turbine_slope: c * pump / span,
            };
        }
        let absorbed = c * pump * pump;
        let multiplication =
            max_torque_ratio + (1.0 - max_torque_ratio) * speed_ratio.max(0.0) / knee;
        Coupling {
            pump: absorbed,
            turbine: absorbed * multiplication,
            pump_slope: 2.0 * c * pump,
            turbine_slope: if speed_ratio > 0.0 {
                (max_torque_ratio - 1.0) * c * pump / knee
            } else {
                0.0
            },
        }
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
                inertia: 0.2,
            },
            converter: ConverterParams {
                stall_rpm: 2_000.0,
                max_torque_ratio: 2.0,
                coupling_speed_ratio: 0.8,
                lockup_gear: 3,
                lockup_rpm: 1_200.0,
                lockup_torque: 600.0,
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

    const DT: f32 = 1.0 / 512.0;

    /// Runs the driveline for `seconds` with the wheels at `omega`; last wheel torque.
    fn run(driveline: &mut Driveline, omega: f32, throttle: f32, seconds: f32) -> f32 {
        let mut torque = 0.0;
        for _ in 0..(seconds / DT) as u32 {
            torque = driveline.wheel_torque(omega, throttle, DT).torque;
        }
        torque
    }

    /// Engine started, idling in `direction`.
    fn running(direction: Direction) -> Driveline {
        let mut driveline = Driveline::new(params());
        driveline.ignition = true;
        driveline.set_direction(direction);
        run(&mut driveline, 0.0, 0.0, 2.0);
        driveline
    }

    #[test]
    fn converter_multiplies_at_stall() {
        let mut driveline = running(Direction::Forward);
        let torque = run(&mut driveline, 0.0, 1.0, 3.0);
        assert!(
            (driveline.engine_rpm - 2_000.0).abs() < 20.0,
            "{}",
            driveline.engine_rpm
        );
        // 250 N·m at stall, ×2 converter, ×16 overall ratio.
        let expected = 250.0 * 2.0 * 16.0;
        assert!((torque - expected).abs() < 0.03 * expected, "{torque}");
    }

    #[test]
    fn engine_spins_up_and_down_with_inertia() {
        let mut driveline = running(Direction::Neutral);
        // Neutral: free engine, nothing to the wheels.
        let torque = driveline.wheel_torque(0.0, 1.0, DT).torque;
        assert_eq!(torque, 0.0);
        assert!(driveline.engine_rpm < 850.0, "revs lag the throttle");
        run(&mut driveline, 0.0, 1.0, 1.0);
        assert!(driveline.engine_rpm > 5_000.0, "{}", driveline.engine_rpm);
        run(&mut driveline, 0.0, 0.0, 6.0);
        assert!((driveline.engine_rpm - 800.0).abs() < 60.0, "back to idle");
    }

    #[test]
    fn idles_in_gear_without_creeping() {
        let mut driveline = running(Direction::Forward);
        let torque = run(&mut driveline, 0.0, 0.0, 1.0);
        assert!(driveline.engine_rpm > 650.0, "governor keeps it running");
        assert_eq!(torque, 0.0, "launch clutch open");
        assert!(
            run(&mut driveline, 0.0, 0.1, 0.5) > 0.0,
            "a touch of throttle drives"
        );
    }

    #[test]
    fn reverse_pushes_backwards_and_engine_brakes() {
        let mut driveline = running(Direction::Reverse);
        assert!(run(&mut driveline, 0.0, 1.0, 0.5) < 0.0);
        driveline.set_direction(Direction::Forward);
        // Wheels driving the engine at 3200 rpm, throttle closed: braking torque.
        assert!(run(&mut driveline, 3_200.0 / RAD_TO_RPM / 16.0, 0.0, 0.5) < 0.0);
    }

    #[test]
    fn ignition_starts_and_stops_the_engine() {
        let mut driveline = Driveline::new(params());
        assert_eq!(run(&mut driveline, 0.0, 1.0, 1.0), 0.0);
        assert_eq!(driveline.engine_rpm, 0.0, "off: throttle does nothing");
        driveline.ignition = true;
        run(&mut driveline, 0.0, 0.0, 1.0);
        assert!(
            (driveline.engine_rpm - 800.0).abs() < 80.0,
            "{}",
            driveline.engine_rpm
        );
        driveline.ignition = false;
        run(&mut driveline, 0.0, 0.0, 3.0);
        assert_eq!(driveline.engine_rpm, 0.0);
    }

    #[test]
    fn lockup_ties_the_engine_and_brakes() {
        let mut driveline = running(Direction::Forward);
        driveline.gear = 2;
        // Third gear, ratio 4: gearbox input at 2400 rpm.
        let omega = 2_400.0 / RAD_TO_RPM / 4.0;
        let torque = run(&mut driveline, omega, 0.0, 2.0);
        assert!(driveline.locked_up);
        assert!(
            (driveline.engine_rpm - 2_400.0).abs() < 50.0,
            "{}",
            driveline.engine_rpm
        );
        // Engine drag at 2400 rpm (44 N·m) × 4.
        assert!(torque < -150.0, "{torque}");
        driveline.gear = 1;
        run(&mut driveline, omega, 0.0, 0.1);
        assert!(!driveline.locked_up, "second gear: converter only");
    }

    #[test]
    fn shifts_up_then_waits() {
        let mut driveline = Driveline::new(params());
        driveline.set_direction(Direction::Forward);
        let omega = 5_500.0 / RAD_TO_RPM / 16.0;
        driveline.update_gear(omega, 1.0, 0.01);
        assert_eq!(driveline.gear, 1);
        driveline.update_gear(omega * 4.0, 1.0, 0.01);
        assert_eq!(driveline.gear, 1, "shift delay");
    }
}
