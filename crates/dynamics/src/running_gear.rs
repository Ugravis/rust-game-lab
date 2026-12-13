//! Running gear: axles, their suspensions and wheels, the driveline and the steering, as
//! one unit stepped by [`RunningGear::step`].
//!
//! Each axle carries two wheels (left, right) and one suspension:
//! - independent: each wheel is its own unsprung mass, sliding along the chassis' vertical
//!   axis (straight travel, no camber change);
//! - rigid: one beam carrying both wheels, free in heave and roll, located sideways and
//!   lengthways by the chassis.
//!
//! The unsprung masses sit between two springs in series: the suspension to the chassis and
//! the tire to the ground. The suspension's part of a tire force moves the unsprung mass;
//! the rest (the components the travel axis cannot take) goes to the chassis through the
//! links: the longitudinal part at the contact point, the lateral part at the axle's roll
//! center. The moment of the lateral force about the roll center stays below it: on a
//! rigid axle it rolls the beam, on independent corners it presses the wheels (jacking
//! forces). Total load transfer is unchanged; the roll center only decides how much of it
//! goes through the springs (body roll) and how much through the links.
//!
//! An anti-roll bar per axle opposes the difference of travel between its two wheels.

use std::f32::consts::TAU;

use glam::{Quat, Vec2, Vec3};

use crate::chassis::{ChassisLoad, ChassisState};
use crate::driveline::{Direction, DriveTorque, Driveline, DrivelineParams};
use crate::ground::GroundPlane;
use crate::spring::SpringParams;
use crate::steering::{Steering, SteeringParams, ackermann};
use crate::tire::{TireParams, TireState};
use crate::wheel::integrate_spin;

/// Air density at sea level, kg/m³.
const AIR_DENSITY: f32 = 1.2;
/// Lateral sign of the wheels of an axle, in order: left (-x), right (+x).
pub const SIDES: [f32; 2] = [-1.0, 1.0];
/// Ground probes start this far above the wheel center at full bump, in wheel radii: the
/// ground can rise above the wheel center on a step.
const PROBE_LIFT: f32 = 0.5;
/// Extension the suspensions start at, as a fraction of their travel.
const INITIAL_EXTENSION: f32 = 0.5;
/// Below this ground speed (m/s), a wheel stopped by the parking brake is locked: held by
/// the mechanism, whatever the torque, until the brake is released.
const PARK_LOCK_SPEED: f32 = 0.3;
/// Smallest lateral offset of a contact from its axle's center line taken for the jacking
/// forces, m.
const MIN_JACKING_LEVER: f32 = 0.1;

#[derive(Clone, Debug, PartialEq)]
pub struct WheelSpec {
    pub tire: TireParams,
    /// Wheel and tire mass, kg.
    pub mass: f32,
    /// Rotating inertia of the wheel, tire, hub and brake, kg·m².
    pub inertia: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SuspensionSpec {
    Independent {
        spring: SpringParams,
        /// Unsprung mass besides the wheel (hub, upright, part of the arms), kg.
        unsprung_mass: f32,
    },
    Rigid {
        /// One spring per side.
        spring: SpringParams,
        /// Distance between the two springs, m. Narrower than the track: less roll
        /// stiffness.
        spring_track: f32,
        /// Beam, differential and hubs, without the wheels, kg.
        axle_mass: f32,
        /// Roll inertia of the beam without the wheels, kg·m².
        roll_inertia: f32,
    },
}

impl SuspensionSpec {
    pub fn spring(&self) -> &SpringParams {
        match self {
            Self::Independent { spring, .. } | Self::Rigid { spring, .. } => spring,
        }
    }

    pub fn spring_mut(&mut self) -> &mut SpringParams {
        match self {
            Self::Independent { spring, .. } | Self::Rigid { spring, .. } => spring,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AxleSpec {
    /// Longitudinal position in the chassis frame, m (negative: front).
    pub position: f32,
    /// Distance between the two wheel centers, m.
    pub track: f32,
    /// Height of the wheel centers at full bump in the chassis frame, m.
    pub bump_height: f32,
    pub steered: bool,
    pub driven: bool,
    /// Service brake torque per wheel at full pedal, N·m.
    pub brake_torque: f32,
    /// Parking brake torque per wheel while the wheel turns, N·m. Once the wheel and the
    /// vehicle are stopped, the brake locks the wheel instead.
    pub handbrake_torque: f32,
    /// Anti-roll bar, as a force per meter of travel difference between the two wheels,
    /// N/m. 0: none.
    pub anti_roll_rate: f32,
    /// Height of the roll center above the ground, m: where the links take the lateral
    /// tire forces. 0: at the ground (no jacking, the most body roll).
    pub roll_center_height: f32,
    pub wheel: WheelSpec,
    pub suspension: SuspensionSpec,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RunningGearSpec {
    pub axles: Vec<AxleSpec>,
    pub steering: SteeringParams,
    pub driveline: DrivelineParams,
    /// Drag coefficient × frontal area, m².
    pub drag_area: f32,
}

/// Driver commands for one step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// [0, 1].
    pub throttle: f32,
    /// [0, 1].
    pub brake: f32,
    /// [-1, 1], positive: left.
    pub steer: f32,
    pub handbrake: bool,
    /// Engine running.
    pub ignition: bool,
    pub direction: Direction,
}

impl Default for Controls {
    /// A parked vehicle: engine off, neutral, parking brake on.
    fn default() -> Self {
        Self {
            throttle: 0.0,
            brake: 0.0,
            steer: 0.0,
            handbrake: true,
            ignition: false,
            direction: Direction::Neutral,
        }
    }
}

/// A ground probe: a ray from a chassis-local point straight down the chassis' -y axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Probe {
    pub origin: Vec3,
    pub length: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelState {
    /// Rotation speed, rad/s (positive: rolling forward).
    pub omega: f32,
    /// Rotation angle, rad, for display.
    pub angle: f32,
    /// Steer angle, rad (positive: left).
    pub steer: f32,
    pub tire: TireState,
    /// Vertical tire force of the last substep, N.
    pub load: f32,
    /// Slip velocity of the patch of the last substep, m/s (contact frame).
    pub slip: Vec2,
    /// Locked by the parking brake.
    pub parked: bool,
}

/// Position along one degree of freedom and its rate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Travel {
    pub position: f32,
    pub rate: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SuspensionState {
    /// Extension of each wheel.
    Independent([Travel; 2]),
    /// Extension of the beam center, and its roll (rad, positive: right side up).
    Rigid { heave: Travel, roll: Travel },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxleState {
    pub wheels: [WheelState; 2],
    pub suspension: SuspensionState,
}

/// Where a wheel is, in the chassis frame, for display.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelPose {
    pub center: Vec3,
    pub steer: f32,
    /// Spin angle, rad.
    pub spin: f32,
    /// Tilt of the wheel around the chassis' longitudinal axis, rad (rigid axle roll).
    pub roll: f32,
}

#[derive(Clone, Debug)]
pub struct RunningGear {
    spec: RunningGearSpec,
    axles: Vec<AxleState>,
    steering: Steering,
    driveline: Driveline,
}

/// Torques on a wheel for one substep.
#[derive(Clone, Copy)]
struct WheelTorques {
    /// Drive torque, N·m, and its drop per rad/s of wheel speed.
    drive: f32,
    drive_damping: f32,
    /// Brake torque, N·m.
    brake: f32,
    /// Parking brake applied: locks the wheel once stopped.
    park: bool,
}

/// What a wheel sends back over one substep.
struct WheelContact {
    /// Force of the ground on the wheel, world space.
    force: Vec3,
    point: Vec3,
}

impl RunningGear {
    pub fn new(spec: RunningGearSpec) -> Self {
        let driveline = Driveline::new(spec.driveline.clone());
        let mut gear = Self {
            axles: Vec::with_capacity(spec.axles.len()),
            spec,
            steering: Steering::default(),
            driveline,
        };
        gear.reset();
        gear
    }

    /// Back to rest: suspensions mid-travel, wheels still, straight ahead, first gear.
    pub fn reset(&mut self) {
        self.axles.clear();
        for axle in &self.spec.axles {
            let travel = Travel {
                position: axle.suspension.spring().travel * INITIAL_EXTENSION,
                rate: 0.0,
            };
            let suspension = match axle.suspension {
                SuspensionSpec::Independent { .. } => SuspensionState::Independent([travel; 2]),
                SuspensionSpec::Rigid { .. } => SuspensionState::Rigid {
                    heave: travel,
                    roll: Travel::default(),
                },
            };
            self.axles.push(AxleState {
                wheels: [WheelState::default(); 2],
                suspension,
            });
        }
        self.steering = Steering::default();
        self.driveline = Driveline::new(self.spec.driveline.clone());
    }

    pub fn spec(&self) -> &RunningGearSpec {
        &self.spec
    }

    /// Swaps the parameters for others of the same layout (live tuning), keeping the
    /// state. Ignored if the layout differs (axle count or suspension kinds).
    pub fn set_spec(&mut self, spec: RunningGearSpec) {
        let same_layout = spec.axles.len() == self.spec.axles.len()
            && spec.axles.iter().zip(&self.spec.axles).all(|(a, b)| {
                std::mem::discriminant(&a.suspension) == std::mem::discriminant(&b.suspension)
            });
        if !same_layout {
            return;
        }
        self.driveline.set_params(spec.driveline.clone());
        self.spec = spec;
    }

    pub fn axles(&self) -> &[AxleState] {
        &self.axles
    }

    pub fn driveline(&self) -> &Driveline {
        &self.driveline
    }

    pub fn steering(&self) -> Steering {
        self.steering
    }

    /// Number of wheels: two per axle. Wheel `i` is side `i % 2` of axle `i / 2`.
    pub fn wheel_count(&self) -> usize {
        self.spec.axles.len() * 2
    }

    /// One ground probe per wheel, in wheel order.
    pub fn probes(&self) -> impl Iterator<Item = Probe> + '_ {
        self.spec.axles.iter().flat_map(|axle| {
            let radius = axle.wheel.tire.radius;
            let lift = radius * PROBE_LIFT;
            SIDES.map(|side| Probe {
                origin: Vec3::new(
                    side * axle.track * 0.5,
                    axle.bump_height + lift,
                    axle.position,
                ),
                // Down to the bottom of the tire at full droop, with the stop's margin.
                length: lift + axle.suspension.spring().travel * 1.1 + radius,
            })
        })
    }

    /// Height of the chassis origin above flat ground at the initial extension, unloaded
    /// tires: where to put a new vehicle.
    pub fn ride_height(&self) -> f32 {
        self.spec
            .axles
            .iter()
            .map(|axle| {
                let extension = axle.suspension.spring().travel * INITIAL_EXTENSION;
                axle.wheel.tire.radius + extension - axle.bump_height
            })
            .fold(0.0, f32::max)
    }

    /// Mean rotation speed of the driven wheels, rad/s: what open differentials feed back
    /// to the gearbox.
    fn driven_omega(&self) -> f32 {
        let (sum, count) = self
            .spec
            .axles
            .iter()
            .zip(&self.axles)
            .filter(|(spec, _)| spec.driven)
            .flat_map(|(_, state)| state.wheels.iter())
            .fold((0.0, 0), |(sum, count), wheel| {
                (sum + wheel.omega, count + 1)
            });
        if count == 0 { 0.0 } else { sum / count as f32 }
    }

    fn driven_wheel_count(&self) -> usize {
        self.spec.axles.iter().filter(|axle| axle.driven).count() * 2
    }

    /// Ackermann angles around the non-steered axles' mean position (the rearmost axle if
    /// all steer).
    fn apply_steering(&mut self, speed: f32) {
        let spec = &self.spec;
        let (sum, count) = spec
            .axles
            .iter()
            .filter(|axle| !axle.steered)
            .fold((0.0, 0), |(sum, count), axle| {
                (sum + axle.position, count + 1)
            });
        let reference = if count > 0 {
            sum / count as f32
        } else {
            spec.axles
                .iter()
                .map(|axle| axle.position)
                .fold(f32::MIN, f32::max)
        };
        // The virtual center wheel sits on the steered axle farthest from the reference.
        let wheelbase = spec
            .axles
            .iter()
            .filter(|axle| axle.steered)
            .map(|axle| (reference - axle.position).abs())
            .fold(0.0, f32::max);
        let angle = self.steering.angle(&spec.steering, speed);
        for (axle, state) in spec.axles.iter().zip(&mut self.axles) {
            for (wheel, side) in state.wheels.iter_mut().zip(SIDES) {
                wheel.steer = if axle.steered && wheelbase > 0.0 {
                    ackermann(
                        angle,
                        wheelbase,
                        side * axle.track * 0.5,
                        reference - axle.position,
                    )
                } else {
                    0.0
                };
            }
        }
    }

    /// Advances the running gear over one physics step of `dt` seconds in `substeps`
    /// substeps, and returns its loads on the chassis.
    ///
    /// `ground`: one entry per probe (see [`Self::probes`]), `None` when the probe hit
    /// nothing. `gravity`: acceleration, world space.
    pub fn step(
        &mut self,
        chassis: &ChassisState,
        ground: &[Option<GroundPlane>],
        controls: &Controls,
        gravity: Vec3,
        dt: f32,
        substeps: u32,
    ) -> ChassisLoad {
        debug_assert_eq!(ground.len(), self.wheel_count());
        let substeps = substeps.max(1);
        let h = dt / substeps as f32;
        let weight = 1.0 / substeps as f32;
        let up = chassis.direction(Vec3::Y);
        let right = chassis.direction(Vec3::X);
        let forward = chassis.direction(Vec3::NEG_Z);

        let mut load = ChassisLoad::default();
        let velocity = chassis.linear_velocity;
        load.force -= 0.5 * AIR_DENSITY * self.spec.drag_area * velocity.length() * velocity;

        self.steering
            .update(&self.spec.steering, controls.steer, dt);
        self.apply_steering(velocity.dot(forward));
        let throttle = controls.throttle.clamp(0.0, 1.0);
        self.driveline.set_direction(controls.direction);
        self.driveline.ignition = controls.ignition;
        self.driveline
            .update_gear(self.driven_omega(), throttle, dt);
        let driven = self.driven_wheel_count();

        for k in 0..substeps {
            let t = k as f32 * h;
            // Each driven wheel gets its share; its speed moves the mean by 1 / driven.
            let DriveTorque { torque, damping } =
                self.driveline
                    .wheel_torque(self.driven_omega(), throttle, h);
            let share = if driven > 0 { 1.0 / driven as f32 } else { 0.0 };
            let (drive, drive_damping) = (torque * share, damping * share * share);
            for (index, (axle, state)) in self.spec.axles.iter().zip(&mut self.axles).enumerate() {
                let frame = Frame {
                    chassis,
                    up,
                    right,
                    forward,
                    t,
                    h,
                    weight,
                    gravity,
                };
                let brake = controls.brake.clamp(0.0, 1.0) * axle.brake_torque
                    + if controls.handbrake {
                        axle.handbrake_torque
                    } else {
                        0.0
                    };
                let torques = WheelTorques {
                    drive: if axle.driven { drive } else { 0.0 },
                    drive_damping: if axle.driven { drive_damping } else { 0.0 },
                    brake,
                    park: controls.handbrake && axle.handbrake_torque > 0.0,
                };
                let ground = [ground[index * 2], ground[index * 2 + 1]];
                axle_substep(axle, state, &frame, ground, torques, &mut load);
            }
        }
        load
    }

    /// Wheel `side` of axle `axle`, for display.
    pub fn wheel_pose(&self, axle: usize, side: usize) -> WheelPose {
        let spec = &self.spec.axles[axle];
        let state = &self.axles[axle];
        let wheel = &state.wheels[side];
        let lateral = SIDES[side] * spec.track * 0.5;
        let (center, roll) = match state.suspension {
            SuspensionState::Independent(travels) => (
                Vec3::new(
                    lateral,
                    spec.bump_height - travels[side].position,
                    spec.position,
                ),
                0.0,
            ),
            SuspensionState::Rigid { heave, roll } => {
                let (sin, cos) = roll.position.sin_cos();
                let beam = Vec3::new(0.0, spec.bump_height - heave.position, spec.position);
                (
                    beam + Vec3::new(lateral * cos, lateral * sin, 0.0),
                    roll.position,
                )
            }
        };
        WheelPose {
            center,
            steer: wheel.steer,
            spin: wheel.angle,
            roll,
        }
    }

    /// Masses hanging under the chassis (kg) and their centers, chassis frame: each
    /// independent corner at its wheel, each rigid axle's beam at its center and its wheels
    /// at theirs.
    pub fn unsprung_masses(&self) -> impl Iterator<Item = (f32, Vec3)> + '_ {
        self.spec
            .axles
            .iter()
            .enumerate()
            .flat_map(move |(index, axle)| {
                let wheels = [
                    self.wheel_pose(index, 0).center,
                    self.wheel_pose(index, 1).center,
                ];
                let (corner, beam) = match axle.suspension {
                    SuspensionSpec::Independent { unsprung_mass, .. } => (unsprung_mass, None),
                    SuspensionSpec::Rigid { axle_mass, .. } => {
                        (0.0, Some((axle_mass, (wheels[0] + wheels[1]) * 0.5)))
                    }
                };
                wheels
                    .map(|center| (axle.wheel.mass + corner, center))
                    .into_iter()
                    .chain(beam)
            })
    }

    /// Center of gravity of the whole vehicle, chassis frame: the chassis (`sprung_mass`
    /// at `sprung_center`) and the running gear where it is now.
    pub fn center_of_gravity(&self, sprung_mass: f32, sprung_center: Vec3) -> Vec3 {
        let (mass, moment) = self.unsprung_masses().fold(
            (sprung_mass, sprung_center * sprung_mass),
            |(mass, moment), (m, center)| (mass + m, moment + center * m),
        );
        moment / mass
    }

    /// Where spring `side` of axle `axle` acts on the moving part, chassis frame, and its
    /// lateral position on the chassis: for display.
    pub fn spring_anchor(&self, axle: usize, side: usize) -> Vec3 {
        let spec = &self.spec.axles[axle];
        match (&spec.suspension, self.axles[axle].suspension) {
            (
                SuspensionSpec::Rigid { spring_track, .. },
                SuspensionState::Rigid { heave, roll },
            ) => {
                let lever = SIDES[side] * spring_track * 0.5;
                let (sin, cos) = roll.position.sin_cos();
                Vec3::new(
                    lever * cos,
                    spec.bump_height - heave.position + lever * sin,
                    spec.position,
                )
            }
            _ => self.wheel_pose(axle, side).center,
        }
    }
}

/// A tire force split by [`Frame::split`].
struct TireSplit {
    /// Share along the travel axis, N: the unsprung part's.
    up: f32,
    /// Lateral share (along the chassis' x), N, sent to the roll center.
    lateral: f32,
    /// Lateral offset of the contact from the axle's center line, m.
    offset: f32,
    roll_center: Vec3,
}

/// Anti-roll bar forces on the two wheels (left, right) for their extensions: positive
/// pushes the wheel away from the chassis, like a spring.
fn anti_roll(rate: f32, extensions: [f32; 2]) -> [f32; 2] {
    let force = rate * (extensions[0] - extensions[1]);
    [-force, force]
}

/// What every wheel of a substep shares.
struct Frame<'a> {
    chassis: &'a ChassisState,
    up: Vec3,
    right: Vec3,
    forward: Vec3,
    /// Time since the start of the step.
    t: f32,
    /// Substep duration.
    h: f32,
    /// Share of the step: loads are averaged over the substeps.
    weight: f32,
    gravity: Vec3,
}

impl Frame<'_> {
    /// Adds a force applied at `point` (as of time `t`), moved back to the start of the
    /// step, where the physics engine will apply it.
    fn add_load(&self, load: &mut ChassisLoad, force: Vec3, point: Vec3) {
        let start = point - self.chassis.velocity_at(point) * self.t;
        load.add_at(force, start, self.chassis.center_of_mass, self.weight);
    }

    /// Splits a tire force on an unsprung part: the travel axis' share for the part, the
    /// rest for the chassis: the longitudinal part at the contact `point`, the lateral part
    /// at the roll center, `roll_center_height` above the contact on the center line of
    /// the axle through `axle_center`.
    fn split(
        &self,
        load: &mut ChassisLoad,
        force: Vec3,
        point: Vec3,
        axle_center: Vec3,
        roll_center_height: f32,
    ) -> TireSplit {
        let up = force.dot(self.up);
        let across = force - self.up * up;
        let lateral = across.dot(self.right);
        self.add_load(load, across - self.right * lateral, point);
        let offset = (point - axle_center).dot(self.right);
        let roll_center = point - self.right * offset + self.up * roll_center_height;
        self.add_load(load, self.right * lateral, roll_center);
        TireSplit {
            up,
            lateral,
            offset,
            roll_center,
        }
    }

    fn heading(&self, steer: f32) -> Vec3 {
        Quat::from_axis_angle(self.up, steer) * self.forward
    }
}

fn axle_substep(
    axle: &AxleSpec,
    state: &mut AxleState,
    frame: &Frame,
    ground: [Option<GroundPlane>; 2],
    torques: WheelTorques,
    load: &mut ChassisLoad,
) {
    let (chassis, up, t, h) = (frame.chassis, frame.up, frame.t, frame.h);
    let gravity_down = -frame.gravity.dot(up);
    let half_track = axle.track * 0.5;
    let rc_height = axle.roll_center_height;
    let local = Vec3::new(0.0, axle.bump_height, axle.position);
    let axle_center = chassis.point_at(local, t);
    match (&axle.suspension, &mut state.suspension) {
        (
            SuspensionSpec::Independent {
                spring,
                unsprung_mass,
            },
            SuspensionState::Independent(travels),
        ) => {
            let mass = unsprung_mass + axle.wheel.mass;
            let bar = anti_roll(
                axle.anti_roll_rate,
                [travels[0].position, travels[1].position],
            );
            for side in 0..2 {
                let mount = chassis.point_at(local + Vec3::X * (SIDES[side] * half_track), t);
                let travel = &mut travels[side];
                let center = mount - up * travel.position;
                let velocity = chassis.velocity_at(mount) - up * travel.rate;
                let wheel = &mut state.wheels[side];
                let heading = frame.heading(wheel.steer);
                let tire_up = match wheel_substep(
                    wheel,
                    &axle.wheel,
                    ground[side],
                    center,
                    velocity,
                    heading,
                    torques,
                    h,
                ) {
                    Some(contact) => {
                        let split =
                            frame.split(load, contact.force, contact.point, axle_center, rc_height);
                        // The links carry the lateral force along the line from the contact
                        // to the roll center: its vertical part lifts the chassis there and
                        // presses the wheel down by as much.
                        let lever = if split.offset.abs() < MIN_JACKING_LEVER {
                            MIN_JACKING_LEVER.copysign(split.offset)
                        } else {
                            split.offset
                        };
                        let jacking = -split.lateral * rc_height / lever;
                        frame.add_load(load, up * jacking, split.roll_center);
                        split.up - jacking
                    }
                    None => 0.0,
                };
                let spring_force = spring.force(travel.position, travel.rate) + bar[side];
                travel.rate += ((spring_force - tire_up) / mass + gravity_down) * h;
                travel.position += travel.rate * h;

                frame.add_load(load, up * spring_force, mount);
                // Gravity across the travel axis (slopes) goes through the arms.
                let across = frame.gravity - up * frame.gravity.dot(up);
                frame.add_load(load, across * mass, center);
            }
        }
        (
            SuspensionSpec::Rigid {
                spring,
                spring_track,
                axle_mass,
                roll_inertia,
            },
            SuspensionState::Rigid { heave, roll },
        ) => {
            let wheel_mass = axle.wheel.mass;
            let mass = axle_mass + 2.0 * wheel_mass;
            let inertia = roll_inertia + 2.0 * wheel_mass * half_track * half_track;
            let mount_velocity = chassis.velocity_at(axle_center);
            let center = axle_center - up * heave.position;
            let (sin, cos) = roll.position.sin_cos();

            // Generalized forces: heave (positive: down) and roll torque.
            let mut heave_force = mass * gravity_down;
            let mut roll_torque = 0.0;
            for side in 0..2 {
                let lever = SIDES[side] * half_track;
                let arm = frame.right * (lever * cos) + up * (lever * sin);
                let arm_rate = (frame.right * (-lever * sin) + up * (lever * cos)) * roll.rate;
                let wheel = &mut state.wheels[side];
                let heading = frame.heading(wheel.steer);
                let velocity = mount_velocity - up * heave.rate + arm_rate;
                if let Some(contact) = wheel_substep(
                    wheel,
                    &axle.wheel,
                    ground[side],
                    center + arm,
                    velocity,
                    heading,
                    torques,
                    h,
                ) {
                    let split =
                        frame.split(load, contact.force, contact.point, axle_center, rc_height);
                    heave_force -= split.up;
                    // The lateral force acts below the roll center, where the beam is
                    // located: it rolls the beam.
                    roll_torque += lever * cos * split.up + rc_height * split.lateral;
                }
            }
            let springs = SIDES.map(|side| side * spring_track * 0.5);
            let bars = SIDES.map(|side| side * half_track);
            let bar = anti_roll(
                axle.anti_roll_rate,
                bars.map(|lever| heave.position - lever * sin),
            );
            let mut push = |lever: f32, force: f32| {
                heave_force += force;
                roll_torque -= lever * cos * force;
                let anchor = chassis.point_at(local + Vec3::X * lever, t);
                frame.add_load(load, up * force, anchor);
            };
            for lever in springs {
                let extension = heave.position - lever * sin;
                let rate = heave.rate - lever * cos * roll.rate;
                push(lever, spring.force(extension, rate));
            }
            for (lever, force) in bars.into_iter().zip(bar) {
                push(lever, force);
            }
            heave.rate += heave_force / mass * h;
            heave.position += heave.rate * h;
            roll.rate += roll_torque / inertia * h;
            roll.position += roll.rate * h;

            let across = frame.gravity - up * frame.gravity.dot(up);
            frame.add_load(load, across * mass, center);
        }
        _ => unreachable!("axle state built from its spec"),
    }
}

/// Wheel speed after one substep of `dt` under `torque` (explicit) and the resisting
/// `friction`, with `stiffness` (N·m per rad/s) integrated implicitly. A parked wheel
/// stays locked.
fn spin(
    wheel: &mut WheelState,
    spec: &WheelSpec,
    torques: &WheelTorques,
    torque: f32,
    friction: f32,
    stiffness: f32,
    dt: f32,
) {
    if !torques.park {
        wheel.parked = false;
    }
    if wheel.parked {
        wheel.omega = 0.0;
        return;
    }
    let inertia = spec.inertia + dt * (stiffness + torques.drive_damping);
    wheel.omega = integrate_spin(wheel.omega, inertia, torque, friction, dt);
    wheel.angle = (wheel.angle + wheel.omega * dt).rem_euclid(TAU);
}

/// One substep of a wheel: tire forces from the ground, then spin. Returns the ground's
/// force on the wheel, or `None` in the air.
fn wheel_substep(
    wheel: &mut WheelState,
    spec: &WheelSpec,
    ground: Option<GroundPlane>,
    center: Vec3,
    velocity: Vec3,
    heading: Vec3,
    torques: WheelTorques,
    dt: f32,
) -> Option<WheelContact> {
    let tire = &spec.tire;
    let brake = torques.brake;
    let touching = ground
        .map(|plane| (plane, plane.height_of(center)))
        .filter(|(_, height)| *height < tire.radius);
    let Some((plane, height)) = touching else {
        wheel.tire = TireState::default();
        wheel.load = 0.0;
        wheel.slip = Vec2::ZERO;
        // In the air, a wheel the brake stopped locks too.
        wheel.parked |= torques.park && wheel.omega == 0.0;
        spin(wheel, spec, &torques, torques.drive, brake, 0.0, dt);
        return None;
    };
    let normal = plane.normal;
    let penetration = tire.radius - height;
    let vertical = tire.vertical_force(penetration, -velocity.dot(normal));
    let point = center - normal * height;

    // Contact frame: heading projected on the ground, lateral to its left.
    let along = (heading - normal * heading.dot(normal)).normalize_or_zero();
    let lateral = normal.cross(along);
    let loaded_radius = tire.radius - penetration;
    // A loaded tire rolls on a radius between its loaded and free radii.
    let rolling_radius = tire.radius - penetration / 3.0;
    let forward_speed = velocity.dot(along);
    let slip = Vec2::new(
        forward_speed - wheel.omega * rolling_radius,
        velocity.dot(lateral),
    );
    let force = wheel.tire.step(tire, slip, forward_speed, vertical, dt);

    // Parking brake: the wheel locks once the brake has stopped it and the vehicle with
    // it. While rolling, it only brakes: no abrupt stop.
    wheel.parked |= torques.park && wheel.omega == 0.0 && forward_speed.abs() < PARK_LOCK_SPEED;
    let friction = brake + tire.rolling_resistance * vertical * loaded_radius;
    // The tire force grows as the wheel spins faster: integrated implicitly, it adds
    // inertia instead of feeding back a stale force.
    let slip_rate = wheel.tire.longitudinal_slip_rate(tire, forward_speed, dt);
    spin(
        wheel,
        spec,
        &torques,
        torques.drive - force.x * loaded_radius,
        friction,
        slip_rate * rolling_radius * loaded_radius,
        dt,
    );
    wheel.load = vertical;
    wheel.slip = slip;
    Some(WheelContact {
        force: along * force.x + lateral * force.y + normal * vertical,
        point,
    })
}
