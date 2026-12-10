//! Shortcuts window (top right, unfolded): the settings switched most often, one click
//! away. Each row edits the same resource as its debug key, so both stay in sync.

use bevy::prelude::*;
use bevy_inspector_egui::bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use bevy_inspector_egui::egui;

use crate::camera::CameraMode;
use crate::egui_anchor::anchored;
use crate::maps::{MapKind, SelectedMap};
use crate::terrain::{ColorMode, TerrainView};
use crate::tunables::{DebugPanelSystems, DebugUiVisible};

pub struct ShortcutsPlugin;

impl Plugin for ShortcutsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            EguiPrimaryContextPass,
            // Drawn first: the debug panel, anchored to the same corner, stacks below.
            draw_shortcuts
                .before(DebugPanelSystems)
                .run_if(resource_equals(DebugUiVisible(true))),
        );
    }
}

fn draw_shortcuts(
    mut contexts: EguiContexts,
    mut map: ResMut<SelectedMap>,
    mut camera: ResMut<CameraMode>,
    mut view: ResMut<TerrainView>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    // Edited as copies, written back only when changed: writing through `ResMut` every
    // frame would trigger the systems watching these resources (terrain regeneration).
    let mut selected_map = map.0;
    let mut camera_mode = *camera;
    let mut color_mode = view.color_mode;
    let mut contours = view.contours;

    let window = egui::Window::new("Shortcuts").resizable(false);
    anchored(
        ctx,
        window,
        egui::Id::new("Shortcuts"),
        egui::Align2::RIGHT_TOP,
    )
    .show(ctx, |ui| {
        egui::Grid::new("shortcuts grid")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("Map (F6)");
                ui.horizontal(|ui| {
                    for kind in variants(MapKind::default(), MapKind::next) {
                        ui.selectable_value(&mut selected_map, kind, format!("{kind:?}"));
                    }
                });
                ui.end_row();

                ui.label("Camera (F4)");
                ui.horizontal(|ui| {
                    for mode in variants(CameraMode::default(), CameraMode::toggled) {
                        ui.selectable_value(&mut camera_mode, mode, format!("{mode:?}"));
                    }
                });
                ui.end_row();

                // Terrain views only mean something on the terrain map.
                let on_terrain = selected_map == MapKind::Terrain;
                ui.label("Colors (F7)");
                ui.add_enabled_ui(on_terrain, |ui| {
                    egui::ComboBox::from_id_salt("shortcuts color mode")
                        .selected_text(format!("{color_mode:?}"))
                        .show_ui(ui, |ui| {
                            for mode in variants(ColorMode::default(), ColorMode::next) {
                                ui.selectable_value(&mut color_mode, mode, format!("{mode:?}"));
                            }
                        });
                });
                ui.end_row();

                ui.label("Contours");
                ui.add_enabled(on_terrain, egui::Checkbox::without_text(&mut contours));
                ui.end_row();
            });
    });

    map.set_if_neq(SelectedMap(selected_map));
    camera.set_if_neq(camera_mode);
    if view.color_mode != color_mode {
        view.color_mode = color_mode;
    }
    if view.contours != contours {
        view.contours = contours;
    }
    Ok(())
}

/// Every variant of an enum, from `first`, following `next` until it wraps around.
fn variants<T: Copy + PartialEq>(first: T, next: fn(T) -> T) -> impl Iterator<Item = T> {
    let mut current = Some(first);
    std::iter::from_fn(move || {
        let value = current?;
        let following = next(value);
        current = (following != first).then_some(following);
        Some(value)
    })
}
