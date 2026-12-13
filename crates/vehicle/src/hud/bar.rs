//! Bottom bar: name, mass, speed, engine and parking brake lamps, and a thin engine speed
//! bar along its bottom edge.

use bevy::prelude::*;
use hud::theme::{icon, u};
use hud::widgets::{bar, separator, value};
use hud::{Axis, HudSlots, TextScratch, set_fill, theme};

use super::{HudTarget, VehicleHud};
use crate::build::VehicleBody;
use crate::telemetry::VehicleTelemetry;

const ROW_HEIGHT: f32 = 24.0;
const ICON_SIZE: f32 = 16.0;

/// What a text of the bar shows.
#[derive(Component, Clone, Copy, PartialEq)]
pub(super) enum BarText {
    Name,
    Mass,
    Speed,
    EngineLamp,
    ParkLamp,
}

#[derive(Component)]
pub(super) struct RpmFill;

pub(super) fn spawn(mut commands: Commands, slots: Res<HudSlots>) {
    let lamp = |field: BarText, glyph: &'static str| {
        (
            field,
            Text::new(glyph),
            theme::icon(ICON_SIZE),
            TextColor(theme::UNLIT),
            Pickable::IGNORE,
        )
    };
    commands.spawn((
        Name::new("Vehicle HUD: bar"),
        VehicleHud,
        Node {
            display: Display::None,
            flex_direction: FlexDirection::Column,
            border_radius: BorderRadius::all(u(theme::RADIUS)),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(theme::PANEL),
        ChildOf(slots.bottom),
        children![
            (
                Node {
                    height: u(ROW_HEIGHT),
                    padding: UiRect::axes(u(10.0), u(4.0)),
                    column_gap: u(9.0),
                    align_items: AlignItems::Center,
                    box_sizing: BoxSizing::ContentBox,
                    ..default()
                },
                Pickable::IGNORE,
                children![
                    value(theme::FONT_BODY, BarText::Name),
                    separator(ROW_HEIGHT * 0.7),
                    value(theme::FONT_BODY, BarText::Mass),
                    separator(ROW_HEIGHT * 0.7),
                    (
                        // Room for "000 km/h": the bar keeps its width.
                        Node {
                            min_width: u(56.0),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        Pickable::IGNORE,
                        children![value(theme::FONT_BODY, BarText::Speed)],
                    ),
                    separator(ROW_HEIGHT * 0.7),
                    lamp(BarText::EngineLamp, icon::ENGINE),
                    lamp(BarText::ParkLamp, icon::PARKING),
                ],
            ),
            bar(percent(100), u(2.0), theme::GOOD, RpmFill),
        ],
    ));
}

pub(super) fn refresh(
    target: Res<HudTarget>,
    clock: Res<hud::RefreshClock>,
    vehicles: Query<(&VehicleTelemetry, &VehicleBody)>,
    mut texts: Query<(&BarText, &mut Text, &mut TextColor)>,
    mut rpm: Query<(&mut UiTransform, &mut BackgroundColor), With<RpmFill>>,
    mut scratch: Local<TextScratch>,
) {
    let Some(Ok((telemetry, body))) = target.0.map(|entity| vehicles.get(entity)) else {
        return;
    };
    let engine = &telemetry.engine;

    if let Ok((mut transform, mut color)) = rpm.single_mut() {
        let share = engine.rpm / engine.max_rpm.max(1.0);
        set_fill(&mut transform, Axis::Horizontal, share);
        color.set_if_neq(BackgroundColor(super::rpm_color(share)));
    }

    if !HudTarget::text_due(&target, &clock) {
        return;
    }
    for (field, mut text, mut color) in &mut texts {
        match field {
            BarText::Name => scratch.set(&mut text, format_args!("{}", body.name)),
            BarText::Mass => {
                scratch.set(&mut text, format_args!("{:.1} t", telemetry.mass / 1000.0));
            }
            BarText::Speed => {
                let kmh = (telemetry.speed.abs() * 3.6).round();
                scratch.set(&mut text, format_args!("{kmh:.0} km/h"));
            }
            BarText::EngineLamp => {
                let lit = if engine.running {
                    theme::GOOD
                } else {
                    theme::UNLIT
                };
                color.set_if_neq(TextColor(lit));
            }
            BarText::ParkLamp => {
                let lit = if telemetry.parking_brake {
                    theme::BAD
                } else {
                    theme::UNLIT
                };
                color.set_if_neq(TextColor(lit));
            }
        }
    }
}
