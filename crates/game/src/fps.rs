//! On-screen FPS overlay, compiled only with the `fps` feature.

use bevy::dev_tools::fps_overlay::FpsOverlayPlugin;
use bevy::prelude::*;

pub struct FpsPlugin;

impl Plugin for FpsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FpsOverlayPlugin::default());
    }
}
