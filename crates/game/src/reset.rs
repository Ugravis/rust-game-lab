//! World reset: puts everything back where it started, without reloading the map.
//!
//! `Shift + R`, or write a [`ResetWorld`] message. The map stays: only what is on it goes
//! back. Each module handles its own part:
//! - here: entities with [`ResetTo`] get their transform back and lose their velocity;
//! - [`crate::sandbox`]: the camera goes back to the spawn point, the vehicles to their
//!   bays.
//!
//! Systems run only on frames carrying the message: zero cost otherwise.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::cursor_capture::KeyboardOverExternalUi;

pub struct ResetPlugin;

impl Plugin for ResetPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ResetWorld>().add_systems(
            Update,
            (reset_on_key, reset_bodies.run_if(on_message::<ResetWorld>)).chain(),
        );
    }
}

/// Request to reset the world. Sent by `Shift + R` and the debug panel.
#[derive(Message, Default, Clone, Copy)]
pub struct ResetWorld;

/// `Shift + R`, unless a UI text field has the keys.
fn reset_on_key(
    keys: Res<ButtonInput<KeyCode>>,
    typing: Res<KeyboardOverExternalUi>,
    mut reset: MessageWriter<ResetWorld>,
) {
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    if shift && keys.just_pressed(KeyCode::KeyR) && !typing.0 {
        reset.write(ResetWorld);
    }
}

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
