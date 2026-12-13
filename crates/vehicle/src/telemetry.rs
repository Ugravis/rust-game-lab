//! Telemetry: what a vehicle's state means, measured once per physics step after its
//! simulation. Read-only consumers (HUD, sound, AI) read [`VehicleTelemetry`] instead of
//! recomputing it from the simulation.
//!
//! Cost per vehicle and step: a few dozen operations per wheel, no allocation once the
//! axle list has its length. Sleeping vehicles are skipped: their telemetry stays valid.

use ::dynamics::{Direction, SuspensionSpec, SuspensionState};
use avian3d::prelude::*;
use bevy::prelude::*;

use crate::VehicleSystems;
use crate::build::VehicleBody;
use crate::control::VehicleControls;
use crate::sim::{VehicleSimulation, simulate};

/// Below this vertical force, N, a tire is off the ground.
const CONTACT_LOAD: f32 = 1.0;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(
        PhysicsSchedule,
        measure.after(simulate).in_set(VehicleSystems::Simulation),
    );
}

/// A vehicle's state, measured after each physics step.
#[derive(Component, Clone, Debug, Default)]
pub struct VehicleTelemetry {
    /// Whole vehicle, chassis and running gear, kg.
    pub mass: f32,
    /// Ground speed along the chassis' forward axis, m/s (negative: backwards).
    pub speed: f32,
    /// Nose up angle, rad.
    pub pitch: f32,
    /// Right side up angle, rad.
    pub roll: f32,
    /// Static tip-over angle towards the current pitch and roll, rad: where the center of
    /// gravity passes over the wheels on the low side. Ignores suspension and tire travel.
    pub pitch_limit: f32,
    pub roll_limit: f32,
    pub engine: EngineTelemetry,
    pub parking_brake: bool,
    /// Front to rear.
    pub axles: Vec<AxleTelemetry>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EngineTelemetry {
    pub running: bool,
    pub rpm: f32,
    /// Maximum engine speed, rpm: the red line.
    pub max_rpm: f32,
    /// Share of the full torque asked for, [0, 1].
    pub load: f32,
    pub direction: Direction,
    /// Forward gear, 0: first.
    pub gear: usize,
    pub gear_count: usize,
    /// Converter lock-up clutch engaged.
    pub locked_up: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AxleTelemetry {
    pub rigid: bool,
    pub steered: bool,
    pub driven: bool,
    /// Rigid axle: beam angle to the chassis, rad, positive: right side up. 0 otherwise.
    pub articulation: f32,
    /// Left, right.
    pub wheels: [WheelTelemetry; 2],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WheelTelemetry {
    /// Vertical tire force, N.
    pub load: f32,
    /// Share of the wheel's travel used: 0 at full droop, 1 at full bump.
    pub compression: f32,
    /// Steer angle, rad (positive: left).
    pub steer: f32,
    pub contact: bool,
    /// Tire sliding on the ground.
    pub sliding: bool,
}

impl VehicleTelemetry {
    /// Mean vertical tire force per wheel if the weight were evenly shared, N.
    pub fn mean_wheel_load(&self, gravity: f32) -> f32 {
        let wheels = self.axles.len() * 2;
        if wheels == 0 {
            0.0
        } else {
            self.mass * gravity / wheels as f32
        }
    }
}

fn measure(
    mut vehicles: Query<
        (
            &VehicleSimulation,
            &VehicleBody,
            &VehicleControls,
            &Rotation,
            &LinearVelocity,
            &mut VehicleTelemetry,
        ),
        Without<Sleeping>,
    >,
) {
    for (sim, body, controls, rotation, velocity, mut telemetry) in &mut vehicles {
        let gear = &sim.gear;
        let spec = gear.spec();
        let telemetry = &mut *telemetry;

        let forward = rotation.0 * Vec3::NEG_Z;
        let right = rotation.0 * Vec3::X;
        telemetry.speed = velocity.0.dot(forward);
        telemetry.pitch = forward.y.clamp(-1.0, 1.0).asin();
        telemetry.roll = right.y.clamp(-1.0, 1.0).asin();
        telemetry.mass =
            body.sprung_mass + gear.unsprung_masses().map(|(mass, _)| mass).sum::<f32>();

        let driveline = gear.driveline();
        telemetry.engine = EngineTelemetry {
            running: driveline.ignition,
            rpm: driveline.engine_rpm,
            max_rpm: driveline.params.engine.max_rpm,
            load: driveline.load,
            direction: driveline.direction,
            gear: driveline.gear,
            gear_count: driveline.params.gearbox.forward.len(),
            locked_up: driveline.locked_up,
        };
        telemetry.parking_brake = controls.0.handbrake;

        telemetry
            .axles
            .resize(spec.axles.len(), AxleTelemetry::default());
        // Ground under the chassis: mean height of the tire bottoms, chassis frame.
        let mut ground = 0.0;
        for (index, (axle, state)) in spec.axles.iter().zip(gear.axles()).enumerate() {
            let travel = axle.suspension.spring().travel;
            let out = &mut telemetry.axles[index];
            out.rigid = matches!(axle.suspension, SuspensionSpec::Rigid { .. });
            out.steered = axle.steered;
            out.driven = axle.driven;
            out.articulation = match state.suspension {
                SuspensionState::Rigid { roll, .. } => roll.position,
                SuspensionState::Independent(_) => 0.0,
            };
            for side in 0..2 {
                let pose = gear.wheel_pose(index, side);
                let wheel = &state.wheels[side];
                let extension = axle.bump_height - pose.center.y;
                ground += pose.center.y - axle.wheel.tire.radius;
                out.wheels[side] = WheelTelemetry {
                    load: wheel.load,
                    compression: if travel > 0.0 {
                        (1.0 - extension / travel).clamp(0.0, 1.0)
                    } else {
                        0.0
                    },
                    steer: wheel.steer,
                    contact: wheel.load > CONTACT_LOAD,
                    sliding: wheel.tire.sliding,
                };
            }
        }

        let (pitch_limit, roll_limit) = tip_over_limits(
            spec,
            gear.center_of_gravity(body.sprung_mass, body.sprung_center),
            ground / gear.wheel_count().max(1) as f32,
            telemetry.pitch,
            telemetry.roll,
        );
        telemetry.pitch_limit = pitch_limit;
        telemetry.roll_limit = roll_limit;
    }
}

/// Static tip-over angles, rad, towards the side the vehicle leans to: the angle at which
/// the center of gravity `center` (chassis frame) passes over the outermost wheels on the
/// low side. `ground`: height of the contact plane, chassis frame.
fn tip_over_limits(
    spec: &::dynamics::RunningGearSpec,
    center: Vec3,
    ground: f32,
    pitch: f32,
    roll: f32,
) -> (f32, f32) {
    let height = (center.y - ground).max(0.01);
    let (front, rear, track) = spec.axles.iter().fold(
        (f32::INFINITY, f32::NEG_INFINITY, 0.0f32),
        |(front, rear, track), axle| {
            (
                front.min(axle.position),
                rear.max(axle.position),
                track.max(axle.track),
            )
        },
    );
    if !front.is_finite() {
        return (0.0, 0.0);
    }
    // Nose up: pivots on the rearmost axle; nose down: on the frontmost one.
    let pitch_lever = if pitch >= 0.0 {
        rear - center.z
    } else {
        center.z - front
    };
    // Right side up: pivots on the left wheels (x < 0).
    let roll_lever = if roll >= 0.0 {
        track * 0.5 + center.x
    } else {
        track * 0.5 - center.x
    };
    (
        pitch_lever.max(0.0).atan2(height),
        roll_lever.max(0.0).atan2(height),
    )
}
