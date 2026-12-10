//! Flat test map: a 200 m grey square, plus a metric grid (1 m minor lines, 10 m major
//! lines, red X and blue Z axes) where dev tools are compiled. Small enough for the orbit
//! overview to show it whole.
//!
//! A wall of crates and two balls give physics something to do (pause, step, reset tests).
//!
//! Cost: 2 triangles of ground, a box collider, 14 small dynamic bodies (asleep once
//! settled) and, with the grid, one transparent full-screen pass. The grid matters: on a
//! uniform ground, speed and scale cannot be judged.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{MapBounds, MapKind, SpawnPoint};
use crate::reset::ResetTo;

/// Side of the ground, in meters.
const GROUND_SIZE: f32 = 200.0;
/// Thickness of the ground collider, below the surface.
const GROUND_THICKNESS: f32 = 1.0;
/// Side of the spawn square, in meters.
const SPAWN_SIZE: f32 = 8.0;
/// Crate side, in meters.
const CRATE: f32 = 0.8;
/// Crate wall: columns × rows, centered this far in front of the spawn (towards -Z).
const WALL: (u32, u32) = (4, 3);
const WALL_DISTANCE: f32 = 10.0;
const BALL_RADIUS: f32 = 0.4;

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
        // Same extent as the visible ground: bodies fall off its edge, not in mid-air.
        children![(
            Collider::cuboid(GROUND_SIZE, GROUND_THICKNESS, GROUND_SIZE),
            Transform::from_xyz(0.0, -GROUND_THICKNESS * 0.5, 0.0),
        )],
    ));

    #[cfg(any(feature = "dev", feature = "fps"))]
    {
        use bevy::dev_tools::infinite_grid::{InfiniteGrid, InfiniteGridSettings};
        commands.spawn((
            Name::new("Grid"),
            DespawnOnExit(MapKind::Flat),
            InfiniteGrid,
            InfiniteGridSettings {
                // The grid is infinite, the ground is not: fading out at half the ground
                // size keeps lines mostly on it. Also faded out in the orbit overview.
                fadeout_distance: GROUND_SIZE * 0.5,
                minor_line_color: Color::srgb(0.35, 0.35, 0.35),
                major_line_color: Color::srgb(0.2, 0.2, 0.2),
                ..default()
            },
            // The grid is depth-tested without writing depth: coplanar with the ground it
            // would flicker, so it floats 1 cm above.
            Transform::from_xyz(0.0, 0.01, 0.0),
        ));
    }

    spawn_props(&mut commands, &mut meshes, &mut materials);

    commands.insert_resource(SpawnPoint {
        position: Vec3::ZERO,
        facing: Vec3::NEG_Z,
        size: SPAWN_SIZE,
    });
    // Square centered on the origin: its corners lie at half the diagonal.
    commands.insert_resource(MapBounds {
        center: Vec3::ZERO,
        radius: GROUND_SIZE * 0.5 * std::f32::consts::SQRT_2,
    });
}

/// Wall of crates with two balls resting on top, all resettable.
fn spawn_props(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    // Shared handles: one mesh and one material per prop kind, whatever the count.
    let crate_mesh = meshes.add(Cuboid::from_length(CRATE));
    let crate_material = materials.add(Color::srgb(0.7, 0.45, 0.2));
    let (columns, rows) = WALL;
    for row in 0..rows {
        for column in 0..columns {
            let x = (column as f32 - (columns - 1) as f32 * 0.5) * CRATE;
            let y = (row as f32 + 0.5) * CRATE;
            spawn_prop(
                commands,
                "Crate",
                Vec3::new(x, y, -WALL_DISTANCE),
                Mesh3d(crate_mesh.clone()),
                MeshMaterial3d(crate_material.clone()),
                Collider::cuboid(CRATE, CRATE, CRATE),
            );
        }
    }

    let ball_mesh = meshes.add(Sphere::new(BALL_RADIUS));
    let ball_material = materials.add(Color::srgb(0.2, 0.4, 0.8));
    let top = rows as f32 * CRATE + BALL_RADIUS;
    for x in [-CRATE, CRATE] {
        spawn_prop(
            commands,
            "Ball",
            Vec3::new(x, top, -WALL_DISTANCE),
            Mesh3d(ball_mesh.clone()),
            MeshMaterial3d(ball_material.clone()),
            Collider::sphere(BALL_RADIUS),
        );
    }
}

fn spawn_prop(
    commands: &mut Commands,
    name: &'static str,
    position: Vec3,
    mesh: Mesh3d,
    material: MeshMaterial3d<StandardMaterial>,
    collider: Collider,
) {
    let transform = Transform::from_translation(position);
    commands.spawn((
        Name::new(name),
        DespawnOnExit(MapKind::Flat),
        mesh,
        material,
        transform,
        ResetTo(transform),
        RigidBody::Dynamic,
        collider,
    ));
}
