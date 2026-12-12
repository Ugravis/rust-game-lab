//! Player camera: follows the active vehicle ([`vehicle::ActiveVehicle`]).
//!
//! Two views ([`PlayerView`], `V` or the shortcuts window):
//! - first person: at the driver's eye, turning with the vehicle;
//! - third person: behind the vehicle, around a point above it, following its heading
//!   (not its pitch and roll: the horizon stays level).
//!
//! The mouse turns the view around (cursor captured), the wheel sets the third-person
//! distance. While the vehicle moves, a view left alone for
//! [`PlayerCameraSettings::recenter_delay`] swings back to straight ahead; a stopped
//! vehicle keeps the view where the player left it.

use std::f32::consts::PI;

use avian3d::prelude::LinearVelocity;
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::ScheduleSystem;
use bevy::input::mouse::{
    AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollPixelsPerLine,
};
use bevy::prelude::*;
use vehicle::{ActiveVehicle, VehicleBody};

use crate::cursor_capture::{CursorCaptured, PointerOverExternalUi};
use crate::tunables::TunablesAppExt;

/// First person: how far the head turns, rad.
const LOOK_YAW_LIMIT: f32 = 150.0 * PI / 180.0;
const LOOK_PITCH_LIMIT: f32 = 80.0 * PI / 180.0;
/// Third person: elevation limits around the vehicle, rad.
const CHASE_ELEVATION_MIN: f32 = -5.0 * PI / 180.0;
const CHASE_ELEVATION_MAX: f32 = 80.0 * PI / 180.0;
/// Third person distance limits, m, and wheel step.
const CHASE_DISTANCE_MIN: f32 = 3.0;
const CHASE_DISTANCE_MAX: f32 = 40.0;
const ZOOM_STEP: f32 = 1.1;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<PlayerView>()
        .register_tunable::<PlayerCameraSettings>("Player camera");
}

/// Order: switch view, read the mouse, then place the camera.
pub(super) fn systems() -> ScheduleConfigs<ScheduleSystem> {
    (toggle_view, look, zoom, follow).chain()
}

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlayerView {
    FirstPerson,
    #[default]
    ThirdPerson,
}

impl PlayerView {
    pub fn toggled(self) -> Self {
        match self {
            Self::FirstPerson => Self::ThirdPerson,
            Self::ThirdPerson => Self::FirstPerson,
        }
    }
}

#[derive(Resource, Reflect, Clone)]
#[reflect(Resource)]
#[cfg_attr(feature = "dev", derive(bevy_inspector_egui::InspectorOptions))]
#[cfg_attr(
    feature = "dev",
    reflect(bevy_inspector_egui::prelude::InspectorOptions)
)]
pub struct PlayerCameraSettings {
    /// Below this speed the view never swings back: the player looks around a stopped
    /// vehicle.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 10.0, suffix = " m/s"))]
    pub recenter_min_speed: f32,
    /// Time without mouse movement before the view swings back.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 10.0, suffix = " s"))]
    pub recenter_delay: f32,
    /// Swing-back speed: share of the offset removed per second (exponential).
    #[cfg_attr(feature = "dev", inspector(min = 0.1, max = 20.0, suffix = " /s"))]
    pub recenter_rate: f32,
    /// Radians per pixel of mouse movement.
    #[cfg_attr(feature = "dev", inspector(min = 0.0005, max = 0.01))]
    pub sensitivity: f32,
    /// Third person: default distance to the vehicle.
    #[cfg_attr(feature = "dev", inspector(min = 3.0, max = 40.0, suffix = " m"))]
    pub chase_distance: f32,
    /// Third person: height of the point looked at, above the vehicle's origin.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 5.0, suffix = " m"))]
    pub chase_height: f32,
    /// Third person: default elevation.
    #[cfg_attr(feature = "dev", inspector(min = -5.0, max = 80.0, suffix = "°"))]
    pub chase_elevation_deg: f32,
}

impl Default for PlayerCameraSettings {
    fn default() -> Self {
        Self {
            recenter_min_speed: 1.0,
            recenter_delay: 1.5,
            recenter_rate: 3.0,
            sensitivity: 0.003,
            chase_distance: 8.0,
            chase_height: 1.2,
            chase_elevation_deg: 12.0,
        }
    }
}

/// Player camera state, on the camera entity.
#[derive(Component, Default)]
pub struct PlayerCamera {
    /// Mouse offsets from straight ahead, rad. Pitch: positive looks up.
    yaw: f32,
    pitch: f32,
    /// Time since the last mouse movement, s.
    idle: f32,
    /// Third-person distance set by the wheel; `None`: the default.
    distance: Option<f32>,
}

impl PlayerCamera {
    /// Straight ahead, default distance.
    pub fn recenter(&mut self) {
        *self = Self::default();
    }
}

fn toggle_view(keys: Res<ButtonInput<KeyCode>>, mut view: ResMut<PlayerView>) {
    if keys.just_pressed(KeyCode::KeyV) {
        *view = view.toggled();
    }
}

fn look(
    motion: Res<AccumulatedMouseMotion>,
    captured: Res<CursorCaptured>,
    settings: Res<PlayerCameraSettings>,
    time: Res<Time>,
    active: Res<ActiveVehicle>,
    velocities: Query<&LinearVelocity>,
    mut camera: Single<&mut PlayerCamera>,
) {
    if captured.0 && motion.delta != Vec2::ZERO {
        // Mouse right: view turns right. Mouse down: view looks down.
        camera.yaw = wrap_angle(camera.yaw - motion.delta.x * settings.sensitivity);
        camera.pitch = (camera.pitch - motion.delta.y * settings.sensitivity)
            .clamp(-LOOK_PITCH_LIMIT, LOOK_PITCH_LIMIT);
        camera.idle = 0.0;
        return;
    }
    let speed = active
        .0
        .and_then(|entity| velocities.get(entity).ok())
        .map_or(0.0, |velocity| velocity.length());
    if speed < settings.recenter_min_speed {
        // Stopped: the view stays, and the delay starts over once moving.
        camera.idle = 0.0;
        return;
    }
    camera.idle += time.delta_secs();
    if camera.idle > settings.recenter_delay && (camera.yaw != 0.0 || camera.pitch != 0.0) {
        // Exponential: fast at first, smooth at the end, and framerate-independent.
        let keep = (-settings.recenter_rate * time.delta_secs()).exp();
        camera.yaw *= keep;
        camera.pitch *= keep;
        if camera.yaw.abs() < 1e-4 && camera.pitch.abs() < 1e-4 {
            (camera.yaw, camera.pitch) = (0.0, 0.0);
        }
    }
}

fn zoom(
    scroll: Res<AccumulatedMouseScroll>,
    pixels_per_line: Res<MouseScrollPixelsPerLine>,
    settings: Res<PlayerCameraSettings>,
    view: Res<PlayerView>,
    over_ui: Res<PointerOverExternalUi>,
    mut camera: Single<&mut PlayerCamera>,
) {
    let lines = scroll.to_lines(&pixels_per_line).delta.y;
    if lines == 0.0 || over_ui.0 || *view != PlayerView::ThirdPerson {
        return;
    }
    let distance = camera.distance.unwrap_or(settings.chase_distance);
    camera.distance =
        Some((distance * ZOOM_STEP.powf(-lines)).clamp(CHASE_DISTANCE_MIN, CHASE_DISTANCE_MAX));
}

fn follow(
    active: Res<ActiveVehicle>,
    view: Res<PlayerView>,
    settings: Res<PlayerCameraSettings>,
    vehicles: Query<(&Transform, &VehicleBody), Without<PlayerCamera>>,
    camera: Single<(&mut Transform, &PlayerCamera)>,
) {
    // No vehicle (yet): the camera stays where it is.
    let Some((vehicle, body)) = active.0.and_then(|entity| vehicles.get(entity).ok()) else {
        return;
    };
    let (mut transform, camera) = camera.into_inner();
    let target = match *view {
        PlayerView::FirstPerson => {
            let yaw = camera.yaw.clamp(-LOOK_YAW_LIMIT, LOOK_YAW_LIMIT);
            let look = Quat::from_euler(EulerRot::YXZ, yaw, camera.pitch, 0.0);
            Transform::from_translation(vehicle.transform_point(body.driver_eye))
                .with_rotation(vehicle.rotation * look)
        }
        PlayerView::ThirdPerson => {
            // Heading only: the angle of the vehicle's rear direction around world y.
            let back = vehicle.back();
            let heading = back.x.atan2(back.z);
            let yaw = heading + camera.yaw;
            let elevation = (settings.chase_elevation_deg.to_radians() - camera.pitch)
                .clamp(CHASE_ELEVATION_MIN, CHASE_ELEVATION_MAX);
            let distance = camera.distance.unwrap_or(settings.chase_distance);
            let focus = vehicle.translation + Vec3::Y * settings.chase_height;
            let (sin_yaw, cos_yaw) = yaw.sin_cos();
            let (sin_el, cos_el) = elevation.sin_cos();
            let eye = focus + distance * Vec3::new(cos_el * sin_yaw, sin_el, cos_el * cos_yaw);
            Transform::from_translation(eye).with_rotation(Quat::from_euler(
                EulerRot::YXZ,
                yaw,
                -elevation,
                0.0,
            ))
        }
    };
    transform.set_if_neq(target);
}

/// Angle in [-π, π]: the swing back takes the short way.
fn wrap_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(2.0 * PI) - PI
}
