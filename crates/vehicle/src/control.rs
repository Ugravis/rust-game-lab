//! Driver input and active vehicle.
//!
//! Only the [`ActiveVehicle`] listens to the keyboard, and only while
//! [`VehicleInputEnabled`] (the app decides when: e.g. in the driving camera). The others,
//! and the active one when input is off, are parked: engine off, neutral, parking brake
//! on. Vehicles are built parked too.
//!
//! Keys (physical positions: ZQSD on AZERTY = WASD on QWERTY):
//! - Z / up: throttle; brakes first when rolling backwards, then drives forward.
//! - S / down: brake; once nearly stopped, reverse.
//! - Q / D, left / right: steer.
//! - I: engine on / off.
//! - P: parking brake on / off. While on, the throttle does nothing (see
//!   [`DriverSettings::parking_brake_cuts_throttle`]).
//! - R: back on its wheels where it stands (overturned, stuck), heading kept, dropped from
//!   a little above the ground.
//! - Tab / Shift + Tab: next / previous vehicle, looping.
//!
//! Keys are on / off, the pedals are not: they move at a limited speed (see
//! [`DriverSettings`]), so a tap gives a fraction of the travel. The gearbox leaves neutral
//! with the first pedal press.

use ::dynamics::{Controls, Direction};
use avian3d::prelude::{LinearVelocity, SpatialQuery, SpatialQueryFilter};
use bevy::prelude::*;

use crate::VehicleSystems;
use crate::build::{RebuildVehicle, VehicleBody, VehicleSerial};
use tunables_meta::Group;

/// Below this speed (m/s), the brake key selects reverse and the throttle key forward.
const DIRECTION_SWITCH_SPEED: f32 = 0.5;
/// Recovery: the ground is searched from this high above the vehicle, down to this far
/// below it, m.
const RECOVERY_PROBE_HEIGHT: f32 = 5.0;
const RECOVERY_PROBE_DEPTH: f32 = 50.0;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<ActiveVehicle>()
        .init_resource::<DriverSettings>()
        .init_resource::<VehicleInputEnabled>()
        .add_systems(
            Update,
            (keep_active_valid, cycle_active, drive, recover)
                .chain()
                .in_set(VehicleSystems::Input),
        );
}

#[derive(Resource, Reflect, Clone, Debug, PartialEq)]
#[reflect(Resource)]
#[cfg_attr(feature = "inspector", derive(bevy_inspector_egui::InspectorOptions))]
#[cfg_attr(
    feature = "inspector",
    reflect(bevy_inspector_egui::prelude::InspectorOptions)
)]
pub struct DriverSettings {
    /// Throttle pedal speed when pressed, full travel per second.
    #[reflect(@Group("Pedals"))]
    #[cfg_attr(
        feature = "inspector",
        inspector(min = 0.5, max = 20.0, suffix = " /s")
    )]
    pub throttle_press: f32,
    /// Throttle pedal speed when released, full travel per second.
    #[cfg_attr(
        feature = "inspector",
        inspector(min = 0.5, max = 20.0, suffix = " /s")
    )]
    pub throttle_release: f32,
    /// Brake pedal speed when pressed, full travel per second.
    #[cfg_attr(
        feature = "inspector",
        inspector(min = 0.5, max = 20.0, suffix = " /s")
    )]
    pub brake_press: f32,
    /// Brake pedal speed when released, full travel per second.
    #[cfg_attr(
        feature = "inspector",
        inspector(min = 0.5, max = 20.0, suffix = " /s")
    )]
    pub brake_release: f32,
    /// The throttle does nothing while the parking brake is on.
    #[reflect(@Group("Aids"))]
    pub parking_brake_cuts_throttle: bool,
    /// Height the tires are dropped from on recovery (R), m.
    #[cfg_attr(feature = "inspector", inspector(min = 0.0, max = 5.0, suffix = " m"))]
    pub recovery_drop: f32,
}

impl Default for DriverSettings {
    fn default() -> Self {
        Self {
            throttle_press: 2.0,
            throttle_release: 4.0,
            brake_press: 3.0,
            brake_release: 5.0,
            parking_brake_cuts_throttle: true,
            recovery_drop: 1.5,
        }
    }
}

/// The vehicle the driver controls. `None` when no vehicle exists.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct ActiveVehicle(pub Option<Entity>);

/// Whether the keyboard drives the active vehicle.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct VehicleInputEnabled(pub bool);

/// A vehicle's commands, written in `Update`, read by the simulation.
#[derive(Component, Default, Clone, Copy, Debug)]
pub struct VehicleControls(pub Controls);

impl VehicleControls {
    /// The driver asks for something: the chassis must be awake.
    pub fn is_active(&self) -> bool {
        let c = &self.0;
        c.throttle > 0.0 || c.brake > 0.0 || c.steer != 0.0
    }

    /// Parked: engine off, neutral, parking brake on, no pedal.
    fn park(&mut self) {
        self.0 = Controls::default();
    }

    fn is_parked(&self) -> bool {
        self.0 == Controls::default()
    }
}

/// Vehicles in a stable order: spawn order.
fn ordered(vehicles: &Query<(Entity, &VehicleSerial)>) -> Vec<Entity> {
    let mut list: Vec<_> = vehicles.iter().collect();
    list.sort_by_key(|(_, serial)| **serial);
    list.into_iter().map(|(entity, _)| entity).collect()
}

/// Picks the first vehicle when none is active or the active one is gone.
fn keep_active_valid(mut active: ResMut<ActiveVehicle>, vehicles: Query<(Entity, &VehicleSerial)>) {
    if active.0.is_some_and(|entity| vehicles.contains(entity)) {
        return;
    }
    let first = ordered(&vehicles).first().copied();
    active.set_if_neq(ActiveVehicle(first));
}

fn cycle_active(
    keys: Res<ButtonInput<KeyCode>>,
    enabled: Res<VehicleInputEnabled>,
    mut active: ResMut<ActiveVehicle>,
    vehicles: Query<(Entity, &VehicleSerial)>,
) {
    if !enabled.0 || !keys.just_pressed(KeyCode::Tab) {
        return;
    }
    let list = ordered(&vehicles);
    if list.is_empty() {
        return;
    }
    let current = active
        .0
        .and_then(|entity| list.iter().position(|e| *e == entity))
        .unwrap_or(0);
    let backwards = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let next = if backwards {
        (current + list.len() - 1) % list.len()
    } else {
        (current + 1) % list.len()
    };
    active.0 = Some(list[next]);
}

/// Moves a pedal from `current` towards `target` at `(press, release)` speeds.
fn pedal(current: f32, target: f32, (press, release): (f32, f32), dt: f32) -> f32 {
    let speed = if target > current { press } else { release };
    current + (target - current).clamp(-speed * dt, speed * dt)
}

fn drive(
    time: Res<Time>,
    settings: Res<DriverSettings>,
    keys: Res<ButtonInput<KeyCode>>,
    enabled: Res<VehicleInputEnabled>,
    active: Res<ActiveVehicle>,
    mut vehicles: Query<(
        Entity,
        &mut VehicleControls,
        &Transform,
        Option<&LinearVelocity>,
    )>,
) {
    for (entity, mut controls, transform, velocity) in &mut vehicles {
        if !enabled.0 || active.0 != Some(entity) {
            // Written only when it changes: no needless change detection.
            if !controls.is_parked() {
                controls.park();
            }
            continue;
        }
        let speed = velocity.map_or(0.0, |v| v.0.dot(*transform.forward()));
        let forward = keys.any_pressed([KeyCode::KeyW, KeyCode::ArrowUp]);
        let backward = keys.any_pressed([KeyCode::KeyS, KeyCode::ArrowDown]);
        let left = keys.any_pressed([KeyCode::KeyA, KeyCode::ArrowLeft]);
        let right = keys.any_pressed([KeyCode::KeyD, KeyCode::ArrowRight]);

        let mut c = controls.0;
        if keys.just_pressed(KeyCode::KeyP) {
            c.handbrake = !c.handbrake;
        }
        if keys.just_pressed(KeyCode::KeyI) {
            c.ignition = !c.ignition;
        }
        c.steer = f32::from(u8::from(left)) - f32::from(u8::from(right));
        let (mut throttle, mut brake) = (0.0, 0.0);
        match (forward, backward) {
            (true, true) => brake = 1.0,
            (true, false) => {
                if c.direction == Direction::Reverse && speed < -DIRECTION_SWITCH_SPEED {
                    brake = 1.0;
                } else {
                    c.direction = Direction::Forward;
                    throttle = 1.0;
                }
            }
            (false, true) => {
                if c.direction == Direction::Forward && speed > DIRECTION_SWITCH_SPEED {
                    brake = 1.0;
                } else {
                    c.direction = Direction::Reverse;
                    throttle = 1.0;
                }
            }
            (false, false) => {}
        }
        if c.handbrake && settings.parking_brake_cuts_throttle {
            throttle = 0.0;
        }
        let dt = time.delta_secs();
        let t = &*settings;
        c.throttle = pedal(
            c.throttle,
            throttle,
            (t.throttle_press, t.throttle_release),
            dt,
        );
        c.brake = pedal(c.brake, brake, (t.brake_press, t.brake_release), dt);
        if c != controls.0 {
            controls.0 = c;
        }
    }
}

/// `R`: rebuilds the active vehicle on its wheels on the ground under it, heading kept.
fn recover(
    settings: Res<DriverSettings>,
    keys: Res<ButtonInput<KeyCode>>,
    enabled: Res<VehicleInputEnabled>,
    active: Res<ActiveVehicle>,
    spatial: SpatialQuery,
    vehicles: Query<&Transform, With<VehicleBody>>,
    mut commands: Commands,
) {
    // Shift + R belongs to the app (world reset).
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    if !enabled.0 || shift || !keys.just_pressed(KeyCode::KeyR) {
        return;
    }
    let Some(entity) = active.0 else {
        return;
    };
    let Ok(transform) = vehicles.get(entity) else {
        return;
    };
    let filter = SpatialQueryFilter::from_excluded_entities([entity]);
    let pose = recovery_pose(transform, settings.recovery_drop, |origin| {
        spatial
            .cast_ray(
                origin,
                Dir3::NEG_Y,
                RECOVERY_PROBE_HEIGHT + RECOVERY_PROBE_DEPTH,
                true,
                &filter,
            )
            .map(|hit| origin.y - hit.distance)
    });
    commands
        .entity(entity)
        .insert(RebuildVehicle { at: Some(pose) });
}

/// Upright pose `drop` meters above the ground under a vehicle, keeping its heading.
/// `ground_height` finds the ground below a point (searched from above the vehicle);
/// without ground, the vehicle keeps its height.
fn recovery_pose(
    transform: &Transform,
    drop: f32,
    ground_height: impl Fn(Vec3) -> Option<f32>,
) -> Transform {
    let flat = |direction: Vec3| Vec3::new(direction.x, 0.0, direction.z).try_normalize();
    // Nose straight up or down: the floor still tells the heading.
    let heading = flat(*transform.forward())
        .or_else(|| flat(*transform.down()))
        .unwrap_or(Vec3::NEG_Z);
    let origin = transform.translation + Vec3::Y * RECOVERY_PROBE_HEIGHT;
    let height = ground_height(origin).map_or(transform.translation.y, |ground| ground + drop);
    let position = Vec3::new(transform.translation.x, height, transform.translation.z);
    Transform::from_translation(position).looking_to(heading, Vec3::Y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_keeps_heading_and_lands_on_the_ground() {
        // Upside down, heading +x.
        let overturned = Transform::from_xyz(3.0, 1.0, 4.0).looking_to(Vec3::X, Vec3::NEG_Y);
        let pose = recovery_pose(&overturned, 1.5, |_| Some(0.5));
        assert!(pose.forward().dot(Vec3::X) > 0.999);
        assert!(pose.up().dot(Vec3::Y) > 0.999);
        assert_eq!(pose.translation, Vec3::new(3.0, 2.0, 4.0));
    }

    #[test]
    fn pedals_move_at_their_speed() {
        let tap = pedal(0.0, 1.0, (2.0, 4.0), 0.1);
        assert!((tap - 0.2).abs() < 1e-6);
        assert_eq!(pedal(tap, 0.0, (2.0, 4.0), 0.1), 0.0);
        assert_eq!(
            pedal(0.9, 1.0, (3.0, 5.0), 1.0),
            1.0,
            "never past the target"
        );
    }

    #[test]
    fn recovery_of_a_vertical_vehicle_uses_its_floor() {
        // Nose straight up, floor facing -z.
        let standing = Transform::from_xyz(0.0, 2.0, 0.0).looking_to(Vec3::Y, Vec3::Z);
        let pose = recovery_pose(&standing, 1.5, |_| None);
        assert!(pose.forward().dot(Vec3::NEG_Z) > 0.999);
        assert_eq!(pose.translation.y, 2.0);
    }
}
