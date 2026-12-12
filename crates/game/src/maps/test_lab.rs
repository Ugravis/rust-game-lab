//! Test lab map: a 1500 m flat square holding vehicle test stations, sized for the test
//! pickup (0.39 m wheel radius, 1.68 m track, 3.2 m wheelbase).
//!
//! Spawn at the origin, facing -Z:
//! - ahead, parallel lanes, each harder as it goes, gradients last on the right: steps &
//!   bumps, whoops & washboard, cross axle, ditches, branches & logs, rocks, props, jumps,
//!   hill climb, side slope. Each lane has its own obstacle color, its name painted before
//!   its start line, borders and a tick every 10 m (longer every 50 m). Each difficulty
//!   level starts at a bar across the lane, its value painted on the left;
//! - behind: a long straight and a skid pad (paint only).
//!
//! The ground and the obstacles carry the metric grid of [`super::grid`].
//!
//! Cost: no system runs after the build. About 1000 static bodies sharing about 100
//! meshes, one material per surface and station, paint merged per station, about 130
//! dynamic props (asleep once settled).

mod articulation;
mod gradients;
mod handling;
mod obstacles;
mod props;
mod suspension;

use avian3d::prelude::*;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;

use super::course::{Align, CourseBuilder, Paint, matte};
use super::grid::{GridMaterial, grid_material};
use super::{MapBounds, MapKind, SpawnFootprint, SpawnPoint};

/// Side of the ground, in meters.
const GROUND_SIZE: f32 = 1500.0;
/// Thickness of the ground collider, below the surface.
const GROUND_THICKNESS: f32 = 1.0;

/// Builds a lane's obstacles in its station frame, returns the lane length used.
type Lane = fn(&mut CourseBuilder) -> f32;

/// Lanes, left to right: name, obstacle color (sRGB, muted), builder.
const LANES: [(&str, [f32; 3], Lane); 10] = [
    (
        "STEPS & BUMPS",
        [0.8, 0.76, 0.48],
        suspension::steps_and_bumps,
    ),
    ("WHOOPS & WASHBOARD", [0.76, 0.76, 0.74], suspension::whoops),
    ("CROSS AXLE", [0.78, 0.6, 0.4], articulation::cross_axle),
    ("DITCHES", [0.66, 0.59, 0.47], articulation::ditches),
    (
        "BRANCHES & LOGS",
        [0.66, 0.59, 0.47],
        obstacles::branches_and_logs,
    ),
    ("ROCKS", [0.66, 0.59, 0.47], obstacles::rocks),
    ("PROPS", [0.74, 0.73, 0.7], props::props),
    ("JUMPS", [0.78, 0.6, 0.4], suspension::jumps),
    ("HILL CLIMB", [0.78, 0.78, 0.76], gradients::hill_climb),
    ("SIDE SLOPE", [0.47, 0.58, 0.72], gradients::side_slope),
];
/// Distance between lane centers.
const LANE_PITCH: f32 = 22.0;
/// Distance from the spawn to the lanes' start line.
const LANES_START: f32 = 30.0;
/// Painted borders, from the lane center.
const LANE_HALF_WIDTH: f32 = 5.0;
/// Width of the obstacles spanning a lane, inside its borders.
const OBSTACLE_WIDTH: f32 = 8.0;
/// Free run at the start of a lane, before its first obstacle.
const LANE_RUN_UP: f32 = 10.0;
/// Width of painted lines.
const LINE: f32 = 0.12;
/// Text cap heights, the same everywhere: station names, then marks (level values,
/// distances, radii...).
const NAME_HEIGHT: f32 = 1.0;
const LABEL_HEIGHT: f32 = 0.6;

/// Test pickup track: obstacles under one wheel line are centered on its half.
const TRACK: f32 = 1.68;
/// Test pickup wheelbase: obstacles meant to load diagonal wheels together are this far apart.
const WHEELBASE: f32 = 3.2;

pub struct TestLabMapPlugin;

impl Plugin for TestLabMapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(MapKind::TestLab), spawn);
    }
}

fn spawn(
    footprint: Res<SpawnFootprint>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut grid_materials: ResMut<Assets<GridMaterial>>,
) {
    let root = commands
        .spawn((
            Name::new("Test lab"),
            DespawnOnExit(MapKind::TestLab),
            Transform::IDENTITY,
            Visibility::default(),
        ))
        .id();
    spawn_ground(&mut commands, &mut meshes, &mut grid_materials, root);

    let longest = {
        let mut course = CourseBuilder::new(
            &mut commands,
            &mut meshes,
            &mut materials,
            &mut grid_materials,
            root,
        );
        let longest = spawn_lanes(&mut course);
        handling::spawn(&mut course);
        if course.skipped() > 0 {
            warn!(
                "test lab: {} degenerate obstacles skipped",
                course.skipped()
            );
        }
        longest
    };

    commands.insert_resource(SpawnPoint {
        position: Vec3::ZERO,
        facing: Vec3::NEG_Z,
        size: footprint.0,
    });
    // Box around the stations (the straight's far ends excluded): what the overview frames.
    let far = LANES_START + longest;
    let near = handling::NEAR_EXTENT;
    let half_width = (LANES.len() - 1) as f32 * 0.5 * LANE_PITCH + LANE_HALF_WIDTH;
    commands.insert_resource(MapBounds {
        center: Vec3::new(0.0, 0.0, (near - far) * 0.5),
        radius: Vec2::new(half_width, (near + far) * 0.5).length(),
    });
}

/// One quad and one box collider, with the metric grid.
fn spawn_ground(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    grid_materials: &mut Assets<GridMaterial>,
    root: Entity,
) {
    let half = GROUND_SIZE * 0.5;
    // Counterclockwise seen from above.
    let positions = vec![
        [-half, 0.0, -half],
        [-half, 0.0, half],
        [half, 0.0, half],
        [-half, 0.0, -half],
        [half, 0.0, half],
        [half, 0.0, -half],
    ];
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 6]);
    commands.spawn((
        Name::new("Ground"),
        ChildOf(root),
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(grid_materials.add(grid_material(matte(Color::srgb(0.53, 0.55, 0.58))))),
        Transform::IDENTITY,
        RigidBody::Static,
        // Same extent as the visible ground: bodies fall off its edge, not in mid-air.
        children![(
            Collider::cuboid(GROUND_SIZE, GROUND_THICKNESS, GROUND_SIZE),
            Transform::from_xyz(0.0, -GROUND_THICKNESS * 0.5, 0.0),
        )],
    ));
}

/// Every lane, side by side, centered on the spawn. Returns the longest lane length.
fn spawn_lanes(course: &mut CourseBuilder) -> f32 {
    let mut longest: f32 = 0.0;
    for (index, (name, [r, g, b], build)) in LANES.into_iter().enumerate() {
        let x = (index as f32 - (LANES.len() - 1) as f32 * 0.5) * LANE_PITCH;
        // A default transform looks towards -Z: the lane faces like the spawn.
        let transform = Transform::from_xyz(x, 0.0, -LANES_START);
        let length = course.station(name, transform, Color::srgb(r, g, b), |c| {
            let length = build(c) + LANE_RUN_UP;
            paint_lane(c, name, length);
            length
        });
        longest = longest.max(length);
    }
    longest
}

/// Name, borders, start line and distance ticks.
fn paint_lane(c: &mut CourseBuilder, name: &str, length: f32) {
    c.paint_text(
        Paint::White,
        name,
        0.0,
        -1.5 - NAME_HEIGHT,
        NAME_HEIGHT,
        Align::Center,
    );
    for side in [-1.0, 1.0] {
        c.paint_rect(
            Paint::White,
            side * LANE_HALF_WIDTH,
            length * 0.5,
            LINE,
            length,
        );
    }
    c.paint_rect(Paint::Yellow, 0.0, 0.0, 2.0 * LANE_HALF_WIDTH, 0.4);
    for tick in 1..=(length / 10.0) as u32 {
        let tick_length = if tick % 5 == 0 { 1.0 } else { 0.5 };
        for side in [-1.0, 1.0] {
            let x = side * (LANE_HALF_WIDTH - tick_length * 0.5);
            c.paint_rect(Paint::White, x, tick as f32 * 10.0, tick_length, LINE);
        }
    }
}

/// Start of a difficulty level: a bar across the lane at `d`, `label` (its value) on the
/// left of the lane.
fn level(c: &mut CourseBuilder, d: f32, label: &str) {
    c.paint_rect(Paint::White, 0.0, d, 2.0 * LANE_HALF_WIDTH, 0.25);
    let x = -LANE_HALF_WIDTH - 0.6;
    c.paint_text(
        Paint::Yellow,
        label,
        x,
        d - LABEL_HEIGHT * 0.5,
        LABEL_HEIGHT,
        Align::Right,
    );
}

/// Length in centimeters, as painted: "25 cm".
fn cm(meters: f32) -> String {
    format!("{} cm", (meters * 100.0).round())
}

/// Angle as painted: "15° · 27%".
fn grade(degrees: f32) -> String {
    format!(
        "{degrees}° · {}%",
        (degrees.to_radians().tan() * 100.0).round()
    )
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    /// Upper bound on the bodies the course may hold: the cost budget of the map.
    const BODY_BUDGET: usize = 1500;

    #[test]
    fn builds_every_obstacle_within_budget() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<GridMaterial>();
        let (skipped, longest) = app
            .world_mut()
            .run_system_once(
                |mut commands: Commands,
                 mut meshes: ResMut<Assets<Mesh>>,
                 mut materials: ResMut<Assets<StandardMaterial>>,
                 mut grid_materials: ResMut<Assets<GridMaterial>>| {
                    let root = commands.spawn_empty().id();
                    let mut course = CourseBuilder::new(
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        &mut grid_materials,
                        root,
                    );
                    let longest = spawn_lanes(&mut course);
                    handling::spawn(&mut course);
                    (course.skipped(), longest)
                },
            )
            .expect("course system runs");
        assert_eq!(skipped, 0, "degenerate obstacles");

        let world = app.world_mut();
        let bodies = world.query::<&RigidBody>().iter(world).count();
        let meshes = world.resource::<Assets<Mesh>>().len();
        assert!(
            bodies <= BODY_BUDGET,
            "{bodies} bodies, budget {BODY_BUDGET}"
        );
        println!("test lab: {bodies} bodies, {meshes} meshes, longest lane {longest:.0} m");
    }
}
