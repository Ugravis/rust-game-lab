//! Driveline panel: engine speed against the red line, gear, engine load, converter state.
//! Transfer case and differential locks join it once the simulation has them.

use ::dynamics::Direction;
use bevy::prelude::*;
use hud::theme::u;
use hud::widgets::{bar, label, value};
use hud::{Axis, HudSlots, TextScratch, set_fill, spawn_panel, theme};

use super::{HudTarget, VehicleHud};
use crate::telemetry::VehicleTelemetry;

/// Engine load bar: light, working, flat out.
const LOAD_COLORS: [(f32, Color); 3] = [(0.0, theme::LOW), (0.5, theme::GOOD), (1.0, theme::WARN)];

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Rpm,
    Gear,
    Load,
    Converter,
}

#[derive(Component)]
pub(super) struct Fill(Field);

pub(super) fn spawn(mut commands: Commands, slots: Res<HudSlots>) {
    let panel = spawn_panel(&mut commands, &slots, "Transmission", 20);
    commands.entity(panel.root).insert(VehicleHud);
    let row = |left: (Field, &'static str), right: Field| {
        (
            Node {
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Baseline,
                ..default()
            },
            Pickable::IGNORE,
            children![
                (
                    Node {
                        align_items: AlignItems::Baseline,
                        column_gap: u(4.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                    children![value(theme::FONT_VALUE, left.0), label(left.1)],
                ),
                value(theme::FONT_VALUE, right),
            ],
        )
    };
    commands.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: u(6.0),
            ..default()
        },
        Pickable::IGNORE,
        ChildOf(panel.body),
        children![
            row((Field::Rpm, "tr/min"), Field::Gear),
            bar(percent(100), u(4.0), theme::GOOD, Fill(Field::Rpm)),
            (
                Node {
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                },
                Pickable::IGNORE,
                children![label("Charge moteur"), value(theme::FONT_BODY, Field::Load)],
            ),
            bar(percent(100), u(4.0), theme::LOW, Fill(Field::Load)),
            (
                Node {
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                },
                Pickable::IGNORE,
                children![
                    label("Convertisseur"),
                    value(theme::FONT_BODY, Field::Converter)
                ],
            ),
        ],
    ));
}

pub(super) fn refresh(
    target: Res<HudTarget>,
    clock: Res<hud::RefreshClock>,
    vehicles: Query<&VehicleTelemetry>,
    mut fills: Query<(&Fill, &mut UiTransform, &mut BackgroundColor)>,
    mut texts: Query<(&Field, &mut Text)>,
    mut scratch: Local<TextScratch>,
) {
    let Some(Ok(telemetry)) = target.0.map(|entity| vehicles.get(entity)) else {
        return;
    };
    let engine = &telemetry.engine;
    let rpm_share = engine.rpm / engine.max_rpm.max(1.0);

    for (fill, mut transform, mut color) in &mut fills {
        match fill.0 {
            Field::Rpm => {
                set_fill(&mut transform, Axis::Horizontal, rpm_share);
                color.set_if_neq(BackgroundColor(super::rpm_color(rpm_share)));
            }
            Field::Load => {
                set_fill(&mut transform, Axis::Horizontal, engine.load);
                color.set_if_neq(BackgroundColor(theme::ramp(&LOAD_COLORS, engine.load)));
            }
            _ => {}
        }
    }

    if !HudTarget::text_due(&target, &clock) {
        return;
    }
    for (field, mut text) in &mut texts {
        match field {
            Field::Rpm => {
                let rpm = (engine.rpm / 10.0).round() * 10.0;
                scratch.set(&mut text, format_args!("{rpm:.0}"));
            }
            Field::Gear => match engine.direction {
                Direction::Forward => scratch.set(
                    &mut text,
                    format_args!("D {} / {}", engine.gear + 1, engine.gear_count),
                ),
                Direction::Reverse => scratch.set(&mut text, format_args!("R")),
                Direction::Neutral => scratch.set(&mut text, format_args!("N")),
            },
            Field::Load => {
                let load = (engine.load * 100.0).round();
                scratch.set(&mut text, format_args!("{load:.0} %"));
            }
            Field::Converter => {
                let state = if !engine.running || engine.direction == Direction::Neutral {
                    "-"
                } else if engine.locked_up {
                    "ponté"
                } else {
                    "glissement"
                };
                scratch.set(&mut text, format_args!("{state}"));
            }
        }
    }
}
