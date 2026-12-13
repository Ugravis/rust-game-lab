//! Debug UI zoom, like a browser's: `Shift +` / `Shift -`, or the "UI zoom" section of the
//! debug panel. Scales every egui window; the bevy_ui performance overlay keeps its size.
//! Same keys and steps as the HUD zoom ([`hud::zoom`]): one press zooms both.

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use bevy_inspector_egui::InspectorOptions;
use bevy_inspector_egui::bevy_egui::input::EguiWantsInput;
use bevy_inspector_egui::bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use bevy_inspector_egui::prelude::ReflectInspectorOptions;

use hud::zoom::{key_steps, step};

use crate::tunables::TunablesAppExt;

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

/// Ignored while typing in a text field.
fn zoom_keys(
    mut events: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    egui_input: Res<EguiWantsInput>,
    mut zoom: ResMut<UiZoom>,
) {
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    // `read()` drains the messages even when they are ignored.
    let steps = key_steps(events.read(), shift);
    if steps != 0 && !egui_input.wants_keyboard_input() {
        zoom.factor = step(zoom.factor, steps);
    }
}
