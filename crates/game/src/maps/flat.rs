//! Flat test map: an infinite physics ground under a large grey plane, plus a metric grid
//! (1 m minor lines, 10 m major lines, red X and blue Z axes) where dev tools are compiled.
//!
//! Cost: 2 triangles, a half-space collider and, with the grid, one transparent full-screen
//! pass. The grid matters: on a uniform ground, speed and scale cannot be judged.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{MapKind, SpawnPoint};

/// Side of the visible ground, in meters. Beyond the fog: its edge is never seen.
const GROUND_SIZE: f32 = 2000.0;
/// Side of the spawn square, in meters.
const SPAWN_SIZE: f32 = 8.0;

pub struct FlatMapPlugin;

impl Plugin for FlatMapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(MapKind::Flat), spawn);
        #[cfg(any(feature = "dev", feature = "fps"))]
        app.add_plugins(bevy::dev_tools::infinite_grid::InfiniteGridPlugin);
    }
}

fn spawn(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Name::new("Flat ground"),
        DespawnOnExit(MapKind::Flat),
        Mesh3d(meshes.add(Plane3d::default().mesh().size(GROUND_SIZE, GROUND_SIZE))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.45, 0.45, 0.45),
            perceptual_roughness: 0.95,
            ..default()
        })),
        RigidBody::Static,
        // Infinite: bodies never fall off the visible edge.
        Collider::half_space(Vec3::Y),
    ));

    #[cfg(any(feature = "dev", feature = "fps"))]
    {
        use bevy::dev_tools::infinite_grid::{InfiniteGrid, InfiniteGridSettings};
        commands.spawn((
            Name::new("Grid"),
            DespawnOnExit(MapKind::Flat),
            InfiniteGrid,
            InfiniteGridSettings {
                fadeout_distance: 200.0,
                minor_line_color: Color::srgb(0.35, 0.35, 0.35),
                major_line_color: Color::srgb(0.2, 0.2, 0.2),
                ..default()
            },
            // The grid is depth-tested without writing depth: coplanar with the ground it
            // would flicker, so it floats 1 cm above.
            Transform::from_xyz(0.0, 0.01, 0.0),
        ));
    }

    commands.insert_resource(SpawnPoint {
        position: Vec3::ZERO,
        facing: Vec3::NEG_Z,
        size: SPAWN_SIZE,
    });
}
