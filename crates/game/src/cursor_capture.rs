//! Cursor capture mode: in capture mode the OS cursor is locked and hidden, and a
//! crosshair marks the screen center. Gameplay controllers read [`CursorCaptured`].
//!
//! - The game starts captured.
//! - Escape or focus loss (Cmd/Alt-Tab) releases the cursor.
//! - A left click on the 3D scene captures it again, on release, unless [`CaptureOnClick`]
//!   is off (controllers that need a free cursor). Clicks on UI are ignored:
//!   - Bevy UI: routed through `bevy_picking`, where UI hits block the window (the click
//!     still bubbles up to it: only its original target counts).
//!   - Other UI layers (egui in dev builds): their plugin sets [`PointerOverExternalUi`].
//!     egui's own picking block is unreliable for this: egui stops reporting interest as
//!     soon as a button is held over a non-interactive area, so the click reaches the window.
//!
//! [`CursorHeld`] locks the cursor in place without capture mode: still visible, no
//! crosshair. For drags that must not move it (orbit camera).
//!
//! Why on release, not on press: some UI zones are only claimed once pressed (egui's resize
//! handles sit outside the window rect and are not "hovered"). At press time we only know
//! the previous frame's UI state; during the gesture, the UI reports it is using the pointer.

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow, WindowFocused};

pub struct CursorCapturePlugin;

impl Plugin for CursorCapturePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(CursorCaptured(true))
            .insert_resource(CaptureOnClick(true))
            .init_resource::<CursorHeld>()
            .init_resource::<PointerOverExternalUi>()
            .init_resource::<KeyboardOverExternalUi>()
            .add_systems(Startup, spawn_crosshair)
            .add_observer(capture_on_scene_click)
            .add_systems(
                Update,
                (
                    release_on_escape_or_focus_loss,
                    // Only touches the window when the intent or the focus changed.
                    // `or_eager` evaluates both sides, so `on_message` always drains its
                    // reader (`or_else` would short-circuit and see stale messages later).
                    apply_capture.run_if(
                        resource_changed::<CursorCaptured>
                            .or_eager(resource_changed::<CursorHeld>)
                            .or_eager(on_message::<WindowFocused>),
                    ),
                )
                    .chain(),
            );
    }
}

/// What the player wants: captured or free. Single source of truth for the mode.
/// The OS state is derived from it in [`apply_capture`], never written elsewhere.
#[derive(Resource, PartialEq)]
pub struct CursorCaptured(pub bool);

/// Whether a click on the scene captures the cursor. Off for controllers driven by a free
/// cursor (orbit camera).
#[derive(Resource, PartialEq)]
pub struct CaptureOnClick(pub bool);

/// Locks the cursor in place, visible, while `true`. Set by controllers during a drag.
#[derive(Resource, Default, PartialEq)]
pub struct CursorHeld(pub bool);

/// Set by UI layers that `bevy_picking` cannot see reliably (egui), so that this module
/// never depends on them. `true` means a click belongs to that UI, not to the scene.
#[derive(Resource, Default, PartialEq)]
pub struct PointerOverExternalUi(pub bool);

/// Same as [`PointerOverExternalUi`] for the keyboard: `true` while that UI takes the keys
/// (a text field has the focus). Game shortcuts stay quiet then.
#[derive(Resource, Default, PartialEq)]
pub struct KeyboardOverExternalUi(pub bool);

/// Run condition for gameplay systems that need the captured mouse.
pub fn is_captured(captured: Res<CursorCaptured>) -> bool {
    captured.0
}

#[derive(Component)]
struct Crosshair;

const CROSSHAIR_SIZE: f32 = 3.0;

fn spawn_crosshair(mut commands: Commands) {
    commands.spawn((
        Name::new("Crosshair"),
        Crosshair,
        Node {
            position_type: PositionType::Absolute,
            left: percent(50),
            top: percent(50),
            width: px(CROSSHAIR_SIZE),
            height: px(CROSSHAIR_SIZE),
            // Negative margins shift the dot by half its size, so its center is at 50%/50%.
            margin: UiRect::all(px(-CROSSHAIR_SIZE / 2.0)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(Color::WHITE.with_alpha(0.8)),
        // Never a click target: it must not block the window behind it.
        Pickable::IGNORE,
        Visibility::Hidden,
    ));
}

/// `bevy_picking` sends the click to the topmost hit. The window is always the last hit,
/// so it is the original target only when no Bevy UI element is under the pointer. A click
/// on UI also bubbles up to the window (through its parents): only the original target
/// counts. `PointerClick` = press and release on the same entity.
fn capture_on_scene_click(
    click: On<PointerClick>,
    windows: Query<(), With<PrimaryWindow>>,
    external_ui: Res<PointerOverExternalUi>,
    capture_on_click: Res<CaptureOnClick>,
    mut captured: ResMut<CursorCaptured>,
) {
    if capture_on_click.0
        && click.button == PointerButton::Primary
        && windows.contains(click.original_event_target())
        && !external_ui.0
    {
        // `set_if_neq`: no change detection triggered if already captured.
        captured.set_if_neq(CursorCaptured(true));
    }
}

fn release_on_escape_or_focus_loss(
    keys: Res<ButtonInput<KeyCode>>,
    mut focus_events: MessageReader<WindowFocused>,
    mut captured: ResMut<CursorCaptured>,
) {
    // `read()` must drain every message even if we only care about one.
    let focus_lost = focus_events.read().any(|e| !e.focused);
    if keys.just_pressed(KeyCode::Escape) || focus_lost {
        captured.set_if_neq(CursorCaptured(false));
    }
}

/// Translates the intent into OS cursor state and crosshair visibility.
fn apply_capture(
    captured: Res<CursorCaptured>,
    held: Res<CursorHeld>,
    window: Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut crosshair: Single<&mut Visibility, With<Crosshair>>,
) {
    let (window, mut cursor) = window.into_inner();
    let locked = (captured.0 || held.0) && window.focused;

    cursor.grab_mode = if locked {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
    // macOS ignores visibility changes on an unfocused window, and bevy_winit only forwards
    // a value that differs from its cache. Setting it while unfocused would desync the cache
    // and leave the cursor hidden on return: wait for focus, this system runs again then.
    // Hidden only in capture mode, where the crosshair replaces it.
    let capture_mode = captured.0 && window.focused;
    if window.focused {
        cursor.visible = !capture_mode;
    }
    **crosshair = if capture_mode {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
}
