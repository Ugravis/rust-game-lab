//! Grid material: [`StandardMaterial`] plus a metric grid drawn in world space (1 m minor
//! lines, 10 m major lines), projected along the surface's dominant normal axis. It sits
//! on the surface itself: no extra pass, no texture, anti-aliased by screen derivatives,
//! faded where lines would get denser than pixels. Aligned across every surface using it,
//! so distances read the same on the ground and on obstacles.

use bevy::asset::embedded_asset;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

pub type GridMaterial = ExtendedMaterial<StandardMaterial, GridExtension>;

/// No parameter: the grid spacing and ink are shader constants.
#[derive(Asset, TypePath, AsBindGroup, Clone, Default)]
pub struct GridExtension {}

impl MaterialExtension for GridExtension {
    fn fragment_shader() -> ShaderRef {
        "embedded://game/maps/grid.wesl".into()
    }
}

pub struct GridMaterialPlugin;

impl Plugin for GridMaterialPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "grid.wesl");
        app.add_plugins(MaterialPlugin::<GridMaterial>::default());
    }
}

/// Grid material over `base`.
pub fn grid_material(base: StandardMaterial) -> GridMaterial {
    ExtendedMaterial {
        base,
        extension: GridExtension {},
    }
}
