//! Game HUD frame, in `bevy_ui`. This crate knows no gameplay: it owns the screen slots,
//! the panel frame and a few widgets; each gameplay crate spawns its own panels into them.
//!
//! - [`HudSlots::bottom`]: a centered row at the bottom of the screen, for the essentials.
//! - [`HudSlots::sidebar`]: a column on the left, scrollable when it overflows, holding
//!   [`spawn_panel`] panels sorted by [`HudPanel::order`]. Panels start unfolded; a click on
//!   a title folds it (with a free cursor: Escape releases it).
//!
//! Slots exist from `PreStartup`: spawn panels from `Startup` on. The app sets
//! [`theme::HudFonts`], and may gate [`HudSystems::Input`] (e.g. while a text field has the
//! keyboard). `Shift +` / `Shift -` zoom the HUD ([`zoom`]).
//!
//! Cost: the nodes are spawned once and only written when what they show changes.
//! [`TextScratch::set`] writes a text only when it differs (no relayout otherwise),
//! [`set_fill`] moves bars with a [`UiTransform`] (no relayout at all). Systems that format
//! text run at [`REFRESH_HZ`] through [`refresh_due`].

pub mod theme;
pub mod widgets;
pub mod zoom;

use std::fmt::{self, Write as _};

use bevy::prelude::*;
use bevy::ui_widgets::ScrollArea;

pub use widgets::{Axis, PanelHandles, set_fill, spawn_panel};

/// Rate of the text refreshes, Hz: readable, and a fraction of the frame rate.
pub const REFRESH_HZ: f32 = 15.0;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(RefreshClock(Timer::from_seconds(
            1.0 / REFRESH_HZ,
            TimerMode::Repeating,
        )))
        .init_resource::<theme::HudFonts>()
        .add_plugins(zoom::plugin)
        .add_systems(PreStartup, spawn_slots)
        .add_systems(PreUpdate, tick_refresh)
        .add_systems(
            Update,
            (
                sort_sidebar.run_if(any_match_filter::<Added<HudPanel>>),
                theme::apply_fonts.run_if(
                    resource_changed::<theme::HudFonts>
                        .or_eager(any_match_filter::<Added<theme::HudText>>),
                ),
            ),
        )
        .add_observer(widgets::toggle_panel);
    }
}

/// Where the HUD systems run.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum HudSystems {
    /// `Update`: HUD keys (zoom).
    Input,
}

/// Where panels go. Spawn panels as children of these entities.
#[derive(Resource, Clone, Copy, Debug)]
pub struct HudSlots {
    pub bottom: Entity,
    pub sidebar: Entity,
}

/// A sidebar panel. Lower `order` first.
#[derive(Component, Clone, Copy, Debug)]
pub struct HudPanel {
    pub order: i32,
}

/// Paces the text refreshes: see [`refresh_due`].
#[derive(Resource)]
pub struct RefreshClock(Timer);

impl RefreshClock {
    /// A text refresh is due this frame.
    pub fn due(&self) -> bool {
        self.0.just_finished()
    }
}

/// Run condition: a text refresh is due this frame.
pub fn refresh_due(clock: Res<RefreshClock>) -> bool {
    clock.due()
}

fn tick_refresh(time: Res<Time>, mut clock: ResMut<RefreshClock>) {
    clock.0.tick(time.delta());
}

fn spawn_slots(mut commands: Commands) {
    let root = commands
        .spawn((
            Name::new("HUD"),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            // Below dev tools and overlays.
            GlobalZIndex(-1),
            Pickable::IGNORE,
        ))
        .id();
    let bottom = commands
        .spawn((
            Name::new("HUD bottom"),
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                bottom: theme::u(theme::MARGIN),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .id();
    // Screen height minus the margins, transparent to clicks.
    let column = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: theme::u(theme::MARGIN),
                top: theme::u(theme::MARGIN),
                bottom: theme::u(theme::MARGIN),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                ..default()
            },
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .id();
    let sidebar = commands
        .spawn((
            Name::new("HUD sidebar"),
            Node {
                // Sized by its content up to the column: no invisible box catching clicks.
                max_height: percent(100),
                width: theme::u(theme::SIDEBAR_WIDTH),
                flex_direction: FlexDirection::Column,
                row_gap: theme::u(theme::GAP),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollArea,
            ChildOf(column),
        ))
        .id();
    commands.insert_resource(HudSlots { bottom, sidebar });
}

fn sort_sidebar(
    slots: Res<HudSlots>,
    mut children: Query<&mut Children>,
    panels: Query<&HudPanel>,
) {
    if let Ok(mut children) = children.get_mut(slots.sidebar) {
        children.sort_by_key(|entity| panels.get(*entity).map_or(i32::MAX, |panel| panel.order));
    }
}

/// Formats texts without allocating, and writes them only when they change: an unchanged
/// text costs no relayout. Keep one per system (`Local<TextScratch>`).
#[derive(Default)]
pub struct TextScratch(String);

impl TextScratch {
    pub fn set(&mut self, text: &mut Mut<Text>, args: fmt::Arguments) {
        self.0.clear();
        let _ = self.0.write_fmt(args);
        if text.0 != self.0 {
            // The old string becomes the next scratch: no allocation once warm.
            std::mem::swap(&mut text.bypass_change_detection().0, &mut self.0);
            text.set_changed();
        }
    }
}
