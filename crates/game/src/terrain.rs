//! Fixed-size procedural terrain: lakes, plains, hills and mountains from layered noise.
//!
//! The relief is a heightmap: one altitude per grid point, turned into a render mesh and
//! an Avian heightfield collider. Generation runs on a background thread, so tweaking a
//! setting never stalls the frame: the old terrain stays visible until the new one is ready.
//!
//! Settings live in the debug panel (`dev` builds), "Terrain" section. Any change
//! regenerates; "Random seed" picks a new seed.
//!
//! Active only while the map is [`MapKind::Terrain`]: entering spawns and generates, leaving
//! despawns and cancels any generation in flight.

mod contours;
mod generate;
mod spawn;
mod view;

use avian3d::prelude::*;
use bevy::ecs::schedule::SystemCondition;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{AsyncComputeTaskPool, Task};

use crate::maps::{MapBounds, MapKind, SpawnFootprint, SpawnPoint};
use crate::tunables::{Group, TunablesAppExt};
use generate::TerrainData;
pub use view::{ColorMode, ViewLegend};

pub struct TerrainPlugin;

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Generation>()
            .init_resource::<ViewLegend>()
            .register_tunable::<TerrainSettings>("Terrain")
            .register_tunable::<TerrainView>("Terrain view")
            .add_tunable_action("Terrain", "Random seed", randomize_seed)
            .expand_tunable_category("Terrain")
            .add_systems(OnEnter(MapKind::Terrain), spawn_entities)
            .add_systems(OnExit(MapKind::Terrain), cancel_generation)
            .add_systems(
                Update,
                (
                    request_generation.run_if(
                        resource_changed::<TerrainSettings>
                            .or_eager(resource_changed::<TerrainView>),
                    ),
                    finish_generation,
                )
                    .chain()
                    .run_if(in_state(MapKind::Terrain)),
            );
    }
}

/// Units are shown in the panel. `*_scale` is the typical feature width: larger = broader.
/// Coverages are exact fractions of the map (lakes: of the plains).
#[derive(Resource, Reflect, Clone)]
#[reflect(Resource)]
#[cfg_attr(feature = "dev", derive(bevy_inspector_egui::InspectorOptions))]
#[cfg_attr(
    feature = "dev",
    reflect(bevy_inspector_egui::prelude::InspectorOptions)
)]
pub struct TerrainSettings {
    #[reflect(@Group("Map"))]
    /// Same seed, same terrain. No unit: an identifier.
    pub seed: u32,
    /// Side length of the square map.
    #[cfg_attr(feature = "dev", inspector(min = 64.0, max = 2048.0, suffix = " m"))]
    pub size: f32,
    /// Vertices per side. Flat shading: ~6 render vertices per cell, so cost grows with
    /// the square: 301 = 540k vertices (2 m cells on 600 m).
    #[cfg_attr(feature = "dev", inspector(min = 33, max = 1025, suffix = " vertices"))]
    pub resolution: u32,
    /// Detail levels of the plains, hills and mountains noise.
    #[cfg_attr(feature = "dev", inspector(min = 1, max = 8, suffix = " octaves"))]
    pub octaves: u32,
    /// Altitude of the water surface. Every other altitude is relative to it.
    #[cfg_attr(feature = "dev", inspector(min = -50.0, max = 50.0, suffix = " m"))]
    pub water_level: f32,
    /// Width of biome zones (where plains, hills and mountains go).
    #[cfg_attr(feature = "dev", inspector(min = 50.0, max = 2000.0, suffix = " m"))]
    pub biome_scale: f32,

    #[reflect(@Group("Plains"))]
    /// Mean altitude of the plains above the water.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 50.0, suffix = " m"))]
    pub plains_height: f32,
    /// Height of the plains' gentle undulation.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 20.0, suffix = " m"))]
    pub plains_amplitude: f32,
    #[cfg_attr(feature = "dev", inspector(min = 10.0, max = 1000.0, suffix = " m"))]
    pub plains_scale: f32,

    #[reflect(@Group("Hills"))]
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 100.0, suffix = " %"))]
    pub hills_coverage: f32,
    /// Hill tops above the plains.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 100.0, suffix = " m"))]
    pub hills_height: f32,
    #[cfg_attr(feature = "dev", inspector(min = 10.0, max = 1000.0, suffix = " m"))]
    pub hills_scale: f32,

    #[reflect(@Group("Mountains"))]
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 100.0, suffix = " %"))]
    pub mountain_coverage: f32,
    /// Peak height above the hills.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 500.0, suffix = " m"))]
    pub mountain_height: f32,
    /// Share of the mountain zone, from its edge inward, over which peaks rise to full
    /// height. Low: cliffs at the zone edge. High: long foothills, peaks only at the core.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 1.0))]
    pub mountain_foothills: f32,
    /// 0: rounded massifs, 1: sharp crests.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 1.0))]
    pub mountain_sharpness: f32,
    /// Width of individual ridges.
    #[cfg_attr(feature = "dev", inspector(min = 10.0, max = 1000.0, suffix = " m"))]
    pub mountain_scale: f32,

    #[reflect(@Group("Lakes"))]
    /// Fraction of the plains under water.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 100.0, suffix = " %"))]
    pub lake_coverage: f32,
    /// Depth of the lake floor below the water surface.
    #[cfg_attr(feature = "dev", inspector(min = 1.0, max = 50.0, suffix = " m"))]
    pub lake_depth: f32,
    #[cfg_attr(feature = "dev", inspector(min = 10.0, max = 1000.0, suffix = " m"))]
    pub lake_scale: f32,
    /// Smaller lakes are removed (filled back to plains). 0: keep all.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 50000.0, suffix = " m²"))]
    pub lake_min_area: f32,

    #[reflect(@Group("Surface"))]
    /// Height of the fine undulation added everywhere (plains included).
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 5.0, suffix = " m"))]
    pub detail_amplitude: f32,
    #[cfg_attr(feature = "dev", inspector(min = 2.0, max = 100.0, suffix = " m"))]
    pub detail_scale: f32,
    /// Random horizontal shift of each vertex, as a fraction of a cell: hides the grid.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 0.4, suffix = " cell"))]
    pub grid_jitter: f32,
    /// Random brightness change per triangle, as a fraction (0.1 = ±10 %).
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 0.3))]
    pub color_variation: f32,

    #[reflect(@Group("Spawn"))]
    /// Radius of the flat plateau around the spawn (at least the spawn area's corners,
    /// see [`SpawnFootprint`]).
    #[cfg_attr(feature = "dev", inspector(min = 2.0, max = 50.0, suffix = " m"))]
    pub spawn_flat_radius: f32,
    /// Width of the fade from the plateau back to the natural terrain.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 100.0, suffix = " m"))]
    pub spawn_blend: f32,
    /// Steepest slope allowed around the plateau.
    #[cfg_attr(feature = "dev", inspector(min = 5.0, max = 60.0, suffix = "°"))]
    pub spawn_max_slope: f32,
    /// Largest height difference accepted on a candidate plateau before flattening.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 20.0, suffix = " m"))]
    pub spawn_max_relief: f32,
    /// No water closer than this to the plateau edge.
    #[cfg_attr(feature = "dev", inspector(min = 0.0, max = 100.0, suffix = " m"))]
    pub spawn_lake_distance: f32,
}

impl Default for TerrainSettings {
    fn default() -> Self {
        Self {
            seed: 1,
            size: 600.0,
            resolution: 301,
            octaves: 5,
            water_level: 0.0,
            biome_scale: 400.0,
            plains_height: 2.0,
            plains_amplitude: 1.0,
            plains_scale: 120.0,
            hills_coverage: 30.0,
            hills_height: 20.0,
            hills_scale: 90.0,
            mountain_coverage: 20.0,
            mountain_foothills: 1.0,
            mountain_sharpness: 0.3,
            mountain_height: 60.0,
            mountain_scale: 200.0,
            lake_coverage: 15.0,
            lake_depth: 3.0,
            lake_scale: 90.0,
            lake_min_area: 0.0,
            detail_amplitude: 0.4,
            detail_scale: 10.0,
            grid_jitter: 0.35,
            color_variation: 0.06,
            spawn_flat_radius: 10.0,
            spawn_blend: 20.0,
            spawn_max_slope: 25.0,
            spawn_max_relief: 3.0,
            spawn_lake_distance: 25.0,
        }
    }
}

/// How the terrain is drawn, for debugging. Changing any of it regenerates the terrain
/// (in the background, like a setting): the colors and lines are baked into meshes, so
/// drawing them costs nothing more than the default view.
#[derive(Resource, Reflect, Clone)]
#[reflect(Resource)]
#[cfg_attr(feature = "dev", derive(bevy_inspector_egui::InspectorOptions))]
#[cfg_attr(
    feature = "dev",
    reflect(bevy_inspector_egui::prelude::InspectorOptions)
)]
pub struct TerrainView {
    /// What the face colors show. See [`ColorMode`]; the legend window explains them.
    pub color_mode: ColorMode,
    /// `Slope` mode: steepest slope a vehicle can drive.
    #[cfg_attr(feature = "dev", inspector(min = 1.0, max = 80.0, suffix = "°"))]
    pub slope_limit: f32,
    /// Elevation lines, every `contour_interval`, from the water level.
    pub contours: bool,
    #[cfg_attr(feature = "dev", inspector(min = 0.5, max = 50.0, suffix = " m"))]
    pub contour_interval: f32,
}

impl Default for TerrainView {
    fn default() -> Self {
        Self {
            color_mode: ColorMode::Natural,
            slope_limit: 30.0,
            contours: false,
            contour_interval: 2.0,
        }
    }
}

#[derive(Component)]
struct Terrain;

#[derive(Component)]
struct Contours;

#[derive(Component)]
struct Water;

/// At most one generation in flight. Changes made meanwhile set `outdated`: a single new
/// run starts when the current one lands, instead of one per slider step.
#[derive(Resource, Default)]
struct Generation {
    task: Option<Task<TerrainData>>,
    outdated: bool,
}

fn spawn_entities(
    mut settings: ResMut<TerrainSettings>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Triggers `request_generation` this frame. At startup it is already flagged (just
    // inserted): still a single generation.
    settings.set_changed();

    // Mesh and collider are added when the first generation completes.
    commands.spawn((
        Name::new("Terrain"),
        Terrain,
        DespawnOnExit(MapKind::Terrain),
        RigidBody::Static,
        // White: the vertex colors are the final colors.
        MeshMaterial3d(materials.add(StandardMaterial {
            perceptual_roughness: 0.95,
            ..default()
        })),
    ));

    // Elevation lines: mesh added when a generation lands with `TerrainView::contours` on.
    commands.spawn((
        Name::new("Contours"),
        Contours,
        DespawnOnExit(MapKind::Terrain),
        // Colors come from the vertices; unlit and no shadow: lines, not a surface.
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            ..default()
        })),
        NotShadowCaster,
        Visibility::Hidden,
    ));

    // Unit plane, scaled to the map size. Visual only: no collider.
    commands.spawn((
        Name::new("Water"),
        Water,
        DespawnOnExit(MapKind::Terrain),
        Mesh3d(meshes.add(Plane3d::default().mesh().size(1.0, 1.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(0.12, 0.32, 0.48, 0.8),
            alpha_mode: AlphaMode::Blend,
            // Matte enough to avoid a blinding sun highlight.
            perceptual_roughness: 0.6,
            ..default()
        })),
        Visibility::Hidden,
    ));
}

fn request_generation(
    settings: Res<TerrainSettings>,
    view: Res<TerrainView>,
    footprint: Res<SpawnFootprint>,
    mut generation: ResMut<Generation>,
) {
    if generation.task.is_some() {
        generation.outdated = true;
    } else {
        generation.task = Some(spawn_task(&settings, &view, footprint.0));
    }
}

/// Dropping a task cancels it: no result lands on another map.
fn cancel_generation(mut generation: ResMut<Generation>, mut legend: ResMut<ViewLegend>) {
    *generation = Generation::default();
    *legend = ViewLegend::default();
}

fn spawn_task(
    settings: &TerrainSettings,
    view: &TerrainView,
    footprint: Vec2,
) -> Task<TerrainData> {
    let (settings, view) = (settings.clone(), view.clone());
    AsyncComputeTaskPool::get()
        .spawn(async move { generate::generate(&settings, &view, footprint) })
}

fn finish_generation(
    settings: Res<TerrainSettings>,
    view: Res<TerrainView>,
    footprint: Res<SpawnFootprint>,
    mut generation: ResMut<Generation>,
    terrain: Single<(Entity, &MeshMaterial3d<StandardMaterial>), With<Terrain>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    contours: Single<Entity, With<Contours>>,
    water: Single<(&mut Transform, &mut Visibility), With<Water>>,
    spawn_point: Option<ResMut<SpawnPoint>>,
    bounds: Option<ResMut<MapBounds>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    let Some(task) = &mut generation.task else {
        return;
    };
    // Non-blocking poll: `None` while the background thread is still working.
    let Some(data) = check_ready(task) else {
        return;
    };
    generation.task = generation
        .outdated
        .then(|| spawn_task(&settings, &view, footprint.0));
    generation.outdated = false;

    let (terrain, material) = *terrain;

    // Replacing `Mesh3d` drops the old handle: Bevy frees the previous mesh asset.
    commands
        .entity(terrain)
        .insert((Mesh3d(meshes.add(data.mesh)), data.collider));
    commands.insert_resource(data.legend);
    if let Some(mut material) = materials.get_mut(&material.0) {
        // Only written on a real change: a write re-prepares the material.
        if material.unlit != data.unlit {
            material.unlit = data.unlit;
        }
    }
    match data.contours {
        Some(mesh) => {
            commands
                .entity(*contours)
                .insert((Mesh3d(meshes.add(mesh)), Visibility::Inherited));
        }
        // Dropping the handle frees the old lines.
        None => {
            commands
                .entity(*contours)
                .remove::<Mesh3d>()
                .insert(Visibility::Hidden);
        }
    }

    let (mut transform, mut visibility) = water.into_inner();
    *transform = Transform::from_xyz(0.0, data.water_level, 0.0)
        .with_scale(Vec3::new(data.size, 1.0, data.size));
    *visibility = Visibility::Inherited;

    let spawn = SpawnPoint {
        position: data.spawn.position,
        facing: data.spawn.facing,
        size: data.spawn_size,
    };
    // Mutated in place when present: "added" means a new map, "changed" a moved spawn. A
    // regeneration that does not move it (colors, contours) changes nothing.
    match spawn_point {
        Some(mut current) => {
            current.set_if_neq(spawn);
        }
        None => commands.insert_resource(spawn),
    }
    // Square map centered on the origin: its corners lie at half the diagonal.
    let new_bounds = MapBounds {
        center: Vec3::new(0.0, data.water_level, 0.0),
        radius: data.size * 0.5 * std::f32::consts::SQRT_2,
    };
    match bounds {
        Some(mut current) => {
            current.set_if_neq(new_bounds);
        }
        None => commands.insert_resource(new_bounds),
    }
}

fn randomize_seed(world: &mut World) {
    use std::hash::{BuildHasher, RandomState};
    // Std's per-process random keys: a random value without a `rand` dependency.
    world.resource_mut::<TerrainSettings>().seed = RandomState::new().hash_one(0u8) as u32;
}
