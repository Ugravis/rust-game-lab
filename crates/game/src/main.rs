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

fn main() -> AppExit {
    let mut app = App::new();

    let plugins = DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Rust Game Lab".into(),
            present_mode: PresentMode::AutoVsync,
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
        vehicle::VehiclePlugin,
    ));

    #[cfg(any(feature = "dev", feature = "fps"))]
    app.add_plugins(debug::DebugPlugin);

    app.run()
}
