//! Physics setup: Avian 3D with its defaults (fixed 64 Hz step, sleeping, parallel solver).
//!
//! Physics runs at a fixed rate, rendering does not: without interpolation, bodies would
//! visibly stutter whenever the frame rate is not a multiple of the physics rate.
//! Interpolating every body costs one lerp/slerp per body per frame: negligible.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::tunables::TunablesAppExt;

pub struct PhysicsPlugin;

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            PhysicsPlugins::default().set(PhysicsInterpolationPlugin::interpolate_all()),
        )
        // Avian's own resource, edited in place: no wrapper needed.
        .register_tunable::<Gravity>("Physics");
    }
}
