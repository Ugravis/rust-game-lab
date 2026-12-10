//! Orbit camera controller, like three.js `OrbitControls`: the camera turns around a focus
//! point, with a free cursor. [`OrbitCamera::frame`] fits a sphere (the whole map) in view.
//!
//! Controls (ignored while the pointer is over a debug UI window):
//! - Left drag: rotate around the focus.
//! - Right or middle drag, or Shift + left drag: pan (moves the focus).
//! - Mouse wheel, trackpad pinch: zoom (distance to the focus).
//!
//! During a drag the cursor stays visible, held in place ([`CursorHeld`]).

use std::f32::consts::FRAC_PI_2;

use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::ScheduleSystem;
use bevy::input::gestures::PinchGesture;
use bevy::input::mouse::{
    AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollPixelsPerLine,
};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::cursor_capture::{CursorHeld, PointerOverExternalUi};

/// Distance limits to the focus, in meters.
const MIN_RADIUS: f32 = 1.0;
const MAX_RADIUS: f32 = 5000.0;
/// Pitch limit: straight down (or up), never past it, so the view never flips over.
const PITCH_LIMIT: f32 = FRAC_PI_2;
/// Zoom factor per wheel line.
const ZOOM_STEP: f32 = 1.1;
/// Elevation of the framed overview. 90°: straight top-down view.
const FRAME_PITCH: f32 = FRAC_PI_2;
/// Heading of the framed overview. 0: north (-Z) at the top of the screen, map edges
/// aligned with the screen.
const FRAME_YAW: f32 = 0.0;
/// Framing distance factor: 1 fits the whole bounding sphere, lower zooms in. The sphere
/// is conservative for a flat map seen from above: below 1 the map still fits.
const FRAME_MARGIN: f32 = 0.8;

/// Orbit state of a camera. The camera's Transform is derived from it while orbiting.
#[derive(Component)]
pub struct OrbitCamera {
    /// Radians per pixel of drag.
    pub sensitivity: f32,
    focus: Vec3,
    /// Horizontal angle around the focus, and elevation (positive: from above).
    yaw: f32,
    pitch: f32,
    radius: f32,
    /// Set by [`Self::orbit_around`] / [`Self::frame`], applied before the next input.
    pending: Option<Pending>,
    drag: Option<DragKind>,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            sensitivity: 0.005,
            focus: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            radius: 10.0,
            pending: None,
            drag: None,
        }
    }
}

impl OrbitCamera {
    /// Orbits around `focus` from where the camera currently is.
    pub fn orbit_around(&mut self, focus: Vec3) {
        self.pending = Some(Pending::Around(focus));
    }

    /// Orbits around `center`, far enough to see the whole sphere, from above, keeping the
    /// current heading.
    pub fn frame(&mut self, center: Vec3, radius: f32) {
        self.pending = Some(Pending::Frame { center, radius });
    }

    /// Camera position for the current angles and distance.
    fn eye(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        self.focus + self.radius * Vec3::new(cos_pitch * sin_yaw, sin_pitch, cos_pitch * cos_yaw)
    }
}

#[derive(Clone, Copy)]
enum Pending {
    Around(Vec3),
    Frame { center: Vec3, radius: f32 },
}

#[derive(Clone, Copy, PartialEq)]
enum DragKind {
    Rotate,
    Pan,
}

/// Order: take a new focus, read input, then write the Transform.
pub(super) fn systems() -> ScheduleConfigs<ScheduleSystem> {
    (apply_pending, drag, zoom, update_transform).chain()
}

fn apply_pending(mut query: Query<(&Transform, &Projection, &mut OrbitCamera)>) {
    for (transform, projection, mut orbit) in &mut query {
        let Some(pending) = orbit.pending.take() else {
            continue;
        };
        let (focus, radius, yaw, pitch) = match pending {
            Pending::Around(focus) => {
                // Angles of the focus → camera direction (inverse of `eye`).
                let offset = transform.translation - focus;
                let dir = offset.normalize_or(Vec3::Z);
                (focus, offset.length(), dir.x.atan2(dir.z), dir.y.asin())
            }
            Pending::Frame { center, radius } => {
                // The sphere fits the narrower of the two fields of view.
                let half_fov = match projection {
                    Projection::Perspective(p) => {
                        let half_vertical = p.fov * 0.5;
                        let half_horizontal = (half_vertical.tan() * p.aspect_ratio).atan();
                        half_vertical.min(half_horizontal)
                    }
                    _ => FRAC_PI_2 * 0.5,
                };
                let distance = radius * FRAME_MARGIN / half_fov.sin();
                (center, distance, FRAME_YAW, FRAME_PITCH)
            }
        };
        orbit.yaw = yaw;
        orbit.focus = focus;
        orbit.radius = radius.clamp(MIN_RADIUS, MAX_RADIUS);
        orbit.pitch = pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }
}

fn drag(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    over_ui: Res<PointerOverExternalUi>,
    mut held: ResMut<CursorHeld>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut query: Query<(&Transform, &Projection, &mut OrbitCamera)>,
) {
    let pan_button = buttons.any_just_pressed([MouseButton::Right, MouseButton::Middle]);
    let rotate_button = buttons.just_pressed(MouseButton::Left);
    let released =
        !buttons.any_pressed([MouseButton::Left, MouseButton::Right, MouseButton::Middle]);
    let window_height = window.height();

    for (transform, projection, mut orbit) in &mut query {
        if released {
            orbit.drag = None;
            continue;
        }
        // A drag starting on a UI window belongs to that window.
        if orbit.drag.is_none() && (pan_button || rotate_button) && !over_ui.0 {
            let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
            orbit.drag = Some(if pan_button || shift {
                DragKind::Pan
            } else {
                DragKind::Rotate
            });
        }
        // Raw mouse motion: the cursor is locked, its position does not change.
        let delta = motion.delta;
        let Some(kind) = orbit.drag else {
            continue;
        };
        if delta == Vec2::ZERO {
            continue;
        }
        match kind {
            DragKind::Rotate => {
                // Drag right: the scene turns right. Drag down: view from higher up.
                orbit.yaw -= delta.x * orbit.sensitivity;
                orbit.pitch =
                    (orbit.pitch + delta.y * orbit.sensitivity).clamp(-PITCH_LIMIT, PITCH_LIMIT);
            }
            DragKind::Pan => {
                let fov = match projection {
                    Projection::Perspective(p) => p.fov,
                    _ => FRAC_PI_2,
                };
                // World size of one pixel at the focus distance: the ground under the
                // cursor follows the mouse.
                let meters_per_pixel = 2.0 * orbit.radius * (fov * 0.5).tan() / window_height;
                let shift =
                    (-delta.x * *transform.right() + delta.y * *transform.up()) * meters_per_pixel;
                orbit.focus += shift;
            }
        }
    }
    let dragging = query.iter().any(|(_, _, orbit)| orbit.drag.is_some());
    held.set_if_neq(CursorHeld(dragging));
}

fn zoom(
    scroll: Res<AccumulatedMouseScroll>,
    pixels_per_line: Res<MouseScrollPixelsPerLine>,
    mut pinch: MessageReader<PinchGesture>,
    over_ui: Res<PointerOverExternalUi>,
    mut query: Query<&mut OrbitCamera>,
) {
    // Drained every frame, even over UI: stale gestures must not apply later.
    let pinch: f32 = pinch.read().map(|gesture| gesture.0).sum();
    if over_ui.0 {
        return;
    }
    // Wheel up / pinch out: closer. Multiplicative: same feel near and far.
    let lines = scroll.to_lines(&pixels_per_line).delta.y;
    let factor = ZOOM_STEP.powf(-lines) * (1.0 - pinch).max(0.1);
    if factor == 1.0 {
        return;
    }
    for mut orbit in &mut query {
        orbit.radius = (orbit.radius * factor).clamp(MIN_RADIUS, MAX_RADIUS);
    }
}

fn update_transform(mut query: Query<(&mut Transform, &OrbitCamera)>) {
    for (mut transform, orbit) in &mut query {
        // Built from the angles rather than `looking_at(focus, Y)`: exact and roll-free even
        // straight down, where "up" would be parallel to the view direction.
        let rotation = Quat::from_euler(EulerRot::YXZ, orbit.yaw, -orbit.pitch, 0.0);
        let target = Transform::from_translation(orbit.eye()).with_rotation(rotation);
        // Written only when it moves: a still camera triggers no transform propagation.
        transform.set_if_neq(target);
    }
}
