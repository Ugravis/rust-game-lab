//! Vehicle dynamics as pure math: no ECS, no physics engine, testable on its own.
//!
//! The physics engine owns the chassis (one rigid body). This crate owns everything stiff,
//! small or vehicle-specific that hangs under it: tires, unsprung masses, wheel spin,
//! driveline, steering. [`RunningGear::step`] advances them over one physics step in
//! substeps, with the chassis seen as moving at constant velocity, and returns the sum of
//! the loads to apply to the chassis once.
//!
//! Conventions: SI units, chassis frame x right, y up, -z forward (as Bevy). Angles in
//! radians, rotation speeds in rad/s, engine speeds in rpm.

pub mod chassis;
pub mod driveline;
pub mod ground;
pub mod running_gear;
pub mod spring;
pub mod steering;
pub mod tire;
pub mod wheel;

/// Math types of the API, re-exported: callers use the same version.
pub use glam;

pub use chassis::{ChassisLoad, ChassisState};
pub use driveline::{
    ConverterParams, Direction, DriveTorque, Driveline, DrivelineParams, EngineParams,
    GearboxParams,
};
pub use ground::GroundPlane;
pub use running_gear::{
    AxleSpec, AxleState, Controls, Probe, RunningGear, RunningGearSpec, SuspensionSpec,
    SuspensionState, Travel, WheelPose, WheelSpec, WheelState,
};
pub use spring::{SpringKind, SpringParams};
pub use steering::{Steering, SteeringParams};
pub use tire::{TireParams, TireState};
