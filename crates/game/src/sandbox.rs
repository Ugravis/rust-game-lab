//! Temporary scene setup: camera, a scale mannequin and the spawn square.
//! The ground is the current map (see [`crate::maps`]).
//! Replaced by real world crates as they are built.

use bevy::prelude::*;

use crate::camera::{ActiveCameraMode, CameraMode, FreeCamera, OrbitCamera};
use crate::maps::{MapBounds, SpawnPoint};
use crate::reset::ResetWorld;

pub struct SandboxPlugin;

impl Plugin for SandboxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(
            Update,
            (
                // New map or reset only: a regeneration must not teleport the player.
                place_camera.run_if(
                    resource_exists::<SpawnPoint>
                        .and_then(resource_added::<SpawnPoint>.or_eager(on_message::<ResetWorld>)),
                ),
                place_props.run_if(resource_exists_and_changed::<SpawnPoint>),
                hide_props.run_if(resource_removed::<SpawnPoint>),
            ),
        );
    }
}

/// Eye height of a standing adult, in meters.
const EYE_HEIGHT: f32 = 1.7;
/// Mannequin distance in front of the spawn, in meters: inside the square, in view.
const MANNEQUIN_DISTANCE: f32 = 3.0;
/// Width of the spawn square's outline, in meters.
const OUTLINE_WIDTH: f32 = 0.15;
/// Lift above the ground: avoids z-fighting with the (flat) spawn plateau.
const OUTLINE_LIFT: f32 = 0.03;
/// Opacity of the spawn square's outline: 0 invisible, 1 opaque white.
const OUTLINE_OPACITY: f32 = 0.75;
#[derive(Component)]
struct Mannequin;

#[derive(Component)]
struct SpawnOutline;

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Overview until the terrain lands, then moved onto the spawn (`place_camera`).
    commands.spawn((
        Name::new("Camera"),
        Camera3d::default(),
        // The default far plane (1 km) would cull parts of the map from the overview.
        // Culling only: the depth range is infinite (reverse-Z), no precision lost.
        Projection::Perspective(PerspectiveProjection {
            far: 5000.0,
            ..default()
        }),
        FreeCamera::default(),
        OrbitCamera::default(),
        Transform::from_xyz(0.0, 200.0, 600.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    spawn_mannequin(&mut commands, &mut meshes, &mut materials);

    commands.spawn((
        Name::new("Spawn outline"),
        SpawnOutline,
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 1.0, 1.0, OUTLINE_OPACITY),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        })),
        Transform::default(),
        Visibility::Hidden,
    ));
}

/// Blocky 1.80 m figure, feet at the origin: legs, torso, arms, neck, round head.
fn spawn_mannequin(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let skin = materials.add(Color::srgb(0.55, 0.15, 0.1));
    let leg = meshes.add(Cuboid::new(0.16, 0.85, 0.18));
    let arm = meshes.add(Cuboid::new(0.1, 0.6, 0.14));
    // (mesh, center), in meters. Head top at 1.80.
    let parts = [
        (leg.clone(), Vec3::new(-0.095, 0.425, 0.0)),
        (leg, Vec3::new(0.095, 0.425, 0.0)),
        (
            meshes.add(Cuboid::new(0.42, 0.62, 0.22)),
            Vec3::new(0.0, 1.16, 0.0),
        ),
        (arm.clone(), Vec3::new(-0.27, 1.15, 0.0)),
        (arm, Vec3::new(0.27, 1.15, 0.0)),
        (
            meshes.add(Cuboid::new(0.1, 0.08, 0.1)),
            Vec3::new(0.0, 1.51, 0.0),
        ),
        (meshes.add(Sphere::new(0.13)), Vec3::new(0.0, 1.67, 0.0)),
    ];
    commands
        .spawn((
            Name::new("Mannequin"),
            Mannequin,
            Transform::default(),
            Visibility::Hidden,
        ))
        .with_children(|root| {
            for (mesh, center) in parts {
                root.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(skin.clone()),
                    Transform::from_translation(center),
                ));
            }
        });
}

/// Free view at eye height on the spawn. In orbit mode it is parked for later, and the
/// overview frames the map.
fn place_camera(
    spawn: Res<SpawnPoint>,
    bounds: Option<Res<MapBounds>>,
    mode: Res<ActiveCameraMode>,
    camera: Single<(&mut Transform, &mut FreeCamera, &mut OrbitCamera)>,
) {
    let (mut transform, mut free, mut orbit) = camera.into_inner();
    let eye = spawn.position + Vec3::Y * EYE_HEIGHT;
    let view = Transform::from_translation(eye).looking_to(spawn.facing, Vec3::Y);
    match mode.0 {
        CameraMode::Free => {
            *transform = view;
            free.resync();
        }
        CameraMode::Orbit => {
            free.parked = Some(view);
            match bounds {
                Some(bounds) => orbit.frame(bounds.center, bounds.radius),
                None => orbit.orbit_around(spawn.position),
            }
        }
    }
    free.speed = FreeCamera::default().speed;
}

/// Every generation: the spawn may move.
fn place_props(
    spawn: Res<SpawnPoint>,
    mannequin: Single<(&mut Transform, &mut Visibility), (With<Mannequin>, Without<SpawnOutline>)>,
    outline: Single<(Entity, &mut Transform, &mut Visibility), With<SpawnOutline>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    let (mut transform, mut visibility) = mannequin.into_inner();
    // Facing the player.
    *transform = Transform::from_translation(spawn.position + spawn.facing * MANNEQUIN_DISTANCE)
        .looking_to(-spawn.facing, Vec3::Y);
    *visibility = Visibility::Inherited;

    let (entity, mut transform, mut visibility) = outline.into_inner();
    *transform = Transform::from_translation(spawn.position + Vec3::Y * OUTLINE_LIFT);
    *visibility = Visibility::Inherited;
    // 8 vertices: rebuilt rather than scaled, so the line width stays constant.
    commands.entity(entity).insert(Mesh3d(
        meshes.add(square_outline(spawn.size, OUTLINE_WIDTH)),
    ));
}

/// Between maps: no prop floats over the next map while its ground is generated.
fn hide_props(mut props: Query<&mut Visibility, Or<(With<Mannequin>, With<SpawnOutline>)>>) {
    for mut visibility in &mut props {
        *visibility = Visibility::Hidden;
    }
}

/// Flat square frame on the XZ plane, centered on the origin, facing up.
fn square_outline(side: f32, width: f32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let (outer, inner) = (side * 0.5, side * 0.5 - width);
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    // Outer ring (0..4), then inner ring (4..8), same corner order.
    let positions: Vec<[f32; 3]> = corners
        .iter()
        .map(|(x, z)| [x * outer, 0.0, z * outer])
        .chain(corners.iter().map(|(x, z)| [x * inner, 0.0, z * inner]))
        .collect();
    // One quad per side, counter-clockwise seen from above.
    let mut indices = Vec::with_capacity(24);
    for k in 0..4u16 {
        let (a, b) = (k, (k + 1) % 4);
        let (c, d) = (b + 4, a + 4);
        indices.extend_from_slice(&[a, d, b, b, d, c]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 8])
    .with_inserted_indices(Indices::U16(indices))
}
