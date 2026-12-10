//! Orbit camera controller, like three.js `OrbitControls`: the camera turns around a focus
//! point, with a free cursor.
//!
//! Controls (ignored while the pointer is over a debug UI window):
//! - Left drag: rotate around the focus.
//! - Right or middle drag, or Shift + left drag: pan (moves the focus).
//! - Mouse wheel, trackpad pinch: zoom (distance to the focus).

use std::f32::consts::FRAC_PI_2;

use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::ScheduleSystem;
use bevy::input::gestures::PinchGesture;
use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollPixelsPerLine};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::cursor_capture::PointerOverExternalUi;

/// Distance limits to the focus, in meters.
const MIN_RADIUS: f32 = 1.0;
const MAX_RADIUS: f32 = 5000.0;
/// Pitch limit just below 90°: the view never flips over the vertical axis.
const PITCH_LIMIT: f32 = FRAC_PI_2 - 0.01;
/// Zoom factor per wheel line.
const ZOOM_STEP: f32 = 1.1;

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
    /// Set by [`Self::orbit_around`], applied before the next input.
    pending_focus: Option<Vec3>,
    drag: Option<Drag>,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            sensitivity: 0.005,
            focus: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            radius: 10.0,
            pending_focus: None,
            drag: None,
        }
    }
}

impl OrbitCamera {
    /// Orbits around `focus` from where the camera currently is.
    pub fn orbit_around(&mut self, focus: Vec3) {
        self.pending_focus = Some(focus);
    }

    /// Camera position for the current angles and distance.
    fn eye(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        self.focus + self.radius * Vec3::new(cos_pitch * sin_yaw, sin_pitch, cos_pitch * cos_yaw)
    }
}

#[derive(Clone, Copy)]
struct Drag {
    kind: DragKind,
    /// Cursor position on the previous frame, in logical pixels.
    last: Vec2,
}

#[derive(Clone, Copy, PartialEq)]
enum DragKind {
    Rotate,
    Pan,
}

/// Order: take a new focus, read input, then write the Transform.
pub(super) fn systems() -> ScheduleConfigs<ScheduleSystem> {
    (apply_pending_focus, drag, zoom, update_transform).chain()
}

fn apply_pending_focus(mut query: Query<(&Transform, &mut OrbitCamera)>) {
    for (transform, mut orbit) in &mut query {
        let Some(focus) = orbit.pending_focus.take() else {
            continue;
        };
        let offset = transform.translation - focus;
        orbit.focus = focus;
        orbit.radius = offset.length().clamp(MIN_RADIUS, MAX_RADIUS);
        // Inverse of `eye`: angles of the focus → camera direction.
        let dir = offset.normalize_or(Vec3::Z);
        orbit.yaw = dir.x.atan2(dir.z);
        orbit.pitch = dir.y.asin().clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }
}

fn drag(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    over_ui: Res<PointerOverExternalUi>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut query: Query<(&Transform, &Projection, &mut OrbitCamera)>,
) {
    let Some(cursor) = window.cursor_position() else {
        return;
    };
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
            let kind = if pan_button || shift {
                DragKind::Pan
            } else {
                DragKind::Rotate
            };
            orbit.drag = Some(Drag { kind, last: cursor });
        }
        let Some(drag) = orbit.drag else {
            continue;
        };
        let delta = cursor - drag.last;
        orbit.drag = Some(Drag {
            last: cursor,
            ..drag
        });
        if delta == Vec2::ZERO {
            continue;
        }
        match drag.kind {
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
                // World size of one pixel at the focus distance: the point under the
                // cursor follows it.
                let meters_per_pixel = 2.0 * orbit.radius * (fov * 0.5).tan() / window_height;
                let shift =
                    (-delta.x * *transform.right() + delta.y * *transform.up()) * meters_per_pixel;
                orbit.focus += shift;
            }
        }
    }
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
        let target = Transform::from_translation(orbit.eye()).looking_at(orbit.focus, Vec3::Y);
        // Written only when it moves: a still camera triggers no transform propagation.
        transform.set_if_neq(target);
    }
}
