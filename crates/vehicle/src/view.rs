//! Display: a see-through shell with white edges over the visible mechanics (wheels with
//! a line to see them turn, coil and leaf springs, rigid axle beams) and the vehicle's
//! center of gravity. Read-only: follows the simulation. Tires take the HUD's load colors.
//!
//! Parts are children of the chassis, posed in its frame: they inherit its interpolated
//! transform. Cost per vehicle: one draw per body box (transparent), one for the edges,
//! two per wheel, one per coil spring, two per leaf spring, one per beam, one for the
//! center of gravity. Meshes and
//! materials are shared.

use std::f32::consts::{FRAC_PI_2, TAU};

use ::dynamics::{RunningGear, SpringKind, SuspensionSpec};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::VehicleSystems;
use crate::build::VehicleBody;
use crate::definition::{BoxDef, VehicleDefinition};
use crate::sim::VehicleSimulation;
use crate::telemetry::VehicleTelemetry;

/// Height of the spring tops above the wheel centers at full bump, m.
const SPRING_TOP: f32 = 0.3;
/// Independent suspensions: springs sit this far inboard of the wheel centers, m.
const SPRING_INBOARD: f32 = 0.2;
/// Coil springs: coil radius, wire radius and length of the mesh (m), turns, resolution.
/// Only the length is scaled when posed, so the wire stays round near that length.
const SPRING_RADIUS: f32 = 0.07;
const SPRING_WIRE: f32 = 0.011;
const SPRING_LENGTH: f32 = 0.35;
const SPRING_TURNS: f32 = 5.0;
const SPRING_SEGMENTS_PER_TURN: usize = 16;
const SPRING_WIRE_SIDES: usize = 6;
const BEAM_RADIUS: f32 = 0.06;
/// Leaf springs: half length eye to eye, width and thickness of the pack (m); seat height
/// above the beam's axis; the eyes sit at the wheel centers' height at rest, so the pack
/// arches up at rest and flattens under load.
const LEAF_HALF_LENGTH: f32 = 0.7;
const LEAF_WIDTH: f32 = 0.065;
const LEAF_THICKNESS: f32 = 0.04;
const LEAF_SEAT: f32 = 0.07;
/// Wheel marker: a line across the wheel, thickness and length as a share of the
/// diameter.
const MARKER_THICKNESS: f32 = 0.05;
const MARKER_LENGTH: f32 = 0.9;
const CENTER_OF_GRAVITY_RADIUS: f32 = 0.09;
/// Tire colors: one shared material per step of load share, up to `TIRE_STEPS` steps.
/// A tire swaps materials only when it changes step: no material upload, draws still batch.
const TIRE_STEP: f32 = 0.1;
const TIRE_STEPS: usize = 22;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<VehicleMaterials>().add_systems(
        Update,
        (
            pose_wheels,
            pose_springs,
            pose_leaves,
            pose_beams,
            pose_center_of_gravity,
            color_tires,
        )
            .in_set(VehicleSystems::View),
    );
}

#[derive(Resource)]
pub(crate) struct VehicleMaterials {
    shell: Handle<StandardMaterial>,
    edges: Handle<StandardMaterial>,
    /// By load step ([`TIRE_STEP`]), then one for a tire in the air.
    tires: Vec<Handle<StandardMaterial>>,
    spoke: Handle<StandardMaterial>,
    spring: Handle<StandardMaterial>,
    beam: Handle<StandardMaterial>,
    center_of_gravity: Handle<StandardMaterial>,
    /// Unit meshes, scaled per part.
    unit_cylinder: Handle<Mesh>,
    unit_cube: Handle<Mesh>,
    spring_mesh: Handle<Mesh>,
    center_of_gravity_mesh: Handle<Mesh>,
}

impl FromWorld for VehicleMaterials {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let unit_cylinder = meshes.add(Cylinder::new(1.0, 1.0));
        let unit_cube = meshes.add(Cuboid::from_length(1.0));
        let spring_mesh = meshes.add(coil_spring());
        let center_of_gravity_mesh = meshes.add(Sphere::new(CENTER_OF_GRAVITY_RADIUS));
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let unlit = |materials: &mut Assets<StandardMaterial>, color: Color| {
            materials.add(StandardMaterial {
                base_color: color,
                unlit: true,
                ..default()
            })
        };
        Self {
            shell: materials.add(StandardMaterial {
                base_color: Color::srgba(0.55, 0.7, 0.9, 0.12),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            }),
            edges: unlit(&mut materials, Color::WHITE),
            tires: (0..=TIRE_STEPS)
                .map(|step| crate::hud::load_color(step as f32 * TIRE_STEP))
                .chain([hud::theme::NONE])
                .map(|base_color| {
                    materials.add(StandardMaterial {
                        base_color,
                        perceptual_roughness: 0.9,
                        ..default()
                    })
                })
                .collect(),
            spoke: unlit(&mut materials, Color::srgb(0.85, 0.85, 0.85)),
            spring: materials.add(Color::srgb(1.0, 0.55, 0.1)),
            beam: materials.add(Color::srgb(0.85, 0.2, 0.15)),
            center_of_gravity: unlit(&mut materials, Color::srgb(1.0, 0.1, 0.9)),
            unit_cylinder,
            unit_cube,
            spring_mesh,
            center_of_gravity_mesh,
        }
    }
}

/// A tire mesh, colored by its load.
#[derive(Component)]
struct TirePart {
    vehicle: Entity,
    axle: usize,
    side: usize,
}

#[derive(Component)]
struct WheelPart {
    axle: usize,
    side: usize,
}

/// Spring between a fixed point on the chassis and its anchor on the moving part.
#[derive(Component)]
struct SpringPart {
    axle: usize,
    side: usize,
    top: Vec3,
    /// Lateral offset from the anchor given by the running gear, m.
    inboard: f32,
}

/// One half of a leaf spring: from its eye on the chassis to the seat on the axle.
#[derive(Component)]
struct LeafPart {
    axle: usize,
    side: usize,
    eye: Vec3,
}

#[derive(Component)]
struct BeamPart {
    axle: usize,
}

/// Center of gravity of the whole vehicle (chassis and running gear).
#[derive(Component)]
struct CenterOfGravityPart;

/// Spawns the display parts as children of the chassis being built.
pub(crate) fn spawn_parts(
    chassis: &mut EntityCommands,
    definition: &VehicleDefinition,
    gear: &RunningGear,
    materials: &VehicleMaterials,
    meshes: &mut Assets<Mesh>,
) {
    let vehicle = chassis.id();
    let body = &definition.chassis.body;
    let edges = meshes.add(box_edges(body));
    let shells: Vec<_> = body
        .iter()
        .map(|part| {
            let [x, y, z] = part.size;
            (meshes.add(Cuboid::new(x, y, z)), Vec3::from(part.center))
        })
        .collect();
    let wheel_meshes: Vec<_> = gear
        .spec()
        .axles
        .iter()
        .map(|axle| {
            let tire = &axle.wheel.tire;
            let marker = tire.radius * 2.0 * MARKER_LENGTH;
            (
                meshes.add(Cylinder::new(tire.radius, tire.width)),
                meshes.add(Cuboid::new(tire.width * 1.04, marker, MARKER_THICKNESS)),
            )
        })
        .collect();

    chassis.with_children(|parent| {
        for (mesh, center) in shells {
            parent.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(materials.shell.clone()),
                Transform::from_translation(center),
            ));
        }
        parent.spawn((
            Mesh3d(edges),
            MeshMaterial3d(materials.edges.clone()),
            Transform::default(),
        ));
        parent.spawn((
            CenterOfGravityPart,
            Mesh3d(materials.center_of_gravity_mesh.clone()),
            MeshMaterial3d(materials.center_of_gravity.clone()),
            Transform::default(),
        ));

        for (axle_index, (axle, (tire, marker))) in
            gear.spec().axles.iter().zip(wheel_meshes).enumerate()
        {
            for side in 0..2 {
                parent
                    .spawn((
                        WheelPart {
                            axle: axle_index,
                            side,
                        },
                        Transform::default(),
                        Visibility::default(),
                    ))
                    .with_children(|wheel| {
                        // Cylinders stand along y: laid along the axle (x).
                        wheel.spawn((
                            TirePart {
                                vehicle,
                                axle: axle_index,
                                side,
                            },
                            Mesh3d(tire.clone()),
                            MeshMaterial3d(materials.tires[TIRE_STEPS + 1].clone()),
                            Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                        ));
                        wheel.spawn((
                            Mesh3d(marker.clone()),
                            MeshMaterial3d(materials.spoke.clone()),
                            Transform::default(),
                        ));
                    });

                if axle.suspension.spring().kind == SpringKind::Leaf {
                    let x = gear.spring_anchor(axle_index, side).x;
                    let rest = axle.suspension.spring().travel * 0.6;
                    for end in [-1.0, 1.0] {
                        parent.spawn((
                            LeafPart {
                                axle: axle_index,
                                side,
                                eye: Vec3::new(
                                    x,
                                    axle.bump_height - rest,
                                    axle.position + end * LEAF_HALF_LENGTH,
                                ),
                            },
                            Mesh3d(materials.unit_cube.clone()),
                            MeshMaterial3d(materials.spring.clone()),
                            Transform::default(),
                        ));
                    }
                    continue;
                }
                let (inboard, top_x) = match axle.suspension {
                    SuspensionSpec::Independent { .. } => {
                        let x = gear.wheel_pose(axle_index, side).center.x;
                        (
                            -x.signum() * SPRING_INBOARD,
                            x - x.signum() * SPRING_INBOARD,
                        )
                    }
                    SuspensionSpec::Rigid { .. } => (0.0, gear.spring_anchor(axle_index, side).x),
                };
                parent.spawn((
                    SpringPart {
                        axle: axle_index,
                        side,
                        top: Vec3::new(top_x, axle.bump_height + SPRING_TOP, axle.position),
                        inboard,
                    },
                    Mesh3d(materials.spring_mesh.clone()),
                    MeshMaterial3d(materials.spring.clone()),
                    Transform::default(),
                ));
            }
            if matches!(axle.suspension, SuspensionSpec::Rigid { .. }) {
                parent.spawn((
                    BeamPart { axle: axle_index },
                    Mesh3d(materials.unit_cylinder.clone()),
                    MeshMaterial3d(materials.beam.clone()),
                    Transform::default(),
                ));
            }
        }
    });
}

/// Transform stretching a unit part (radius 1, height 1, along y) from `a` to `b`.
fn rod(a: Vec3, b: Vec3, radius: f32) -> Transform {
    let span = b - a;
    Transform {
        translation: (a + b) * 0.5,
        rotation: Quat::from_rotation_arc(Vec3::Y, span.normalize_or(Vec3::Y)),
        scale: Vec3::new(radius, span.length().max(1e-3), radius),
    }
}

fn pose_wheels(
    sims: Query<&VehicleSimulation>,
    mut wheels: Query<(&WheelPart, &ChildOf, &mut Transform)>,
) {
    for (part, parent, mut transform) in &mut wheels {
        let Ok(sim) = sims.get(parent.parent()) else {
            continue;
        };
        let pose = sim.gear.wheel_pose(part.axle, part.side);
        // Roll of the beam, then steering around the kingpin, then spin around the axle.
        // Rolling forward (-z) turns the wheel's top towards -z: negative around +x.
        let rotation = Quat::from_rotation_z(pose.roll)
            * Quat::from_rotation_y(pose.steer)
            * Quat::from_rotation_x(-pose.spin);
        transform.set_if_neq(Transform::from_translation(pose.center).with_rotation(rotation));
    }
}

fn color_tires(
    gravity: Res<avian3d::prelude::Gravity>,
    materials: Res<VehicleMaterials>,
    vehicles: Query<&VehicleTelemetry>,
    mut tires: Query<(&TirePart, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let gravity = gravity.0.length();
    for (part, mut material) in &mut tires {
        let Ok(telemetry) = vehicles.get(part.vehicle) else {
            continue;
        };
        let Some(wheel) = telemetry
            .axles
            .get(part.axle)
            .map(|axle| axle.wheels[part.side])
        else {
            continue;
        };
        let step = if wheel.contact {
            let mean = telemetry.mean_wheel_load(gravity).max(1.0);
            ((wheel.load / mean / TIRE_STEP).round() as usize).min(TIRE_STEPS)
        } else {
            TIRE_STEPS + 1
        };
        let wanted = &materials.tires[step];
        if material.0.id() != wanted.id() {
            material.0 = wanted.clone();
        }
    }
}

fn pose_springs(
    sims: Query<&VehicleSimulation>,
    mut springs: Query<(&SpringPart, &ChildOf, &mut Transform)>,
) {
    for (part, parent, mut transform) in &mut springs {
        let Ok(sim) = sims.get(parent.parent()) else {
            continue;
        };
        let bottom = sim.gear.spring_anchor(part.axle, part.side) + Vec3::X * part.inboard;
        let mut pose = rod(part.top, bottom, 1.0);
        pose.scale.y /= SPRING_LENGTH;
        transform.set_if_neq(pose);
    }
}

fn pose_leaves(
    sims: Query<&VehicleSimulation>,
    mut leaves: Query<(&LeafPart, &ChildOf, &mut Transform)>,
) {
    for (part, parent, mut transform) in &mut leaves {
        let Ok(sim) = sims.get(parent.parent()) else {
            continue;
        };
        let seat = sim.gear.spring_anchor(part.axle, part.side) + Vec3::Y * LEAF_SEAT;
        let mut pose = rod(part.eye, seat, 1.0);
        pose.scale.x = LEAF_WIDTH;
        pose.scale.z = LEAF_THICKNESS;
        transform.set_if_neq(pose);
    }
}

fn pose_beams(
    sims: Query<&VehicleSimulation>,
    mut beams: Query<(&BeamPart, &ChildOf, &mut Transform)>,
) {
    for (part, parent, mut transform) in &mut beams {
        let Ok(sim) = sims.get(parent.parent()) else {
            continue;
        };
        let left = sim.gear.wheel_pose(part.axle, 0).center;
        let right = sim.gear.wheel_pose(part.axle, 1).center;
        transform.set_if_neq(rod(left, right, BEAM_RADIUS));
    }
}

fn pose_center_of_gravity(
    sims: Query<(&VehicleSimulation, &VehicleBody)>,
    mut markers: Query<(&ChildOf, &mut Transform), With<CenterOfGravityPart>>,
) {
    for (parent, mut transform) in &mut markers {
        let Ok((sim, body)) = sims.get(parent.parent()) else {
            continue;
        };
        let center = sim
            .gear
            .center_of_gravity(body.sprung_mass, body.sprung_center);
        transform.set_if_neq(Transform::from_translation(center));
    }
}

/// Coil spring of [`SPRING_RADIUS`] and [`SPRING_LENGTH`] along y, centered on the origin,
/// wound from a wire of [`SPRING_WIRE`]. Stretched along y, the coils spread like a real
/// spring's.
fn coil_spring() -> Mesh {
    let samples = (SPRING_TURNS * SPRING_SEGMENTS_PER_TURN as f32).ceil() as usize + 1;
    let sides = SPRING_WIRE_SIDES;
    let mut positions = Vec::with_capacity(samples * sides);
    let mut normals = Vec::with_capacity(samples * sides);
    for i in 0..samples {
        let t = i as f32 / (samples - 1) as f32;
        let angle = TAU * SPRING_TURNS * t;
        let (sin, cos) = angle.sin_cos();
        let center = Vec3::new(
            SPRING_RADIUS * cos,
            SPRING_LENGTH * (t - 0.5),
            SPRING_RADIUS * sin,
        );
        // Wire cross-section frame: outwards from the axis, and along the axis.
        let outward = Vec3::new(cos, 0.0, sin);
        for k in 0..sides {
            let (s, c) = (TAU * k as f32 / sides as f32).sin_cos();
            let normal = outward * c + Vec3::Y * s;
            positions.push((center + normal * SPRING_WIRE).to_array());
            normals.push(normal.to_array());
        }
    }
    let mut indices = Vec::with_capacity((samples - 1) * sides * 6);
    for i in 0..samples - 1 {
        for k in 0..sides {
            let (a, b) = ((i * sides + k) as u32, (i * sides + (k + 1) % sides) as u32);
            let (c, d) = (a + sides as u32, b + sides as u32);
            // Counter-clockwise seen from outside the wire.
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

/// The 12 edges of each box, as one line mesh.
fn box_edges(boxes: &[BoxDef]) -> Mesh {
    // Corner k: bit 0 → +x, bit 1 → +y, bit 2 → +z. Edges join corners one bit apart.
    const EDGES: [(u32, u32); 12] = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    let mut positions = Vec::with_capacity(boxes.len() * 8);
    let mut indices = Vec::with_capacity(boxes.len() * 24);
    for part in boxes {
        let base = positions.len() as u32;
        let center = Vec3::from(part.center);
        let half = Vec3::from(part.size) * 0.5;
        for corner in 0..8u32 {
            let sign = |bit: u32| if corner & bit != 0 { 1.0 } else { -1.0 };
            let offset = half * Vec3::new(sign(1), sign(2), sign(4));
            positions.push((center + offset).to_array());
        }
        for (a, b) in EDGES {
            indices.extend_from_slice(&[base + a, base + b]);
        }
    }
    Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coil_spring_fits_its_volume() {
        let mesh = coil_spring();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        for p in positions {
            let radial = Vec2::new(p[0], p[2]).length();
            let range = SPRING_RADIUS - SPRING_WIRE - 1e-5..=SPRING_RADIUS + SPRING_WIRE + 1e-5;
            assert!(range.contains(&radial), "radius {radial}");
            assert!(p[1].abs() <= 0.5 * SPRING_LENGTH + SPRING_WIRE + 1e-5);
        }
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("indices");
        };
        assert!(indices.iter().all(|&i| (i as usize) < positions.len()));
        // Front faces outwards: culling must hide the inside of the wire, not the outside.
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("normals");
        };
        for triangle in indices.as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|i| Vec3::from(positions[i as usize]));
            let face = (b - a).cross(c - a);
            assert!(face.dot(Vec3::from(normals[triangle[0] as usize])) > 0.0);
        }
    }
}
