//! World reset: puts everything back where it started, without reloading the map.
//!
//! Write a [`ResetWorld`] message to reset. Each module handles its own part:
//! - here: entities with [`ResetTo`] get their transform back and lose their velocity;
//! - [`crate::sandbox`]: the camera goes back to the spawn point.
//!
//! Systems run only on frames carrying the message: zero cost otherwise.

use avian3d::prelude::*;
use bevy::prelude::*;

pub struct ResetPlugin;

impl Plugin for ResetPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ResetWorld>()
            .add_systems(Update, reset_bodies.run_if(on_message::<ResetWorld>));
    }
}

/// Request to reset the world. Sent by the debug tools (`F5`, debug panel).
#[derive(Message, Default, Clone, Copy)]
pub struct ResetWorld;

/// Transform restored on [`ResetWorld`]. Set it when spawning the entity.
#[derive(Component, Clone, Copy)]
pub struct ResetTo(pub Transform);

fn reset_bodies(
    mut bodies: Query<(
        &ResetTo,
        &mut Transform,
        Option<&mut LinearVelocity>,
        Option<&mut AngularVelocity>,
    )>,
) {
    for (reset, mut transform, linear, angular) in &mut bodies {
        // Avian treats a Transform write as a teleport: it skips interpolation for this
        // step and wakes the body if it was sleeping.
        *transform = reset.0;
        if let Some(mut velocity) = linear {
            velocity.0 = Vec3::ZERO;
        }
        if let Some(mut velocity) = angular {
            velocity.0 = Vec3::ZERO;
        }
    }
}
