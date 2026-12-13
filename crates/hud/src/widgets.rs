//! Panel frame and widgets shared by every HUD panel.

use bevy::prelude::*;

use crate::theme::{icon, u};
use crate::{HudPanel, HudSlots, theme};

/// The parts of a panel spawned by [`spawn_panel`].
#[derive(Clone, Copy, Debug)]
pub struct PanelHandles {
    /// The whole panel: hide it with [`Node::display`].
    pub root: Entity,
    /// Where the content goes.
    pub body: Entity,
}

/// A panel title: a click folds or unfolds its body.
#[derive(Component)]
pub(crate) struct PanelHeader {
    body: Entity,
    marker: Entity,
}

/// Spawns an unfolded sidebar panel titled `title`, at `order` (lower first).
pub fn spawn_panel(
    commands: &mut Commands,
    slots: &HudSlots,
    title: &str,
    order: i32,
) -> PanelHandles {
    let root = commands
        .spawn((
            Name::new(format!("HUD panel: {title}")),
            HudPanel { order },
            Node {
                width: percent(100),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(u(theme::PADDING)),
                row_gap: u(5.0),
                border_radius: BorderRadius::all(u(theme::RADIUS)),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(theme::PANEL),
            ChildOf(slots.sidebar),
        ))
        .id();
    let body = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: u(5.0),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .id();
    let marker = commands
        .spawn((
            Text::new(icon::CHEVRON_DOWN),
            theme::icon(theme::FONT_BODY),
            TextColor(theme::TEXT_DIM),
            Pickable::IGNORE,
        ))
        .id();
    let header = commands
        .spawn((
            PanelHeader { body, marker },
            Node {
                align_items: AlignItems::Center,
                column_gap: u(4.0),
                ..default()
            },
            children![(
                Text::new(title.to_uppercase()),
                theme::strong(theme::FONT_SMALL),
                TextColor(theme::TEXT_DIM),
                Pickable::IGNORE,
            )],
        ))
        .id();
    // The chevron leads the title.
    commands.entity(header).insert_children(0, &[marker]);
    commands.entity(root).add_children(&[header, body]);
    PanelHandles { root, body }
}

pub(crate) fn toggle_panel(
    click: On<PointerClick>,
    headers: Query<&PanelHeader>,
    mut nodes: Query<&mut Node>,
    mut texts: Query<&mut Text>,
) {
    let Ok(header) = headers.get(click.entity) else {
        return;
    };
    let Ok(mut body) = nodes.get_mut(header.body) else {
        return;
    };
    let folded = body.display == Display::None;
    body.display = if folded { Display::Flex } else { Display::None };
    if let Ok(mut marker) = texts.get_mut(header.marker) {
        marker.0 = if folded {
            icon::CHEVRON_DOWN
        } else {
            icon::CHEVRON_RIGHT
        }
        .into();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Fills from the left.
    Horizontal,
    /// Fills from the bottom.
    Vertical,
}

/// A bar: a track and its fill, the fill tagged with `fill` for the systems that move it
/// with [`set_fill`]. Starts empty.
pub fn bar(width: Val, height: Val, color: Color, fill: impl Bundle) -> impl Bundle {
    (
        Node {
            width,
            height,
            flex_shrink: 0.0,
            overflow: Overflow::clip(),
            border_radius: BorderRadius::all(u(2.0)),
            ..default()
        },
        BackgroundColor(theme::TRACK),
        Pickable::IGNORE,
        children![(
            Node {
                width: percent(100),
                height: percent(100),
                ..default()
            },
            BackgroundColor(color),
            UiTransform::from_scale(Vec2::ZERO),
            Pickable::IGNORE,
            fill,
        )],
    )
}

/// Fills a bar to `share` of its track ([0, 1]). Moves it by its transform: no relayout.
pub fn set_fill(transform: &mut Mut<UiTransform>, axis: Axis, share: f32) {
    // Quantized: a still value writes nothing.
    let share = (share.clamp(0.0, 1.0) * 256.0).round() / 256.0;
    let offset = (1.0 - share) * 50.0;
    let target = match axis {
        Axis::Horizontal => UiTransform {
            translation: Val2::new(percent(-offset), px(0)),
            scale: Vec2::new(share, 1.0),
            ..UiTransform::IDENTITY
        },
        Axis::Vertical => UiTransform {
            translation: Val2::new(px(0), percent(offset)),
            scale: Vec2::new(1.0, share),
            ..UiTransform::IDENTITY
        },
    };
    transform.set_if_neq(target);
}

/// A label: dim small text.
pub fn label(text: impl Into<String>) -> impl Bundle {
    (
        Text::new(text),
        theme::font(theme::FONT_SMALL),
        TextColor(theme::TEXT_DIM),
        Pickable::IGNORE,
    )
}

/// A value: text of `size`, tagged with `tag` for the systems that write it.
pub fn value(size: f32, tag: impl Bundle) -> impl Bundle {
    (
        Text::default(),
        theme::font(size),
        TextColor(theme::TEXT),
        Pickable::IGNORE,
        tag,
    )
}

/// A thin vertical separator for rows.
pub fn separator(height: f32) -> impl Bundle {
    (
        Node {
            width: u(1.0),
            height: u(height),
            ..default()
        },
        BackgroundColor(theme::TRACK),
        Pickable::IGNORE,
    )
}
