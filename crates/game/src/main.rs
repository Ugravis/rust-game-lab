//! Game entry point: configures the window and assembles the plugins. No game logic here.

mod camera;
mod cursor_capture;
mod sandbox;

#[cfg(feature = "dev")]
mod dev;
#[cfg(feature = "fps")]
mod fps;

use bevy::prelude::*;
use bevy::window::PresentMode;

fn main() -> AppExit {
    let mut app = App::new();

    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Rust Game Lab".into(),
            present_mode: PresentMode::AutoVsync,
            ..default()
        }),
        ..default()
    }))
    .add_plugins((
        cursor_capture::CursorCapturePlugin,
        camera::FreeCameraPlugin,
        sandbox::SandboxPlugin,
    ));

    #[cfg(feature = "dev")]
    app.add_plugins(dev::DevPlugin);
    #[cfg(feature = "fps")]
    app.add_plugins(fps::FpsPlugin);

    app.run()
}
