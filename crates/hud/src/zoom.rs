//! HUD zoom, like a browser's: `Shift +` / `Shift -`. Scales the HUD alone through
//! [`RemSize`] (every HUD size is in `rem`, see [`crate::theme`]).
//!
//! [`key_steps`] and [`step`] are shared with other UI layers (the debug panels), so one
//! key press zooms every panel by the same step.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::text::RemSize;

use crate::HudSystems;
use crate::theme::REM_PX;

/// Key steps, browser-like.
pub const ZOOM_LEVELS: [f32; 11] = [0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<HudZoom>().add_systems(
        Update,
        (
            zoom_keys.in_set(HudSystems::Input),
            apply_zoom.run_if(resource_changed::<HudZoom>),
        )
            .chain(),
    );
}

/// HUD size factor.
#[derive(Resource, Reflect, Clone, Copy, PartialEq, Debug)]
#[reflect(Resource)]
pub struct HudZoom(pub f32);

impl Default for HudZoom {
    fn default() -> Self {
        Self(1.0)
    }
}

/// Zoom steps asked by this frame's key presses: positive in, negative out. Reads the
/// typed character, which already carries Shift (`+` and `_` on QWERTY and Mac AZERTY):
/// the Shift key state can lag the event within a frame. Numpad `+` (and `Shift` + numpad
/// `-`) also work.
pub fn key_steps<'a>(events: impl Iterator<Item = &'a KeyboardInput>, shift: bool) -> i32 {
    events
        .filter(|event| event.state == ButtonState::Pressed)
        .map(|event| match &event.logical_key {
            Key::Character(character) => match character.as_str() {
                "+" => 1,
                "_" => -1,
                "-" if shift => -1,
                _ => 0,
            },
            _ => 0,
        })
        .sum()
}

/// `steps` levels up (or down, negative) from the level nearest to `current` (a slider may
/// have left it between two).
pub fn step(current: f32, steps: i32) -> f32 {
    let nearest = ZOOM_LEVELS
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - current).abs().total_cmp(&(*b - current).abs()))
        .map_or(0, |(i, _)| i);
    let index = (nearest as i32 + steps).clamp(0, ZOOM_LEVELS.len() as i32 - 1);
    ZOOM_LEVELS[index as usize]
}

fn zoom_keys(
    mut events: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    mut zoom: ResMut<HudZoom>,
) {
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let steps = key_steps(events.read(), shift);
    if steps != 0 {
        zoom.0 = step(zoom.0, steps);
    }
}

/// Also runs on the first frame (a new resource counts as changed).
fn apply_zoom(zoom: Res<HudZoom>, mut rem: ResMut<RemSize>) {
    rem.set_if_neq(RemSize(REM_PX * zoom.0));
}
