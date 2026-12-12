//! Building a vehicle from its definition: chassis body, running gear, display parts.
//!
//! The same path serves the first build (definition loaded), hot reload (definition
//! modified) and [`RebuildVehicle`]: everything is rebuilt at rest, at the home pose or
//! at the requested one. Back home, the vehicle is parked (engine off, parking brake on);
//! at a requested pose (recovery), the driver's commands stay.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::control::VehicleControls;
use crate::definition::VehicleDefinition;
use crate::scales::PhysicsScales;
use crate::sim::VehicleSimulation;
use crate::view::{self, VehicleMaterials};

/// Drop height above the ground when (re)built, m: the tires touch down gently.
const SPAWN_CLEARANCE: f32 = 0.05;
/// Body against the ground or props: no bounce, moderate friction.
const BODY_FRICTION: f32 = 0.4;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<SerialCounter>()
        .add_observer(number_vehicle)
        .add_systems(PreUpdate, build);
}

/// Spawn order of a vehicle: stable, unlike entity ids (which are recycled).
#[derive(Component, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct VehicleSerial(pub u64);

#[derive(Resource, Default)]
struct SerialCounter(u64);

/// Observers run in command order: vehicles spawned in a row are numbered in that order.
fn number_vehicle(
    add: On<Add<Vehicle>>,
    mut counter: ResMut<SerialCounter>,
    mut commands: Commands,
) {
    commands.entity(add.entity).insert(VehicleSerial(counter.0));
    counter.0 += 1;
}

/// A vehicle: its definition and its home pose (on the ground, where it is built).
#[derive(Component, Clone, Debug)]
#[require(Transform, Visibility, VehicleControls)]
pub struct Vehicle {
    pub definition: Handle<VehicleDefinition>,
    pub home: Transform,
}

/// Request: rebuild this vehicle at rest, at its home pose or at `at` (a ground pose:
/// the vehicle is lifted onto its wheels). Removed once done.
#[derive(Component, Default, Clone, Copy, Debug)]
pub struct RebuildVehicle {
    pub at: Option<Transform>,
}

/// What a built vehicle exposes to the rest of the game.
#[derive(Component, Clone, Debug)]
pub struct VehicleBody {
    pub name: String,
    /// Driver's eye, chassis frame.
    pub driver_eye: Vec3,
    /// Chassis (sprung) mass, kg, and its center of mass, chassis frame.
    pub sprung_mass: f32,
    pub sprung_center: Vec3,
}

fn build(
    mut commands: Commands,
    mut events: MessageReader<AssetEvent<VehicleDefinition>>,
    definitions: Res<Assets<VehicleDefinition>>,
    materials: Res<VehicleMaterials>,
    scales: Res<PhysicsScales>,
    mut meshes: ResMut<Assets<Mesh>>,
    vehicles: Query<(Entity, &Vehicle, Has<VehicleBody>, Option<&RebuildVehicle>)>,
) {
    let modified: Vec<AssetId<VehicleDefinition>> = events
        .read()
        .filter_map(|event| match event {
            AssetEvent::Modified { id } => Some(*id),
            _ => None,
        })
        .collect();
    for (entity, vehicle, built, rebuild) in &vehicles {
        let stale = modified.contains(&vehicle.definition.id());
        if built && rebuild.is_none() && !stale {
            continue;
        }
        // Not loaded yet (or failed: the loader logs why): retried next frame.
        let Some(definition) = definitions.get(&vehicle.definition) else {
            continue;
        };
        let simulation = VehicleSimulation::new(definition.running_gear(), &scales, entity);
        let gear = &simulation.gear;
        let lift = Vec3::Y * (gear.ride_height() + SPAWN_CLEARANCE);
        let at = rebuild.and_then(|request| request.at);
        let ground = at.unwrap_or(vehicle.home);
        let transform = ground * Transform::from_translation(lift);
        let chassis = &definition.chassis;

        let mut entity_commands = commands.entity(entity);
        entity_commands.despawn_related::<Children>();
        entity_commands.remove::<RebuildVehicle>();
        entity_commands.insert((
            Name::new(definition.name.clone()),
            VehicleBody {
                name: definition.name.clone(),
                driver_eye: Vec3::from(definition.driver_eye),
                sprung_mass: chassis.mass,
                sprung_center: Vec3::from(chassis.center_of_mass),
            },
            transform,
            RigidBody::Dynamic,
            Collider::compound(
                chassis
                    .body
                    .iter()
                    .map(|part| {
                        let [x, y, z] = part.size;
                        (
                            Vec3::from(part.center),
                            Quat::IDENTITY,
                            Collider::cuboid(x, y, z),
                        )
                    })
                    .collect(),
            ),
            // Mass properties from the definition, not from the collision boxes.
            (
                Mass(chassis.mass),
                AngularInertia::new(Vec3::from(chassis.inertia)),
                CenterOfMass(Vec3::from(chassis.center_of_mass)),
                NoAutoMass,
                NoAutoAngularInertia,
                NoAutoCenterOfMass,
            ),
            Restitution::ZERO.with_combine_rule(CoefficientCombine::Min),
            Friction::new(BODY_FRICTION),
            LinearVelocity::ZERO,
            AngularVelocity::ZERO,
        ));
        if at.is_none() {
            entity_commands.insert(VehicleControls::default());
        }
        view::spawn_parts(
            &mut entity_commands,
            definition,
            gear,
            &materials,
            &mut meshes,
        );
        entity_commands.insert(simulation);
    }
}
