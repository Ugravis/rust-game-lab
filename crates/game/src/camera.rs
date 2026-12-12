//! Camera controllers. One camera, three modes ([`CameraMode`], debug panel "Camera"):
//! - [`CameraMode::Free`]: free-fly, FPS-style mouse look, cursor captured (below).
//! - [`CameraMode::Orbit`]: turns around a focus point, cursor free (see [`orbit`]).
//! - [`CameraMode::Player`]: drives the active vehicle, first or third person, cursor
//!   captured (see [`player`]). The keyboard drives only in this mode.
//!
//! Orbit is the map overview: switching to it frames the whole map ([`MapBounds`]).
//! Switching back to free returns to the free view left when leaving it.
//!
//! Free-fly controller:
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
use vehicle::VehicleInputEnabled;

use crate::cursor_capture::{
    CaptureOnClick, CursorCaptured, CursorHeld, PointerOverExternalUi, is_captured,
};
use crate::maps::MapBounds;
use crate::reset::ResetWorld;
use crate::tunables::TunablesAppExt;

mod orbit;
mod player;

pub use orbit::OrbitCamera;
pub use player::PlayerCamera;

/// Orbit distance when the map has no bounds yet (still generating), in meters.
const DEFAULT_FOCUS_DISTANCE: f32 = 30.0;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.register_tunable::<CameraMode>("Camera")
            .init_resource::<ActiveCameraMode>()
            .add_systems(
                Update,
                (
                    reset_camera.run_if(on_message::<ResetWorld>),
                    apply_mode.run_if(resource_changed::<CameraMode>),
                    // Controllers follow the *applied* mode: a request written mid-frame,
                    // after `apply_mode`, must not run a controller that was not set up.
                    // `.chain()`: rotate first, then move along the new orientation.
                    (look, adjust_speed, fly).chain().run_if(
                        resource_equals(ActiveCameraMode(CameraMode::Free)).and_then(is_captured),
                    ),
                    orbit::systems().run_if(resource_equals(ActiveCameraMode(CameraMode::Orbit))),
                    player::systems().run_if(resource_equals(ActiveCameraMode(CameraMode::Player))),
                )
                    .chain(),
            )
            .add_plugins(player::plugin);
    }
}

#[derive(Resource, Reflect, Default, Clone, Copy, PartialEq, Eq, Debug)]
#[reflect(Resource)]
pub enum CameraMode {
    Free,
    Orbit,
    /// Drives the active vehicle. The game starts in it.
    #[default]
    Player,
}

impl CameraMode {
    /// Next mode, in declaration order, wrapping around.
    #[cfg_attr(
        not(feature = "dev"),
        expect(dead_code, reason = "only the dev camera key uses it")
    )]
    pub fn next(self) -> Self {
        match self {
            Self::Free => Self::Orbit,
            Self::Orbit => Self::Player,
            Self::Player => Self::Free,
        }
    }
}

/// The mode currently driving the camera: [`CameraMode`] once applied. Read-only outside
/// this module.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct ActiveCameraMode(pub CameraMode);

/// World reset: back to the mode and view the game opens in, behind the vehicle.
fn reset_camera(
    mut mode: ResMut<CameraMode>,
    mut view: ResMut<player::PlayerView>,
    mut player: Single<&mut PlayerCamera>,
) {
    mode.set_if_neq(CameraMode::default());
    view.set_if_neq(default());
    player.recenter();
}

/// Hands the cursor to the new mode. Leaving free: parks the free view. Orbit: frames the
/// map. Free: back to the parked view. Player: view centered, keyboard to the vehicle.
fn apply_mode(
    mode: Res<CameraMode>,
    mut active: ResMut<ActiveCameraMode>,
    bounds: Option<Res<MapBounds>>,
    mut captured: ResMut<CursorCaptured>,
    mut capture_on_click: ResMut<CaptureOnClick>,
    mut held: ResMut<CursorHeld>,
    mut driving: ResMut<VehicleInputEnabled>,
    camera: Single<(
        &mut Transform,
        &mut FreeCamera,
        &mut OrbitCamera,
        &mut PlayerCamera,
    )>,
) {
    // Also runs when the request is rewritten with the same mode: nothing to do then.
    if active.0 == *mode && !mode.is_added() {
        return;
    }
    let previous = active.0;
    active.0 = *mode;
    let (mut transform, mut free, mut orbit, mut player) = camera.into_inner();
    let orbiting = *mode == CameraMode::Orbit;
    // Orbit drags need the cursor: clicks on the scene must not capture it.
    capture_on_click.set_if_neq(CaptureOnClick(!orbiting));
    captured.set_if_neq(CursorCaptured(!orbiting));
    // A drag interrupted by the switch must not leave the cursor locked.
    held.set_if_neq(CursorHeld(false));
    driving.set_if_neq(VehicleInputEnabled(*mode == CameraMode::Player));
    if previous == CameraMode::Free && *mode != CameraMode::Free {
        free.parked = Some(*transform);
    }
    match *mode {
        CameraMode::Orbit => match bounds {
            Some(bounds) => orbit.frame(bounds.center, bounds.radius),
            None => orbit
                .orbit_around(transform.translation + transform.forward() * DEFAULT_FOCUS_DISTANCE),
        },
        CameraMode::Free => {
            // `None` at startup (never left): the camera stays put.
            if let Some(parked) = free.parked.take() {
                *transform = parked;
            }
            free.resync();
        }
        CameraMode::Player => player.recenter(),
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
    /// Free view saved while another mode drives the camera, restored when coming back.
    pub parked: Option<Transform>,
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
            parked: None,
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
    over_ui: Res<PointerOverExternalUi>,
    mut query: Query<&mut FreeCamera>,
) {
    // Trackpads report pixels, mouse wheels report lines: Bevy converts to lines for us.
    let steps = scroll.to_lines(&pixels_per_line).delta.y;
    if steps == 0.0 || over_ui.0 {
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
