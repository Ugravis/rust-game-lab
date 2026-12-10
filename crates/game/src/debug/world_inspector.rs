//! World inspector window: bevy-inspector-egui's `ui_for_world`, in a window folded at
//! startup and anchored to the top left corner (the crate's `WorldInspectorPlugin` opens
//! unfolded and has no layout options).

use bevy::prelude::*;
use bevy_inspector_egui::DefaultInspectorConfigPlugin;
use bevy_inspector_egui::bevy_egui::{EguiContext, EguiPrimaryContextPass, PrimaryEguiContext};
use bevy_inspector_egui::{bevy_inspector, egui};

use crate::egui_anchor::anchored;
use crate::tunables::DebugUiVisible;

const DEFAULT_SIZE: [f32; 2] = [320.0, 320.0];

pub struct WorldInspectorPlugin;

impl Plugin for WorldInspectorPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<DefaultInspectorConfigPlugin>() {
            app.add_plugins(DefaultInspectorConfigPlugin);
        }
        app.add_systems(
            EguiPrimaryContextPass,
            draw_world_inspector.run_if(resource_equals(DebugUiVisible(true))),
        );
    }
}

/// Exclusive system: the inspector edits any component or resource.
fn draw_world_inspector(world: &mut World) {
    let Ok(ctx) = world
        .query_filtered::<&mut EguiContext, With<PrimaryEguiContext>>()
        .single(world)
    else {
        return;
    };
    // Cheap handle clone (Arc): releases the borrow on `world`.
    let mut ctx = ctx.clone();
    let ctx = ctx.get_mut();
    let window = egui::Window::new("World inspector")
        .default_open(false)
        .default_size(DEFAULT_SIZE);
    anchored(
        ctx,
        window,
        egui::Id::new("World inspector"),
        egui::Align2::LEFT_TOP,
    )
    .show(ctx, |ui| {
        egui::ScrollArea::both().show(ui, |ui| {
            bevy_inspector::ui_for_world(world, ui);
            ui.allocate_space(ui.available_size());
        });
    });
}
