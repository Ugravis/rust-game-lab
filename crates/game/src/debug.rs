//! Debug tooling, never part of the shipped game.
//!
//! - `dev`: world inspector, shortcuts window (see [`shortcuts`]), UI zoom (see
//!   [`ui_zoom`]), debug panel (see [`crate::tunables`]), physics debug render,
//!   wireframe and colliders (panel, "Wireframe" and "Physics view" sections), physics clock (see [`physics_clock`]), and the
//!   debug keys: `F1` UI, `F4` camera mode, `F5` reset, `F6` map, `F7` terrain colors, `G` physics render.
//! - `fps`: performance overlay (see [`perf`]), also usable in release builds.

use bevy::prelude::*;

#[cfg(feature = "dev")]
mod legend;
#[cfg(feature = "fps")]
mod perf;
#[cfg(feature = "dev")]
mod physics_clock;
#[cfg(feature = "dev")]
mod shortcuts;
#[cfg(feature = "dev")]
mod ui_zoom;
#[cfg(feature = "dev")]
mod world_inspector;

pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(feature = "dev")]
        app.add_plugins(dev::plugin);
        #[cfg(feature = "fps")]
        app.add_plugins(perf::PerfOverlayPlugin);
    }
}

#[cfg(feature = "dev")]
pub use dev::render_plugin;

#[cfg(feature = "dev")]
mod dev {
    use avian3d::prelude::{PhysicsDebugPlugin, PhysicsGizmos};
    use bevy::pbr::wireframe::{WireframeConfig, WireframePlugin};
    use bevy::prelude::*;
    use bevy::render::RenderPlugin;
    use bevy::render::settings::{WgpuFeatures, WgpuSettings};
    use bevy_inspector_egui::bevy_egui::{EguiPlugin, input::EguiWantsInput};

    use crate::camera::CameraMode;
    use crate::cursor_capture::PointerOverExternalUi;
    use crate::maps::SelectedMap;
    use crate::reset::ResetWorld;
    use crate::terrain::TerrainView;
    use crate::tunables::{DebugPanelPlugin, DebugUiVisible, TunablesAppExt};

    /// Wireframes need GPU features requested when the renderer starts, so this replaces
    /// the default `RenderPlugin` (see `main`). Desktop GPUs (Metal, Vulkan, DX12) have them.
    pub fn render_plugin() -> RenderPlugin {
        RenderPlugin {
            render_creation: WgpuSettings {
                features: WgpuFeatures::POLYGON_MODE_LINE | WgpuFeatures::IMMEDIATES,
                ..default()
            }
            .into(),
            ..default()
        }
    }

    pub(super) fn plugin(app: &mut App) {
        app.add_plugins((
            EguiPlugin::default(),
            super::world_inspector::WorldInspectorPlugin,
            super::shortcuts::ShortcutsPlugin,
            super::ui_zoom::UiZoomPlugin,
            DebugPanelPlugin,
            super::physics_clock::PhysicsClockPlugin,
            super::legend::LegendPlugin,
            PhysicsDebugPlugin,
            WireframePlugin::default(),
        ))
        // Bevy's own resource: `global` draws every mesh's edges, an extra pass over all
        // triangles, so off at startup.
        .register_tunable::<WireframeConfig>("Wireframe")
        // Collider outlines (Avian's gizmos). Off at startup: gizmos are not free.
        .register_tunable::<PhysicsView>("Physics view")
        .add_tunable_action("Map", "Reset world (F5)", |world| {
            world.write_message(ResetWorld);
        })
        .add_systems(
            Update,
            (
                toggle_debug_ui,
                toggle_physics_debug,
                cycle_color_mode,
                apply_physics_view.run_if(resource_changed::<PhysicsView>),
                cycle_map,
                reset_world,
                toggle_camera_mode,
            ),
        )
        // egui computes `EguiWantsInput` in `PostUpdate`; copying it in `Last` makes it
        // available to the next frame's picking (`PreUpdate`), where clicks are handled.
        .add_systems(Last, report_egui_pointer);
    }

    /// `F1`: show / hide the egui windows (world inspector, shortcuts, debug panel, legend).
    /// egui costs CPU time every frame: hide them for cleaner measurements.
    fn toggle_debug_ui(keys: Res<ButtonInput<KeyCode>>, mut visible: ResMut<DebugUiVisible>) {
        if keys.just_pressed(KeyCode::F1) {
            visible.0 = !visible.0;
        }
    }

    /// What the debug render shows. The panel and the `G` key both edit it.
    #[derive(Resource, Reflect, Default)]
    #[reflect(Resource)]
    struct PhysicsView {
        /// Collider outlines. Heavy on a large heightfield (one line per cell edge).
        show_colliders: bool,
    }

    /// `G`: show / hide the colliders.
    fn toggle_physics_debug(keys: Res<ButtonInput<KeyCode>>, mut view: ResMut<PhysicsView>) {
        if keys.just_pressed(KeyCode::KeyG) {
            view.show_colliders = !view.show_colliders;
        }
    }

    /// Also runs on the first frame (a new resource counts as changed): sets the startup state.
    fn apply_physics_view(view: Res<PhysicsView>, mut store: ResMut<GizmoConfigStore>) {
        store.config_mut::<PhysicsGizmos>().0.enabled = view.show_colliders;
    }

    /// `F7`: next terrain color mode.
    fn cycle_color_mode(keys: Res<ButtonInput<KeyCode>>, mut view: ResMut<TerrainView>) {
        if keys.just_pressed(KeyCode::F7) {
            view.color_mode = view.color_mode.next();
        }
    }

    /// `F6`: next map.
    fn cycle_map(keys: Res<ButtonInput<KeyCode>>, mut selected: ResMut<SelectedMap>) {
        if keys.just_pressed(KeyCode::F6) {
            selected.0 = selected.0.next();
        }
    }

    /// `F4`: free ↔ orbit camera.
    fn toggle_camera_mode(keys: Res<ButtonInput<KeyCode>>, mut mode: ResMut<CameraMode>) {
        if keys.just_pressed(KeyCode::F4) {
            *mode = mode.toggled();
        }
    }

    /// `F5`: reset the world (bodies, camera).
    fn reset_world(keys: Res<ButtonInput<KeyCode>>, mut reset: MessageWriter<ResetWorld>) {
        if keys.just_pressed(KeyCode::F5) {
            reset.write(ResetWorld);
        }
    }

    /// Bridges egui to the cursor capture module, which must not depend on egui.
    fn report_egui_pointer(egui: Res<EguiWantsInput>, mut over_ui: ResMut<PointerOverExternalUi>) {
        // Includes `is_pointer_over_area`, which stays true while a button is held (unlike
        // `wants_pointer_input`, the flag egui's picking block relies on), and
        // `is_using_pointer`, which covers resize handles outside the window rect.
        over_ui.set_if_neq(PointerOverExternalUi(egui.wants_any_pointer_input()));
    }
}
