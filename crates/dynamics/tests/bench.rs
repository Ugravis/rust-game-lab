//! Headless test benches: a pickup on analytic ground, with a minimal rigid-body chassis
//! standing in for the physics engine. Fixed step 64 Hz, 8 substeps, as in the game.

use dynamics::glam::{Quat, Vec3};
use dynamics::{
    AxleSpec, ChassisLoad, ChassisState, Controls, ConverterParams, Direction, DrivelineParams,
    EngineParams, GearboxParams, GroundPlane, RunningGear, RunningGearSpec, SpringKind,
    SpringParams, SteeringParams, SuspensionSpec, TireParams, WheelSpec,
};

const DT: f32 = 1.0 / 64.0;
const SUBSTEPS: u32 = 8;
const GRAVITY: Vec3 = Vec3::new(0.0, -9.81, 0.0);
const SPRUNG_MASS: f32 = 1900.0;
const INERTIA: Vec3 = Vec3::new(3400.0, 3700.0, 750.0);
const CENTER_OF_MASS: Vec3 = Vec3::new(0.0, 0.42, -0.15);
/// Engine running, in drive, parking brake off, no pedal.
const DRIVE: Controls = Controls {
    throttle: 0.0,
    brake: 0.0,
    steer: 0.0,
    handbrake: false,
    ignition: true,
    direction: Direction::Forward,
};

/// Chassis integrated with semi-implicit Euler, gravity included.
struct Body {
    position: Vec3,
    rotation: Quat,
    linear_velocity: Vec3,
    angular_velocity: Vec3,
}

impl Body {
    fn state(&self) -> ChassisState {
        ChassisState {
            position: self.position,
            rotation: self.rotation,
            center_of_mass: self.position + self.rotation * CENTER_OF_MASS,
            linear_velocity: self.linear_velocity,
            angular_velocity: self.angular_velocity,
        }
    }

    fn integrate(&mut self, load: ChassisLoad) {
        self.linear_velocity += (load.force / SPRUNG_MASS + GRAVITY) * DT;
        let local_torque = self.rotation.inverse() * load.torque;
        self.angular_velocity += self.rotation * (local_torque / INERTIA) * DT;
        let com = self.position + self.rotation * CENTER_OF_MASS + self.linear_velocity * DT;
        self.rotation =
            (Quat::from_scaled_axis(self.angular_velocity * DT) * self.rotation).normalize();
        self.position = com - self.rotation * CENTER_OF_MASS;
    }
}

/// Infinite plane through the origin.
fn probe(gear: &RunningGear, body: &Body, normal: Vec3) -> Vec<Option<GroundPlane>> {
    let down = body.rotation * Vec3::NEG_Y;
    gear.probes()
        .map(|probe| {
            let origin = body.position + body.rotation * probe.origin;
            let distance = -origin.dot(normal) / down.dot(normal);
            (0.0..=probe.length)
                .contains(&distance)
                .then_some(GroundPlane {
                    point: origin + down * distance,
                    normal,
                })
        })
        .collect()
}

fn tire() -> TireParams {
    TireParams {
        radius: 0.39,
        width: 0.27,
        vertical_rate: 240_000.0,
        vertical_damping: 400.0,
        slip_stiffness: 75_000.0,
        cornering_stiffness: 60_000.0,
        longitudinal_relaxation: 0.15,
        lateral_relaxation: 0.4,
        carcass_damping: 6_000.0,
        friction: 1.0,
        reference_load: 5_000.0,
        load_sensitivity: 0.12,
        rolling_resistance: 0.015,
    }
}

fn spring(travel: f32, rate: f32, preload: f32) -> SpringParams {
    SpringParams {
        travel,
        rate,
        preload,
        bump_damping: 2_400.0,
        rebound_damping: 4_800.0,
        stop_rate: 300_000.0,
        stop_damping: 3_000.0,
        friction: 0.0,
        kind: SpringKind::Coil,
    }
}

/// Suspension layouts of the test pickup.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Layout {
    Independent,
    /// Rigid axles on coil springs.
    Rigid,
    /// Rigid axles on leaf springs.
    Leaf,
}

const LAYOUTS: [Layout; 3] = [Layout::Independent, Layout::Rigid, Layout::Leaf];

fn pickup(layout: Layout) -> RunningGearSpec {
    let axle = |position: f32, front: bool| {
        let travel = if front { 0.22 } else { 0.24 };
        let (rate, preload) = if front {
            (34_000.0, 2_100.0)
        } else {
            (40_000.0, 380.0)
        };
        let mut spring = spring(travel, rate, preload);
        if layout == Layout::Leaf {
            spring.friction = 500.0;
            spring.kind = SpringKind::Leaf;
        }
        AxleSpec {
            position,
            track: 1.68,
            bump_height: 0.6 * travel,
            steered: front,
            driven: !front,
            brake_torque: if front { 2_600.0 } else { 1_600.0 },
            handbrake_torque: if front { 0.0 } else { 2_200.0 },
            anti_roll_rate: 0.0,
            roll_center_height: 0.0,
            wheel: WheelSpec {
                tire: tire(),
                mass: 38.0,
                inertia: 1.5,
            },
            suspension: if layout != Layout::Independent {
                SuspensionSpec::Rigid {
                    spring,
                    spring_track: 1.1,
                    axle_mass: 110.0,
                    roll_inertia: 30.0,
                }
            } else {
                SuspensionSpec::Independent {
                    spring,
                    unsprung_mass: 30.0,
                }
            },
        }
    };
    RunningGearSpec {
        axles: vec![axle(-1.6, true), axle(1.6, false)],
        steering: SteeringParams {
            max_angle: 32.0_f32.to_radians(),
            rate: 2.0,
            return_rate: 3.0,
            high_speed: 25.0,
            high_speed_lock: 0.3,
        },
        driveline: DrivelineParams {
            engine: EngineParams {
                torque_curve: vec![(800.0, 240.0), (2_500.0, 340.0), (5_000.0, 330.0)],
                idle_rpm: 750.0,
                max_rpm: 6_000.0,
                drag_torque: 40.0,
                drag_per_rpm: 0.012,
                inertia: 0.25,
            },
            converter: ConverterParams {
                stall_rpm: 2_300.0,
                max_torque_ratio: 2.0,
                coupling_speed_ratio: 0.85,
                lockup_gear: 3,
                lockup_rpm: 1_300.0,
                lockup_torque: 700.0,
            },
            gearbox: GearboxParams {
                forward: vec![4.17, 2.34, 1.52, 1.14, 0.87, 0.69],
                reverse: 3.4,
                final_drive: 3.73,
                efficiency: 0.88,
                upshift_rpm: (2_200.0, 5_300.0),
                downshift_rpm: (1_100.0, 2_800.0),
                shift_delay: 0.4,
            },
        },
        drag_area: 1.4,
    }
}

struct Bench {
    gear: RunningGear,
    body: Body,
    normal: Vec3,
}

impl Bench {
    /// Vehicle on a slope rising towards its front (-z) by `grade` (0.3: 30 %).
    fn new(layout: Layout, grade: f32) -> Self {
        Self::with(pickup(layout), grade)
    }

    fn with(spec: RunningGearSpec, grade: f32) -> Self {
        let gear = RunningGear::new(spec);
        let tilt = Quat::from_rotation_x(grade.atan());
        let body = Body {
            position: tilt * Vec3::Y * gear.ride_height(),
            rotation: tilt,
            linear_velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
        };
        Self {
            gear,
            body,
            normal: tilt * Vec3::Y,
        }
    }

    fn run(&mut self, seconds: f32, controls: Controls) {
        for _ in 0..(seconds / DT).round() as u32 {
            let ground = probe(&self.gear, &self.body, self.normal);
            let load = self.gear.step(
                &self.body.state(),
                &ground,
                &controls,
                GRAVITY,
                DT,
                SUBSTEPS,
            );
            self.body.integrate(load);
        }
    }

    fn forward_speed(&self) -> f32 {
        self.body
            .linear_velocity
            .dot(self.body.rotation * Vec3::NEG_Z)
    }

    /// Body roll, rad (positive: right side down).
    fn roll(&self) -> f32 {
        -(self.body.rotation * Vec3::X).y.asin()
    }

    fn total_load(&self) -> f32 {
        self.gear
            .axles()
            .iter()
            .flat_map(|axle| axle.wheels.iter())
            .map(|wheel| wheel.load)
            .sum()
    }

    fn unsprung_mass(&self) -> f32 {
        self.gear
            .spec()
            .axles
            .iter()
            .map(|axle| {
                2.0 * axle.wheel.mass
                    + match axle.suspension {
                        SuspensionSpec::Independent { unsprung_mass, .. } => 2.0 * unsprung_mass,
                        SuspensionSpec::Rigid { axle_mass, .. } => axle_mass,
                    }
            })
            .sum()
    }
}

fn settles_on_flat(layout: Layout) {
    let mut bench = Bench::new(layout, 0.0);
    bench.run(5.0, Controls::default());
    let start = bench.body.position;
    bench.run(2.0, Controls::default());
    let drift = (bench.body.position - start).length();
    assert!(drift < 0.005, "drift {drift} m");
    assert!(bench.body.linear_velocity.length() < 0.01);
    let weight = (SPRUNG_MASS + bench.unsprung_mass()) * 9.81;
    let load = bench.total_load();
    assert!(
        (load - weight).abs() / weight < 0.01,
        "load {load} N, weight {weight} N"
    );
    let up = bench.body.rotation * Vec3::Y;
    assert!(up.angle_between(Vec3::Y) < 2.0_f32.to_radians(), "level");
}

#[test]
fn independent_settles_on_flat() {
    settles_on_flat(Layout::Independent);
}

#[test]
fn rigid_settles_on_flat() {
    settles_on_flat(Layout::Rigid);
}

#[test]
fn leaf_settles_on_flat() {
    settles_on_flat(Layout::Leaf);
}

#[test]
fn center_of_gravity_sits_below_the_chassis_one() {
    for layout in LAYOUTS {
        let bench = Bench::new(layout, 0.0);
        let total = SPRUNG_MASS + bench.unsprung_mass();
        let cg = bench.gear.center_of_gravity(SPRUNG_MASS, CENTER_OF_MASS);
        // The running gear hangs low: the whole CG is lower than the chassis', in between
        // the axles.
        assert!(cg.y < CENTER_OF_MASS.y && cg.y > 0.0, "{layout:?}: {cg}");
        assert!(cg.x.abs() < 1e-4 && cg.z.abs() < 1.6);
        let masses: f32 = bench.gear.unsprung_masses().map(|(m, _)| m).sum();
        assert!((SPRUNG_MASS + masses - total).abs() < 1e-3);
    }
}

#[test]
fn handbrake_holds_on_30_percent_slope() {
    for layout in LAYOUTS {
        let mut bench = Bench::new(layout, 0.3);
        let parked = Controls {
            handbrake: true,
            ..Controls::default()
        };
        bench.run(3.0, parked);
        let start = bench.body.position;
        bench.run(10.0, parked);
        let creep = (bench.body.position - start).length();
        assert!(creep < 0.02, "{layout:?}: crept {creep} m in 10 s");
    }
}

#[test]
fn handbrake_holds_against_full_throttle() {
    let mut bench = Bench::new(Layout::Independent, 0.0);
    let revving = Controls {
        handbrake: true,
        throttle: 1.0,
        ..DRIVE
    };
    bench.run(1.0, revving);
    let start = bench.body.position;
    bench.run(5.0, revving);
    let creep = (bench.body.position - start).length();
    assert!(creep < 0.02, "crept {creep} m in 5 s");
}

/// Released at speed in drive, the vehicle slows down on its own (rolling resistance, air,
/// engine braking through the lock-up clutch) and stops: no idle creep.
#[test]
fn coasts_down_in_drive() {
    let mut bench = Bench::new(Layout::Independent, 0.0);
    bench.run(1.0, DRIVE);
    bench.run(
        8.0,
        Controls {
            throttle: 1.0,
            ..DRIVE
        },
    );
    let start = bench.forward_speed();
    bench.run(10.0, DRIVE);
    let decel = (start - bench.forward_speed()) / 10.0;
    assert!(decel > 0.5, "{decel} m/s² from {start} m/s");
    bench.run(80.0, DRIVE);
    let rest = bench.forward_speed();
    assert!(rest.abs() < 0.02, "still rolling at {rest} m/s");
}

#[test]
fn handbrake_slows_a_rolling_vehicle_without_parking_it() {
    let mut bench = Bench::new(Layout::Independent, 0.0);
    let released = Controls {
        handbrake: false,
        ..Controls::default()
    };
    bench.run(1.0, released);
    bench.body.linear_velocity = Vec3::NEG_Z * 15.0;
    let pulled = Controls {
        handbrake: true,
        ..Controls::default()
    };
    bench.run(0.5, pulled);
    let speed = bench.forward_speed();
    assert!(speed > 10.0 && speed < 14.5, "{speed} m/s");
    assert!(
        bench.gear.axles()[1]
            .wheels
            .iter()
            .all(|wheel| !wheel.parked),
        "locked by the brake, not parked, while sliding"
    );
    bench.run(6.0, pulled);
    assert!(bench.forward_speed().abs() < 0.05);
    assert!(
        bench.gear.axles()[1]
            .wheels
            .iter()
            .all(|wheel| wheel.parked)
    );
}

/// Body roll in a steady left turn at about 12 m/s.
fn turn_roll(spec: RunningGearSpec) -> f32 {
    let mut bench = Bench::with(spec, 0.0);
    bench.run(1.0, Controls::default());
    bench.body.linear_velocity = Vec3::NEG_Z * 12.0;
    let turning = Controls {
        steer: 1.0,
        throttle: 0.35,
        ..DRIVE
    };
    bench.run(3.0, turning);
    assert!(bench.body.angular_velocity.y > 0.2, "turning");
    bench.roll()
}

#[test]
fn roll_center_and_bars_reduce_body_roll() {
    for layout in LAYOUTS {
        let base = pickup(layout);
        let mut stiffer = base.clone();
        for axle in &mut stiffer.axles {
            axle.roll_center_height = 0.3;
            axle.anti_roll_rate = 15_000.0;
        }
        let (soft, firm) = (turn_roll(base), turn_roll(stiffer));
        // Turning left: the body leans right.
        assert!(soft > 0.0, "{layout:?}: roll {soft}");
        assert!(firm < 0.75 * soft, "{layout:?}: {firm} vs {soft}");
    }
}

#[test]
fn drives_straight_and_shifts() {
    for layout in LAYOUTS {
        let mut bench = Bench::new(layout, 0.0);
        bench.run(1.0, Controls::default());
        let throttle = Controls {
            throttle: 1.0,
            ..DRIVE
        };
        bench.run(8.0, throttle);
        let forward = bench.body.rotation * Vec3::NEG_Z;
        let speed = bench.body.linear_velocity.dot(forward);
        assert!(speed > 15.0, "{layout:?}: {speed} m/s after 8 s");
        assert!(
            bench.body.position.x.abs() < 0.5,
            "{layout:?}: went sideways"
        );
        assert!(bench.gear.driveline().gear >= 2, "{layout:?}: no upshift");
    }
}

#[test]
fn brakes_stop_the_vehicle() {
    let mut bench = Bench::new(Layout::Independent, 0.0);
    bench.body.linear_velocity = Vec3::NEG_Z * 15.0;
    let braking = Controls {
        brake: 1.0,
        handbrake: false,
        ..Controls::default()
    };
    bench.run(4.0, braking);
    let v = bench.body.linear_velocity;
    assert!(
        v.length() < 0.05,
        "{v} {:?}",
        bench.gear.axles()[0].wheels[0]
    );
}

#[test]
fn turns_left_when_steering_left() {
    let mut bench = Bench::new(Layout::Independent, 0.0);
    bench.body.linear_velocity = Vec3::NEG_Z * 8.0;
    let turning = Controls {
        steer: 1.0,
        throttle: 0.2,
        ..DRIVE
    };
    bench.run(2.0, turning);
    assert!(
        bench.body.angular_velocity.y > 0.2,
        "{}",
        bench.body.angular_velocity
    );
}
