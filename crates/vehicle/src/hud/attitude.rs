//! Attitude panel: pitch and roll, as tilting silhouettes and as angle and slope. Both turn
//! orange then red as they near the static tip-over angle.

use bevy::prelude::*;
use hud::theme::u;
use hud::widgets::value;
use hud::{HudSlots, TextScratch, spawn_panel, theme};

use super::{HudTarget, VehicleHud, degrees};
use crate::telemetry::VehicleTelemetry;

/// Share of the tip-over angle where the color warns, then alarms.
const WARN: f32 = 0.6;
const ALARM: f32 = 0.85;
const VIEW_WIDTH: f32 = 76.0;
const VIEW_HEIGHT: f32 = 38.0;
/// Silhouette coordinates below are drawn at this scale.
const SHAPE_SCALE: f32 = 0.8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tilt {
    Pitch,
    Roll,
}

/// The silhouette node that rotates.
#[derive(Component)]
pub(super) struct Silhouette(Tilt);
/// A part of a silhouette, colored with it.
#[derive(Component)]
pub(super) struct Part(Tilt);
#[derive(Component)]
pub(super) struct AngleText(Tilt);
#[derive(Component)]
pub(super) struct SlopeText(Tilt);

pub(super) fn spawn(mut commands: Commands, slots: Res<HudSlots>) {
    let panel = spawn_panel(&mut commands, &slots, "Assiette", 0);
    // Hidden by `show` until a vehicle is driven.
    commands.entity(panel.root).insert(VehicleHud);
    commands.spawn((
        Node {
            justify_content: JustifyContent::SpaceAround,
            ..default()
        },
        Pickable::IGNORE,
        ChildOf(panel.body),
        children![column(Tilt::Pitch), column(Tilt::Roll)],
    ));
}

fn column(tilt: Tilt) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: u(2.0),
            ..default()
        },
        Pickable::IGNORE,
        children![
            (
                Node {
                    width: u(VIEW_WIDTH),
                    height: u(VIEW_HEIGHT),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::bottom(u(1.0)),
                    ..default()
                },
                BorderColor::all(theme::TRACK),
                Pickable::IGNORE,
                children![silhouette(tilt)],
            ),
            value(theme::FONT_VALUE, AngleText(tilt)),
            (
                Text::default(),
                theme::font(theme::FONT_SMALL),
                TextColor(theme::TEXT_DIM),
                Pickable::IGNORE,
                SlopeText(tilt),
            ),
        ],
    )
}

/// Side view (nose right) for pitch, rear view for roll: boxes for body, cab and wheels.
fn silhouette(tilt: Tilt) -> impl Bundle {
    let part = move |left: f32, top: f32, width: f32, height: f32, radius: f32| {
        (
            Part(tilt),
            Node {
                position_type: PositionType::Absolute,
                left: u(left * SHAPE_SCALE),
                top: u(top * SHAPE_SCALE),
                width: u(width * SHAPE_SCALE),
                height: u(height * SHAPE_SCALE),
                border_radius: BorderRadius::all(u(radius * SHAPE_SCALE)),
                ..default()
            },
            BackgroundColor(theme::SHAPE),
            Pickable::IGNORE,
        )
    };
    let (width, parts) = match tilt {
        Tilt::Pitch => (
            76.0,
            [
                part(0.0, 10.0, 76.0, 13.0, 3.0),
                part(20.0, 0.0, 28.0, 12.0, 3.0),
                part(7.0, 17.0, 16.0, 16.0, 8.0),
                part(53.0, 17.0, 16.0, 16.0, 8.0),
            ],
        ),
        Tilt::Roll => (
            54.0,
            [
                part(0.0, 10.0, 54.0, 14.0, 3.0),
                part(9.0, 0.0, 36.0, 12.0, 3.0),
                part(2.0, 19.0, 11.0, 14.0, 3.0),
                part(41.0, 19.0, 11.0, 14.0, 3.0),
            ],
        ),
    };
    let [body, cab, wheel_a, wheel_b] = parts;
    (
        Silhouette(tilt),
        Node {
            width: u(width * SHAPE_SCALE),
            height: u(33.0 * SHAPE_SCALE),
            ..default()
        },
        UiTransform::IDENTITY,
        Pickable::IGNORE,
        children![body, cab, wheel_a, wheel_b],
    )
}

pub(super) fn refresh(
    target: Res<HudTarget>,
    clock: Res<hud::RefreshClock>,
    vehicles: Query<&VehicleTelemetry>,
    mut silhouettes: Query<(&Silhouette, &mut UiTransform)>,
    mut parts: Query<(&Part, &mut BackgroundColor)>,
    mut angles: Query<(&AngleText, &mut Text, &mut TextColor), Without<SlopeText>>,
    mut slopes: Query<(&SlopeText, &mut Text), Without<AngleText>>,
    mut scratch: Local<TextScratch>,
) {
    let Some(Ok(telemetry)) = target.0.map(|entity| vehicles.get(entity)) else {
        return;
    };
    let reading = |tilt: Tilt| match tilt {
        Tilt::Pitch => (telemetry.pitch, telemetry.pitch_limit),
        Tilt::Roll => (telemetry.roll, telemetry.roll_limit),
    };
    // Neutral, blending to orange then red near the tip-over angle.
    let tint = |tilt: Tilt, base: Color| {
        let (angle, limit) = reading(tilt);
        let share = if limit > 0.0 {
            angle.abs() / limit
        } else {
            0.0
        };
        theme::ramp(
            &[
                (WARN - 0.25, base),
                (WARN, theme::WARN),
                (ALARM, theme::BAD),
            ],
            share,
        )
    };

    for (silhouette, mut transform) in &mut silhouettes {
        // Nose up and right side up turn counterclockwise on screen.
        let (angle, _) = reading(silhouette.0);
        let angle = (angle * 200.0).round() / 200.0;
        transform.set_if_neq(UiTransform::from_rotation(Rot2::radians(-angle)));
    }
    for (part, mut background) in &mut parts {
        background.set_if_neq(BackgroundColor(tint(part.0, theme::SHAPE)));
    }

    if !HudTarget::text_due(&target, &clock) {
        return;
    }
    for (field, mut text, mut text_color) in &mut angles {
        let (angle, _) = reading(field.0);
        scratch.set(&mut text, format_args!("{:.0}°", degrees(angle.abs())));
        text_color.set_if_neq(TextColor(tint(field.0, theme::TEXT)));
    }
    for (field, mut text) in &mut slopes {
        let (angle, _) = reading(field.0);
        let name = match field.0 {
            Tilt::Pitch => "TANGAGE",
            Tilt::Roll => "ROULIS",
        };
        let percent = (angle.abs().min(1.5).tan() * 100.0).round();
        scratch.set(&mut text, format_args!("{name} · {percent:.0} %"));
    }
}
