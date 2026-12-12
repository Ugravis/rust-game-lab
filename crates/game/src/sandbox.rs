//! Temporary scene setup: camera, the test vehicles, each in its bay (white outline), and
//! a scale mannequin between them. The spawn area (white outline) is sized to hold them,
//! with a margin ([`SpawnFootprint`]), and faces the same way.
//! The ground is the current map (see [`crate::maps`]).
//! Replaced by real world crates as they are built.

use bevy::prelude::*;
use vehicle::{
    ActiveVehicle, DriverSettings, PhysicsScales, RebuildVehicle, SimulationSettings, Vehicle,
    VehicleDefinition,
};

use crate::camera::{ActiveCameraMode, CameraMode, FreeCamera, OrbitCamera, PlayerCamera};
use crate::maps::{MapBounds, SpawnFootprint, SpawnPoint};
use crate::reset::ResetWorld;
use crate::tunables::TunablesAppExt;

pub struct SandboxPlugin;

impl Plugin for SandboxPlugin {
    fn build(&self, app: &mut App) {
        app.register_tunable::<DriverSettings>("Vehicles: driver")
            .register_tunable::<PhysicsScales>("Vehicles: physics")
            .register_tunable::<SimulationSettings>("Vehicles: simulation")
            .insert_resource(SpawnFootprint(spawn_footprint()))
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (
                    // New map or reset only: a regeneration must not teleport the player.
                    place_camera.run_if(
                        resource_exists::<SpawnPoint>.and_then(
                            resource_added::<SpawnPoint>.or_eager(on_message::<ResetWorld>),
                        ),
                    ),
                    place_props.run_if(resource_exists_and_changed::<SpawnPoint>),
                    (hide_props, despawn_vehicles).run_if(resource_removed::<SpawnPoint>),
                    rebuild_vehicles.run_if(on_message::<ResetWorld>),
                ),
            );
    }
}

/// Eye height of a standing adult, in meters.
const EYE_HEIGHT: f32 = 1.7;
/// Free view distance behind the spawn area, in meters: the whole area in view.
const VIEW_DISTANCE: f32 = 4.0;
/// Test vehicles, left to right on the spawn (also the Tab order).
const TEST_VEHICLES: [&str; 5] = [
    "vehicles/pickup_independent.vehicle.ron",
    "vehicles/pickup_independent_leaf.vehicle.ron",
    "vehicles/pickup_rigid.vehicle.ron",
    "vehicles/pickup_rigid_leaf.vehicle.ron",
    "vehicles/pickup_leaf.vehicle.ron",
];
/// Vehicle driven when a map starts: the rigid axles pickup.
const DEFAULT_VEHICLE: usize = 2;
/// Bay outline (width across, length along the spawn's facing), in meters. A test pickup
/// is about 2 × 5.5 m.
const BAY_SIZE: Vec2 = Vec2::new(3.2, 6.6);
/// Gap between two bays, in meters: room for the mannequin.
const BAY_GAP: f32 = 1.2;
/// Free ground around the bays, inside the spawn outline, in meters.
const SPAWN_MARGIN: f32 = 1.5;
/// Mannequin distance from the bays' front line, in meters (between two bays).
const MANNEQUIN_SETBACK: f32 = 0.6;
/// Width of the outlines, in meters.
const OUTLINE_WIDTH: f32 = 0.15;
/// Lift above the ground: avoids z-fighting with the (flat) spawn plateau.
const OUTLINE_LIFT: f32 = 0.03;
/// Opacity of the outlines: 0 invisible, 1 opaque white.
const OUTLINE_OPACITY: f32 = 0.75;
#[derive(Component)]
struct Mannequin;

#[derive(Component)]
struct SpawnOutline;

#[derive(Component)]
struct BayOutline;

/// A test vehicle and the index of its bay.
#[derive(Component)]
struct TestVehicle(usize);

/// Test vehicle definitions, loaded at startup.
#[derive(Resource)]
struct TestVehicles(Vec<Handle<VehicleDefinition>>);

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
) {
    commands.insert_resource(TestVehicles(
        TEST_VEHICLES
            .iter()
            .map(|path| assets.load(*path))
            .collect(),
    ));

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
        PlayerCamera::default(),
        Transform::from_xyz(0.0, 200.0, 600.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    spawn_mannequin(&mut commands, &mut meshes, &mut materials);

    let outline = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, OUTLINE_OPACITY),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands.spawn((
        Name::new("Spawn outline"),
        SpawnOutline,
        MeshMaterial3d(outline.clone()),
        Transform::default(),
        Visibility::Hidden,
    ));
    let bay = meshes.add(rectangle_outline(BAY_SIZE, OUTLINE_WIDTH));
    for index in 0..TEST_VEHICLES.len() {
        commands.spawn((
            Name::new(format!("Bay {}", index + 1)),
            BayOutline,
            Mesh3d(bay.clone()),
            MeshMaterial3d(outline.clone()),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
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

/// Free view at eye height behind the spawn area, facing it. In orbit mode it is parked for later, and the
/// overview frames the map.
fn place_camera(
    spawn: Res<SpawnPoint>,
    bounds: Option<Res<MapBounds>>,
    mode: Res<ActiveCameraMode>,
    camera: Single<(&mut Transform, &mut FreeCamera, &mut OrbitCamera)>,
) {
    let (mut transform, mut free, mut orbit) = camera.into_inner();
    let back = spawn.size.y * 0.5 + VIEW_DISTANCE;
    let eye = spawn.position - spawn.facing * back + Vec3::Y * EYE_HEIGHT;
    let view = Transform::from_translation(eye).looking_to(spawn.facing, Vec3::Y);
    match mode.0 {
        CameraMode::Free => {
            *transform = view;
            free.resync();
        }
        // The player camera follows the vehicle: only the free view is set.
        CameraMode::Player => free.parked = Some(view),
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

/// Width of the row of bays, in meters.
fn bays_width() -> f32 {
    let count = TEST_VEHICLES.len() as f32;
    count * BAY_SIZE.x + (count - 1.0) * BAY_GAP
}

/// What the spawn must hold: the bays, plus the margin.
fn spawn_footprint() -> Vec2 {
    Vec2::new(bays_width(), BAY_SIZE.y) + 2.0 * SPAWN_MARGIN
}

/// Ground pose of bay `index`: side by side across the spawn, facing like it.
fn bay_pose(spawn: &SpawnPoint, index: usize) -> Transform {
    let offset = -0.5 * bays_width() + (index as f32 + 0.5) * BAY_SIZE.x + index as f32 * BAY_GAP;
    Transform::from_translation(spawn.position + spawn.right() * offset)
        .looking_to(spawn.facing, Vec3::Y)
}

/// Every generation: the spawn may move. New map: vehicles spawned in their bays;
/// regeneration: rebuilt there.
fn place_props(
    spawn: Res<SpawnPoint>,
    definitions: Res<TestVehicles>,
    mannequin: Single<
        (&mut Transform, &mut Visibility),
        (With<Mannequin>, Without<SpawnOutline>, Without<BayOutline>),
    >,
    outline: Single<
        (Entity, &mut Transform, &mut Visibility),
        (With<SpawnOutline>, Without<BayOutline>),
    >,
    mut bays: Query<(&mut Transform, &mut Visibility), With<BayOutline>>,
    mut vehicles: Query<(Entity, &TestVehicle, &mut Vehicle)>,
    mut active: ResMut<ActiveVehicle>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    let (mut transform, mut visibility) = mannequin.into_inner();
    // Between the first two bays, near their front line, facing the player.
    let ahead = BAY_SIZE.y * 0.5 - MANNEQUIN_SETBACK;
    let between = -0.5 * bays_width() + BAY_SIZE.x + BAY_GAP * 0.5;
    *transform = Transform::from_translation(
        spawn.position + spawn.facing * ahead + spawn.right() * between,
    )
    .looking_to(-spawn.facing, Vec3::Y);
    *visibility = Visibility::Inherited;

    for (index, (mut transform, mut visibility)) in bays.iter_mut().enumerate() {
        *transform = bay_pose(&spawn, index) * Transform::from_xyz(0.0, OUTLINE_LIFT, 0.0);
        *visibility = Visibility::Inherited;
    }
    if vehicles.is_empty() {
        for (index, definition) in definitions.0.iter().enumerate() {
            let entity = commands
                .spawn((
                    TestVehicle(index),
                    Vehicle {
                        definition: definition.clone(),
                        home: bay_pose(&spawn, index),
                    },
                ))
                .id();
            if index == DEFAULT_VEHICLE {
                active.0 = Some(entity);
            }
        }
    } else {
        for (entity, test, mut vehicle) in &mut vehicles {
            vehicle.home = bay_pose(&spawn, test.0);
            commands.entity(entity).insert(RebuildVehicle::default());
        }
    }

    let (entity, mut transform, mut visibility) = outline.into_inner();
    *transform = Transform::from_translation(spawn.position + Vec3::Y * OUTLINE_LIFT)
        .looking_to(spawn.facing, Vec3::Y);
    *visibility = Visibility::Inherited;
    // 8 vertices: rebuilt rather than scaled, so the line width stays constant.
    commands.entity(entity).insert(Mesh3d(
        meshes.add(rectangle_outline(spawn.size, OUTLINE_WIDTH)),
    ));
}

/// Between maps: no prop floats over the next map while its ground is generated.
fn hide_props(
    mut props: Query<&mut Visibility, Or<(With<Mannequin>, With<SpawnOutline>, With<BayOutline>)>>,
) {
    for mut visibility in &mut props {
        *visibility = Visibility::Hidden;
    }
}

/// Between maps: vehicles would fall through while the next ground is generated.
fn despawn_vehicles(mut commands: Commands, vehicles: Query<Entity, With<TestVehicle>>) {
    for entity in &vehicles {
        commands.entity(entity).despawn();
    }
}

/// World reset: back in their bays, at rest, the default one driven.
fn rebuild_vehicles(
    mut commands: Commands,
    mut active: ResMut<ActiveVehicle>,
    vehicles: Query<(Entity, &TestVehicle)>,
) {
    for (entity, test) in &vehicles {
        commands.entity(entity).insert(RebuildVehicle::default());
        if test.0 == DEFAULT_VEHICLE {
            active.set_if_neq(ActiveVehicle(Some(entity)));
        }
    }
}

/// Flat rectangular frame on the XZ plane (`size`: x, z), centered on the origin, facing
/// up. Oriented with `looking_to`, z runs along the facing. The line width stays constant whatever the size.
fn rectangle_outline(size: Vec2, width: f32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let (outer, inner) = (size * 0.5, size * 0.5 - width);
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    // Outer ring (0..4), then inner ring (4..8), same corner order.
    let positions: Vec<[f32; 3]> = corners
        .iter()
        .map(|(x, z)| [x * outer.x, 0.0, z * outer.y])
        .chain(corners.iter().map(|(x, z)| [x * inner.x, 0.0, z * inner.y]))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn spawn(facing: Vec3) -> SpawnPoint {
        SpawnPoint {
            position: Vec3::new(10.0, 2.0, -4.0),
            facing,
            size: spawn_footprint(),
        }
    }

    #[test]
    fn bays_face_like_the_spawn_and_fit_inside_it() {
        for facing in [Vec3::NEG_Z, Vec3::new(1.0, 0.0, 1.0).normalize()] {
            let spawn = spawn(facing);
            let half = 0.5 * spawn.size - SPAWN_MARGIN + 1e-4;
            for index in 0..TEST_VEHICLES.len() {
                let bay = bay_pose(&spawn, index);
                assert!(
                    bay.forward().dot(facing) > 0.9999,
                    "bay {index} not aligned"
                );
                let local = bay.translation - spawn.position;
                let across = local.dot(spawn.right()).abs() + 0.5 * BAY_SIZE.x;
                let along = local.dot(facing).abs() + 0.5 * BAY_SIZE.y;
                assert!(
                    across <= half.x && along <= half.y,
                    "bay {index} out of the spawn"
                );
            }
        }
    }

    #[test]
    fn bays_keep_their_gap() {
        let spawn = spawn(Vec3::NEG_Z);
        let first = bay_pose(&spawn, 0).translation;
        let second = bay_pose(&spawn, 1).translation;
        assert!((first.distance(second) - (BAY_SIZE.x + BAY_GAP)).abs() < 1e-4);
    }
}
