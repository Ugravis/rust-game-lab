//! Development tools, compiled only with the `dev` feature.

use bevy::prelude::*;
use bevy_inspector_egui::bevy_egui::{EguiPlugin, input::EguiWantsInput};
use bevy_inspector_egui::quick::WorldInspectorPlugin;

use crate::cursor_capture::PointerOverExternalUi;

pub struct DevPlugin;

impl Plugin for DevPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((EguiPlugin::default(), WorldInspectorPlugin::new()))
            // egui computes `EguiWantsInput` in `PostUpdate`; copying it in `Last` makes it
            // available to the next frame's picking (`PreUpdate`), where clicks are handled.
            .add_systems(Last, report_egui_pointer);
    }
}

/// Bridges egui to the cursor capture module, which must not depend on egui.
fn report_egui_pointer(egui: Res<EguiWantsInput>, mut over_ui: ResMut<PointerOverExternalUi>) {
    // Includes `is_pointer_over_area`, which stays true while a button is held (unlike
    // `wants_pointer_input`, the flag egui's picking block relies on), and
    // `is_using_pointer`, which covers resize handles outside the window rect.
    over_ui.set_if_neq(PointerOverExternalUi(egui.wants_any_pointer_input()));
}
