//! Free-fly camera controller (FPS-style mouse look).
//!
//! Bevy ships `FreeCameraPlugin` (feature `free_camera`), but it does not fit our needs:
//! its cursor-grab state lives in private system `Local`s (cannot start captured, Escape
//! cannot be a release-only key) and each action accepts a single key (no arrow keys).
//!
//! Only active while the cursor is captured (see [`crate::cursor_capture`]).
//! Controls (key codes are *physical* positions, so WASD on QWERTY = ZQSD on AZERTY):
//! - Mouse: look around.
//! - ZQSD / arrows: move horizontally (the view's pitch is ignored). Space: up. C: down.
//!   Shift: speed boost. Mouse wheel: base speed.

use std::f32::consts::FRAC_PI_2;

use bevy::input::mouse::{
    AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollPixelsPerLine,
};
use bevy::prelude::*;

use crate::cursor_capture::is_captured;

pub struct FreeCameraPlugin;

impl Plugin for FreeCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            // `run_if`: the systems are skipped entirely when the cursor is free.
            // `.chain()`: rotate first, then move along the new orientation.
            (look, adjust_speed, fly).chain().run_if(is_captured),
        );
    }
}

/// Marks a camera as controllable. Stores its own state: no global resource needed.
#[derive(Component)]
pub struct FreeCamera {
    /// Base speed in meters per second.
    pub speed: f32,
    pub boost: f32,
    /// Radians per pixel of mouse movement.
    pub sensitivity: f32,
    /// Angles kept separately from the Transform: rebuilding the rotation from yaw/pitch
    /// each frame avoids accumulating roll and floating-point drift.
    yaw: f32,
    pitch: f32,
    initialized: bool,
}

impl Default for FreeCamera {
    fn default() -> Self {
        Self {
            // Fast run (22 km/h): the map in 100 s. Boost: 30 m/s, the map in 20 s.
            // The wheel scales the base speed.
            speed: 12.0,
            boost: 5.0,
            sensitivity: 0.003,
            yaw: 0.0,
            pitch: 0.0,
            initialized: false,
        }
    }
}

/// Pitch limit just below 90° to avoid flipping over the vertical axis.
impl FreeCamera {
    /// Call after rotating the camera's Transform from outside: yaw and pitch are re-read
    /// from it, otherwise the next mouse move would snap back to the old orientation.
    pub fn resync(&mut self) {
        self.initialized = false;
    }
}

const PITCH_LIMIT: f32 = FRAC_PI_2 - 0.01;

fn look(motion: Res<AccumulatedMouseMotion>, mut query: Query<(&mut Transform, &mut FreeCamera)>) {
    for (mut transform, mut cam) in &mut query {
        // Read the starting orientation once, so the spawn `looking_at` is preserved.
        if !cam.initialized {
            let (yaw, pitch, _roll) = transform.rotation.to_euler(EulerRot::YXZ);
            cam.yaw = yaw;
            cam.pitch = pitch;
            cam.initialized = true;
        }

        if motion.delta == Vec2::ZERO {
            continue;
        }

        // No `delta_secs()` here: mouse delta is already a distance travelled this frame.
        // Multiplying by time would make sensitivity depend on framerate.
        cam.yaw -= motion.delta.x * cam.sensitivity;
        cam.pitch = (cam.pitch - motion.delta.y * cam.sensitivity).clamp(-PITCH_LIMIT, PITCH_LIMIT);

        // YXZ order: yaw around world Y, then pitch around local X. No roll.
        transform.rotation = Quat::from_euler(EulerRot::YXZ, cam.yaw, cam.pitch, 0.0);
    }
}

fn adjust_speed(
    scroll: Res<AccumulatedMouseScroll>,
    pixels_per_line: Res<MouseScrollPixelsPerLine>,
    mut query: Query<&mut FreeCamera>,
) {
    // Trackpads report pixels, mouse wheels report lines: Bevy converts to lines for us.
    let steps = scroll.to_lines(&pixels_per_line).delta.y;
    if steps == 0.0 {
        return;
    }
    for mut cam in &mut query {
        // Multiplicative scaling feels linear to the user across small and large speeds.
        cam.speed = (cam.speed * 1.1_f32.powf(steps)).clamp(0.5, 200.0);
    }
}

fn fly(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut query: Query<(&mut Transform, &FreeCamera)>,
) {
    // Build a local-space input vector: x = right, y = up, z = forward.
    let mut input = Vec3::ZERO;
    if keys.any_pressed([KeyCode::KeyW, KeyCode::ArrowUp]) {
        input.z += 1.0;
    }
    if keys.any_pressed([KeyCode::KeyS, KeyCode::ArrowDown]) {
        input.z -= 1.0;
    }
    if keys.any_pressed([KeyCode::KeyD, KeyCode::ArrowRight]) {
        input.x += 1.0;
    }
    if keys.any_pressed([KeyCode::KeyA, KeyCode::ArrowLeft]) {
        input.x -= 1.0;
    }
    if keys.pressed(KeyCode::Space) {
        input.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyC) {
        input.y -= 1.0;
    }
    if input == Vec3::ZERO {
        return;
    }
    // Normalize so diagonals are not faster (√2) than straight lines.
    let input = input.normalize();
    let boosted = keys.pressed(KeyCode::ShiftLeft);

    for (mut transform, cam) in &mut query {
        let speed = if boosted {
            cam.speed * cam.boost
        } else {
            cam.speed
        };
        // Mouse look only steers horizontally: forward is the view direction flattened, so
        // looking down does not dig into the ground. Only Space / C change altitude.
        // No roll: `right` is always horizontal, and up × right is the flat forward.
        let right = *transform.right();
        let forward = Vec3::Y.cross(right);
        let dir = forward * input.z + right * input.x + Vec3::Y * input.y;
        // Here `delta_secs()` IS needed: speed is m/s, so distance = speed × elapsed time.
        transform.translation += dir * speed * time.delta_secs();
    }
}
