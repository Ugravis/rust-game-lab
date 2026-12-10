//! Debug UI zoom, like a browser's: `Shift +` / `Shift -`, or the "UI zoom" section of the
//! debug panel. Scales every egui window; the bevy_ui performance overlay keeps its size.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy_inspector_egui::InspectorOptions;
use bevy_inspector_egui::bevy_egui::input::EguiWantsInput;
use bevy_inspector_egui::bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use bevy_inspector_egui::prelude::ReflectInspectorOptions;

use crate::tunables::TunablesAppExt;

/// Key steps, browser-like.
const ZOOM_LEVELS: [f32; 11] = [0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];

pub struct UiZoomPlugin;

impl Plugin for UiZoomPlugin {
    fn build(&self, app: &mut App) {
        app.register_tunable::<UiZoom>("UI zoom")
            .expand_tunable_category("UI zoom")
            .add_systems(Update, zoom_keys)
            .add_systems(
                EguiPrimaryContextPass,
                apply_zoom.run_if(resource_changed::<UiZoom>),
            );
    }
}

/// Size of the debug UI. The single source of truth: egui's own `Cmd +/-` zoom is off.
#[derive(Resource, Reflect, InspectorOptions)]
#[reflect(Resource, InspectorOptions)]
struct UiZoom {
    #[inspector(min = 0.5, max = 2.0)]
    factor: f32,
}

impl Default for UiZoom {
    fn default() -> Self {
        Self { factor: 1.0 }
    }
}

/// Also runs on the first frame (a new resource counts as changed).
fn apply_zoom(mut contexts: EguiContexts, zoom: Res<UiZoom>) -> Result {
    let ctx = contexts.ctx_mut()?;
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
    ctx.set_zoom_factor(zoom.factor);
    Ok(())
}

/// Reads the typed character, which already carries Shift (`+` and `_` on QWERTY and Mac
/// AZERTY): the Shift key state can lag the event within a frame. Numpad `+` (and
/// `Shift` + numpad `-`) also work. Ignored while typing in a text field.
fn zoom_keys(
    mut events: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    egui_input: Res<EguiWantsInput>,
    mut zoom: ResMut<UiZoom>,
) {
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let mut steps = 0;
    for event in events.read() {
        if event.state != ButtonState::Pressed || egui_input.wants_keyboard_input() {
            continue;
        }
        let Key::Character(character) = &event.logical_key else {
            continue;
        };
        match character.as_str() {
            "+" => steps += 1,
            "_" => steps -= 1,
            "-" if shift => steps -= 1,
            _ => {}
        }
    }
    if steps != 0 {
        zoom.factor = step(zoom.factor, steps);
    }
}

/// `steps` levels up (or down, negative) from the level nearest to `current` (the panel's
/// slider may have left it between two).
fn step(current: f32, steps: i32) -> f32 {
    let nearest = ZOOM_LEVELS
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - current).abs().total_cmp(&(*b - current).abs()))
        .map_or(0, |(i, _)| i);
    let index = (nearest as i32 + steps).clamp(0, ZOOM_LEVELS.len() as i32 - 1);
    ZOOM_LEVELS[index as usize]
}
