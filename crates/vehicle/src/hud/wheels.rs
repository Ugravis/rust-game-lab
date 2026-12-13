//! Running gear panel, seen from above, front at the top, one row per axle: per wheel its
//! tire load (colored against an even share of the weight), its suspension compression and
//! its steer angle; per rigid axle its articulation.
//!
//! Rows are built from the shown vehicle's axles, rebuilt only when that layout changes.

use avian3d::prelude::Gravity;
use bevy::prelude::*;
use hud::theme::u;
use hud::widgets::{bar, label};
use hud::{Axis, HudSlots, TextScratch, set_fill, spawn_panel, theme};

use super::{HudTarget, VehicleHud, degrees};
use crate::telemetry::VehicleTelemetry;

/// Compression bar color: hanging, mid travel, on the bump stop.
const TRAVEL_COLORS: [(f32, Color); 4] = [
    (0.1, theme::LOW),
    (0.35, theme::GOOD),
    (0.65, theme::GOOD),
    (0.9, theme::BAD),
];
const ROW_HEIGHT: f32 = 32.0;
const TIRE_WIDTH: f32 = 12.0;
const TEXT_WIDTH: f32 = 46.0;

/// Where the axle rows go.
#[derive(Resource)]
pub(super) struct WheelRows(Entity);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct WheelRef {
    axle: usize,
    side: usize,
}

#[derive(Component)]
pub(super) struct LoadText(WheelRef);
#[derive(Component)]
pub(super) struct SteerText(WheelRef);
#[derive(Component)]
pub(super) struct TravelFill(WheelRef);
#[derive(Component)]
pub(super) struct Tire(WheelRef);
#[derive(Component)]
pub(super) struct ArticulationText(usize);

pub(super) fn spawn(mut commands: Commands, slots: Res<HudSlots>) {
    let panel = spawn_panel(&mut commands, &slots, "Train roulant", 10);
    commands.entity(panel.root).insert(VehicleHud);
    let rows = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: u(10.0),
                ..default()
            },
            Pickable::IGNORE,
            ChildOf(panel.body),
        ))
        .id();
    commands.insert_resource(WheelRows(rows));
}

/// Rebuilds the rows when the shown vehicle or its axle layout changes.
pub(super) fn layout(
    mut commands: Commands,
    rows: Res<WheelRows>,
    target: Res<HudTarget>,
    vehicles: Query<&VehicleTelemetry>,
    mut shown: Local<Option<(Entity, u64)>>,
) {
    let Some((entity, Ok(telemetry))) = target.0.map(|entity| (entity, vehicles.get(entity)))
    else {
        return;
    };
    // Axle count, then 2 bits per axle: no allocation.
    let key = telemetry
        .axles
        .iter()
        .fold(telemetry.axles.len() as u64, |key, axle| {
            key.rotate_left(2) ^ (axle.rigid as u64) ^ ((axle.steered as u64) << 1)
        });
    if *shown == Some((entity, key)) {
        return;
    }
    *shown = Some((entity, key));

    commands.entity(rows.0).despawn_related::<Children>();
    let count = telemetry.axles.len();
    for (index, axle) in telemetry.axles.iter().enumerate() {
        let name = match index {
            0 if count > 1 => "AV".to_string(),
            i if i + 1 == count && count > 1 => "AR".to_string(),
            i => format!("E{}", i + 1),
        };
        let row = commands
            .spawn((
                Node {
                    height: u(ROW_HEIGHT),
                    align_items: AlignItems::Center,
                    column_gap: u(5.0),
                    ..default()
                },
                Pickable::IGNORE,
                ChildOf(rows.0),
            ))
            .id();
        let left = WheelRef {
            axle: index,
            side: 0,
        };
        let right = WheelRef {
            axle: index,
            side: 1,
        };
        let steered = axle.steered;
        commands.entity(row).with_children(|row| {
            row.spawn(texts(left, steered, AlignItems::FlexEnd));
            row.spawn(travel(left));
            row.spawn(tire(left));
            let mut center = row.spawn(center());
            center.with_children(|center| {
                center.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: percent(100),
                        height: u(2.0),
                        ..default()
                    },
                    BackgroundColor(theme::TRACK),
                    Pickable::IGNORE,
                ));
                let mut tag = center.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(u(5.0), u(1.0)),
                        border_radius: BorderRadius::all(u(4.0)),
                        ..default()
                    },
                    BackgroundColor(theme::PANEL),
                    Pickable::IGNORE,
                ));
                tag.with_child(label(name));
                if axle.rigid {
                    tag.with_child((
                        Text::default(),
                        theme::font(theme::FONT_SMALL),
                        TextColor(theme::WARN),
                        Pickable::IGNORE,
                        ArticulationText(index),
                    ));
                }
            });
            row.spawn(tire(right));
            row.spawn(travel(right));
            row.spawn(texts(right, steered, AlignItems::FlexStart));
        });
    }
}

fn texts(wheel: WheelRef, steered: bool, align: AlignItems) -> impl Bundle {
    (
        Node {
            width: u(TEXT_WIDTH),
            flex_direction: FlexDirection::Column,
            align_items: align,
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn((
            Spawn((
                Text::default(),
                theme::font(theme::FONT_BODY),
                TextColor(theme::TEXT),
                Pickable::IGNORE,
                LoadText(wheel),
            )),
            SpawnIter(
                steered
                    .then_some((
                        Text::default(),
                        theme::font(theme::FONT_SMALL),
                        TextColor(theme::LOW),
                        Pickable::IGNORE,
                        SteerText(wheel),
                    ))
                    .into_iter(),
            ),
        )),
    )
}

fn travel(wheel: WheelRef) -> impl Bundle {
    bar(u(4.0), u(ROW_HEIGHT), theme::GOOD, TravelFill(wheel))
}

fn tire(wheel: WheelRef) -> impl Bundle {
    (
        Tire(wheel),
        Node {
            width: u(TIRE_WIDTH),
            height: u(ROW_HEIGHT - 3.0),
            flex_shrink: 0.0,
            border_radius: BorderRadius::all(u(3.0)),
            ..default()
        },
        BackgroundColor(theme::NONE),
        UiTransform::IDENTITY,
        Pickable::IGNORE,
    )
}

fn center() -> impl Bundle {
    (
        Node {
            flex_grow: 1.0,
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        Pickable::IGNORE,
    )
}

pub(super) fn refresh(
    target: Res<HudTarget>,
    clock: Res<hud::RefreshClock>,
    gravity: Res<Gravity>,
    vehicles: Query<&VehicleTelemetry>,
    mut tires: Query<(&Tire, &mut BackgroundColor, &mut UiTransform)>,
    mut fills: Query<(&TravelFill, &mut UiTransform, &mut BackgroundColor), Without<Tire>>,
    mut loads: Query<(&LoadText, &mut Text), (Without<SteerText>, Without<ArticulationText>)>,
    mut steers: Query<(&SteerText, &mut Text), (Without<LoadText>, Without<ArticulationText>)>,
    mut articulations: Query<
        (&ArticulationText, &mut Text),
        (Without<LoadText>, Without<SteerText>),
    >,
    mut scratch: Local<TextScratch>,
) {
    let Some(Ok(telemetry)) = target.0.map(|entity| vehicles.get(entity)) else {
        return;
    };
    let wheel = |r: WheelRef| telemetry.axles.get(r.axle).map(|axle| axle.wheels[r.side]);
    let mean = telemetry.mean_wheel_load(gravity.0.length()).max(1.0);

    for (tire, mut background, mut transform) in &mut tires {
        let Some(state) = wheel(tire.0) else { continue };
        background.set_if_neq(BackgroundColor(super::tire_color(&state, mean)));
        // Steering left turns the wheel's top to the left: counterclockwise.
        let steer = (state.steer * 200.0).round() / 200.0;
        transform.set_if_neq(UiTransform::from_rotation(Rot2::radians(-steer)));
    }
    for (fill, mut transform, mut color) in &mut fills {
        if let Some(state) = wheel(fill.0) {
            set_fill(&mut transform, Axis::Vertical, state.compression);
            color.set_if_neq(BackgroundColor(theme::ramp(
                &TRAVEL_COLORS,
                state.compression,
            )));
        }
    }

    if !HudTarget::text_due(&target, &clock) {
        return;
    }
    for (field, mut text) in &mut loads {
        if let Some(state) = wheel(field.0) {
            scratch.set(&mut text, format_args!("{:.1} kN", state.load / 1000.0));
        }
    }
    for (field, mut text) in &mut steers {
        if let Some(state) = wheel(field.0) {
            scratch.set(&mut text, format_args!("{:+.0}°", degrees(state.steer)));
        }
    }
    for (field, mut text) in &mut articulations {
        if let Some(axle) = telemetry.axles.get(field.0) {
            scratch.set(
                &mut text,
                format_args!("{:+.0}°", degrees(axle.articulation)),
            );
        }
    }
}
