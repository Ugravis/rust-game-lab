//! Simulation: one ground probe per wheel, then the running gear's substeps, then its loads
//! on the chassis, once per physics step.
//!
//! Ground query: a ray down the chassis' vertical axis per wheel, against every collider
//! but the vehicle's own (terrain heightfield, props, other vehicles). The running gear
//! sees the ground as a plane for the step: enough on terrain; a footprint of several
//! samples will handle steps and rocks.
//!
//! Cost per vehicle and step: one ray per wheel, then pure math (substeps × wheels).
//! A sleeping chassis without commands is skipped: a parked vehicle costs nothing.

use ::dynamics::{ChassisState, GroundPlane, RunningGear, RunningGearSpec};
use avian3d::prelude::*;
use bevy::prelude::*;

use crate::VehicleSystems;
use crate::control::VehicleControls;
use crate::scales::PhysicsScales;
use crate::telemetry::VehicleTelemetry;
use tunables_meta::Group;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<SimulationSettings>()
        .add_systems(PhysicsSchedule, simulate.in_set(VehicleSystems::Simulation));
}

#[derive(Resource, Reflect, Clone, Debug, PartialEq)]
#[reflect(Resource)]
#[cfg_attr(feature = "inspector", derive(bevy_inspector_egui::InspectorOptions))]
#[cfg_attr(
    feature = "inspector",
    reflect(bevy_inspector_egui::prelude::InspectorOptions)
)]
pub struct SimulationSettings {
    /// Running gear substeps per physics step. Cost grows with it; too few and the tires
    /// and suspensions turn unstable.
    #[reflect(@Group("Running gear"))]
    #[cfg_attr(feature = "inspector", inspector(min = 2, max = 32))]
    pub substeps: u32,
}

impl Default for SimulationSettings {
    /// 8 substeps at 64 Hz: 512 Hz for the tires and unsprung masses.
    fn default() -> Self {
        Self { substeps: 8 }
    }
}

/// The running gear of a built vehicle and its ground contacts.
#[derive(Component)]
#[require(VehicleTelemetry)]
pub struct VehicleSimulation {
    pub gear: RunningGear,
    /// The definition's parameters, before [`PhysicsScales`].
    pub(crate) base: RunningGearSpec,
    /// One entry per wheel, refreshed each step. Kept to avoid an allocation per step.
    ground: Vec<Option<GroundPlane>>,
    /// Excludes the vehicle's own collider from its probes.
    filter: SpatialQueryFilter,
}

impl VehicleSimulation {
    pub(crate) fn new(base: RunningGearSpec, scales: &PhysicsScales, chassis: Entity) -> Self {
        let gear = RunningGear::new(scales.apply(&base));
        Self {
            ground: vec![None; gear.wheel_count()],
            gear,
            base,
            filter: SpatialQueryFilter::from_excluded_entities([chassis]),
        }
    }
}

pub(crate) fn simulate(
    time: Res<Time<Physics>>,
    gravity: Res<Gravity>,
    settings: Res<SimulationSettings>,
    spatial: SpatialQuery,
    mut vehicles: Query<(
        &mut VehicleSimulation,
        Ref<VehicleControls>,
        &ComputedCenterOfMass,
        Has<Sleeping>,
        Forces,
    )>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    for (mut sim, controls, center_of_mass, sleeping, mut forces) in &mut vehicles {
        // A new command (parking brake released) also wakes the chassis.
        let active = controls.is_active() || controls.is_changed();
        if sleeping && !active {
            continue;
        }
        let rotation = forces.rotation();
        let position = forces.position();
        let chassis = ChassisState {
            position,
            rotation,
            center_of_mass: position + rotation * center_of_mass.0,
            linear_velocity: forces.linear_velocity(),
            angular_velocity: forces.angular_velocity(),
        };

        let sim = &mut *sim;
        let down = Dir3::new_unchecked(rotation * Vec3::NEG_Y);
        for (probe, ground) in sim.gear.probes().zip(&mut sim.ground) {
            let origin = position + rotation * probe.origin;
            *ground = spatial
                .cast_ray(origin, down, probe.length, true, &sim.filter)
                .map(|hit| {
                    // A ray starting inside a collider reports a zero normal.
                    let normal = if hit.normal == Vec3::ZERO {
                        -*down
                    } else {
                        hit.normal
                    };
                    GroundPlane {
                        point: origin + *down * hit.distance,
                        normal,
                    }
                });
        }

        let load = sim.gear.step(
            &chassis,
            &sim.ground,
            &controls.0,
            gravity.0,
            dt,
            settings.substeps,
        );
        // Commands wake the chassis; the running gear's own loads must not keep it awake,
        // or it would never sleep.
        if active {
            forces.apply_force(load.force);
            forces.apply_torque(load.torque);
        } else {
            let mut forces = forces.non_waking();
            forces.apply_force(load.force);
            forces.apply_torque(load.torque);
        }
    }
}
