//! The vehicle's HUD: the essentials at the bottom of the screen, details in the sidebar
//! (attitude, wheels, driveline). Shown while driving: active vehicle, input enabled.
//!
//! Reads [`VehicleTelemetry`] only. Texts are written at [`hud::REFRESH_HZ`] and only when
//! they change; bars and shapes follow every frame through their transform (no relayout).

mod attitude;
mod bar;
mod driveline;
mod wheels;

use bevy::prelude::*;

use crate::VehicleSystems;
use crate::control::{ActiveVehicle, VehicleInputEnabled};
use crate::telemetry::VehicleTelemetry;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<HudTarget>()
        .add_systems(
            Startup,
            (bar::spawn, attitude::spawn, wheels::spawn, driveline::spawn),
        )
        .add_systems(
            Update,
            (
                update_target,
                show.run_if(resource_changed::<HudTarget>),
                (
                    bar::refresh,
                    attitude::refresh,
                    wheels::layout,
                    wheels::refresh,
                    driveline::refresh,
                )
                    .run_if(|target: Res<HudTarget>| target.0.is_some()),
            )
                .chain()
                .after(VehicleSystems::Input),
        );
}

/// Root of a vehicle HUD element: hidden while not driving.
#[derive(Component)]
struct VehicleHud;

/// The vehicle the HUD shows.
#[derive(Resource, Default, PartialEq)]
struct HudTarget(Option<Entity>);

impl HudTarget {
    /// Texts must be written: refresh due, or another vehicle shown.
    fn text_due(target: &Res<HudTarget>, clock: &hud::RefreshClock) -> bool {
        clock.due() || target.is_changed()
    }
}

fn update_target(
    active: Res<ActiveVehicle>,
    enabled: Res<VehicleInputEnabled>,
    vehicles: Query<(), With<VehicleTelemetry>>,
    mut target: ResMut<HudTarget>,
) {
    let shown = active
        .0
        .filter(|entity| enabled.0 && vehicles.contains(*entity));
    target.set_if_neq(HudTarget(shown));
}

fn show(target: Res<HudTarget>, mut roots: Query<&mut Node, With<VehicleHud>>) {
    let display = if target.0.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut roots {
        node.display = display;
    }
}

/// Tire color against the load an even share of the weight gives: light, normal, heavy.
const LOAD_COLORS: [(f32, Color); 4] = [
    (0.3, hud::theme::LOW),
    (0.8, hud::theme::GOOD),
    (1.25, hud::theme::GOOD),
    (1.9, hud::theme::BAD),
];

/// Color of a tire's load share (load / even share of the weight). Shared by the HUD and
/// the 3D wheels.
pub(crate) fn load_color(share: f32) -> Color {
    hud::theme::ramp(&LOAD_COLORS, share)
}

/// A tire's color in the HUD: its load share, or gray in the air. `mean`: even share of
/// the weight, N.
fn tire_color(wheel: &crate::telemetry::WheelTelemetry, mean: f32) -> Color {
    if wheel.contact {
        load_color(wheel.load / mean)
    } else {
        hud::theme::NONE
    }
}

/// Engine speed color, by share of the red line.
fn rpm_color(share: f32) -> Color {
    hud::theme::level(share, 0.85, 0.97)
}

/// Degrees, rounded for display.
fn degrees(radians: f32) -> f32 {
    // `+ 0.0`: no "-0".
    radians.to_degrees().round() + 0.0
}
