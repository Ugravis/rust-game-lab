//! Game entry point: configures the window and assembles the plugins. No game logic here.

mod camera;
mod cursor_capture;
#[cfg(any(feature = "dev", feature = "fps"))]
mod debug;
#[cfg(feature = "dev")]
mod egui_anchor;
mod environment;
mod maps;
mod physics;
mod reset;
mod sandbox;
mod terrain;
mod tunables;

use bevy::prelude::*;
use bevy::window::PresentMode;
#[cfg(feature = "dev")]
use bevy::window::{MonitorSelection, PrimaryWindow};

fn main() -> AppExit {
    let mut app = App::new();

    let plugins = DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Rust Game Lab".into(),
            present_mode: PresentMode::AutoVsync,
            // Dev builds open on the OS main display, leaving external screens to the editor.
            #[cfg(feature = "dev")]
            position: WindowPosition::Centered(MonitorSelection::Primary),
            ..default()
        }),
        ..default()
    });
    #[cfg(feature = "dev")]
    let plugins = plugins.set(debug::render_plugin());

    app.add_plugins(plugins).add_plugins((
        cursor_capture::CursorCapturePlugin,
        camera::CameraPlugin,
        physics::PhysicsPlugin,
        reset::ResetPlugin,
        environment::EnvironmentPlugin,
        maps::MapsPlugin,
        sandbox::SandboxPlugin,
        terrain::TerrainPlugin,
        hud::HudPlugin,
        vehicle::VehiclePlugin,
    ));

    #[cfg(any(feature = "dev", feature = "fps"))]
    app.add_plugins(debug::DebugPlugin);

    app.add_systems(Startup, set_hud_font).configure_sets(
        Update,
        // HUD keys stay quiet while a text field has the keyboard.
        hud::HudSystems::Input.run_if(resource_equals(cursor_capture::KeyboardOverExternalUi(
            false,
        ))),
    );

    #[cfg(feature = "dev")]
    app.add_systems(Startup, maximize_window);

    app.run()
}

/// The HUD's fonts: Bevy's built-in one lacks accents, symbols (°) and icons.
fn set_hud_font(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(hud::theme::HudFonts {
        regular: assets.load("fonts/Inter-Regular.ttf"),
        strong: assets.load("fonts/Inter-SemiBold.ttf"),
        icons: assets.load("fonts/Lucide.ttf"),
    });
}

/// Fills the display's work area while keeping the window decorated (not fullscreen).
#[cfg(feature = "dev")]
fn maximize_window(mut window: Single<&mut Window, With<PrimaryWindow>>) {
    window.set_maximized(true);
}
