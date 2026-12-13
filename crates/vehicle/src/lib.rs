//! Vehicles in the ECS: definitions, spawning, ground contacts, simulation, driver input
//! display and HUD panels (needs [`hud::HudPlugin`]). The math lives in [`dynamics`]; this crate gathers its inputs, calls it
//! and applies its outputs.
//!
//! Spawn a vehicle with a [`Vehicle`] component (its definition and home pose): it is built
//! once its definition is loaded, and rebuilt when the definition changes (hot reload) or
//! on [`RebuildVehicle`].

mod build;
mod control;
mod definition;
mod hud;
mod scales;
mod sim;
mod telemetry;
mod view;

use avian3d::prelude::{PhysicsSchedule, PhysicsStepSystems};
use bevy::prelude::*;

pub use ::dynamics::RunningGear;
pub use build::{RebuildVehicle, Vehicle, VehicleBody, VehicleSerial};
pub use control::{ActiveVehicle, DriverSettings, VehicleControls, VehicleInputEnabled};
pub use definition::{VehicleDefinition, VehicleDefinitionLoader};
pub use scales::PhysicsScales;
pub use sim::{SimulationSettings, VehicleSimulation};
pub use telemetry::{AxleTelemetry, EngineTelemetry, VehicleTelemetry, WheelTelemetry};

pub struct VehiclePlugin;

impl Plugin for VehiclePlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<VehicleDefinition>()
            .init_asset_loader::<VehicleDefinitionLoader>()
            .configure_sets(
                Update,
                (VehicleSystems::Input, VehicleSystems::View).chain(),
            )
            // Inside the physics step: same step size, pause and single-stepping as the
            // bodies. After Avian's own setup of the step (previous velocities, child
            // collider poses), before the solver integrates the loads.
            .configure_sets(
                PhysicsSchedule,
                VehicleSystems::Simulation
                    .after(PhysicsStepSystems::First)
                    .before(PhysicsStepSystems::BroadPhase),
            )
            .add_plugins((
                build::plugin,
                control::plugin,
                sim::plugin,
                telemetry::plugin,
                scales::plugin,
                view::plugin,
                hud::plugin,
            ));
    }
}

/// Where the vehicle systems run.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum VehicleSystems {
    /// `Update`: driver input to [`VehicleControls`], active vehicle selection.
    Input,
    /// [`PhysicsSchedule`], start of each physics step: ground probes, running gear
    /// substeps, loads on the chassis.
    Simulation,
    /// `Update`: wheels, springs and axles follow the simulation. Read-only.
    View,
}
