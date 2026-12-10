//! Performance overlay (feature `fps`, also in release builds): frame statistics, frame time
//! graph, scene and process counters, and Avian's physics timings.
//!
//! Keys (on macOS laptops, hold `fn`):
//! - `F2`: cycle the overlay: basic → detailed (adds physics timings) → hidden.
//! - `F3`: toggle VSync. Off shows the real headroom above the display's refresh rate.
//!
//! Hidden, the overlay is despawned: no text layout, no graph upload. The diagnostics
//! themselves keep running (a few timers and counters per frame: negligible).

use std::fmt::Write;
use std::time::Duration;

use avian3d::diagnostics::ui::{PhysicsDiagnosticsUiNode, PhysicsDiagnosticsUiSettings};
use avian3d::prelude::{PhysicsDiagnosticsPlugin, PhysicsDiagnosticsUiPlugin};
use bevy::asset::RenderAssetUsages;
use bevy::dev_tools::frame_time_graph::{
    FrameTimeGraphConfigUniform, FrameTimeGraphPlugin, FrametimeGraphMaterial,
};
use bevy::diagnostic::{
    Diagnostic, DiagnosticPath, Diagnostics, DiagnosticsStore, EntityCountDiagnosticsPlugin,
    FrameTimeDiagnosticsPlugin, RegisterDiagnostic, SystemInformationDiagnosticsPlugin,
};
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use bevy::time::common_conditions::on_timer;
use bevy::window::{PresentMode, PrimaryWindow};

/// Frames kept for the statistics and the graph: 4 s at 60 Hz, 2 s at 120 Hz.
const HISTORY: usize = 240;
/// Text refresh period: readable, and the text layout is not redone every frame.
const REFRESH: Duration = Duration::from_millis(250);
/// Graph colors: green under the target frame time, red over the minimum.
const TARGET_FPS: f32 = 60.0;
const MIN_FPS: f32 = 30.0;
const WIDTH: f32 = 250.0;
const GRAPH_HEIGHT: f32 = 40.0;
const MARGIN: f32 = 8.0;
const FONT_SIZE: f32 = 12.0;

/// Triangles of the meshes visible this frame (camera or shadow views).
pub const VISIBLE_TRIANGLES: DiagnosticPath = DiagnosticPath::const_new("render/visible_triangles");

pub struct PerfOverlayPlugin;

impl Plugin for PerfOverlayPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            FrameTimeDiagnosticsPlugin::new(HISTORY),
            // Updates every `FrametimeGraphMaterial` from the frame time history.
            FrameTimeGraphPlugin,
            EntityCountDiagnosticsPlugin::default(),
            PhysicsDiagnosticsPlugin,
            PhysicsDiagnosticsUiPlugin,
        ))
        .register_diagnostic(Diagnostic::new(VISIBLE_TRIANGLES).with_max_history_length(1))
        .init_resource::<PerfOverlay>();
        // Samples on a background task, once per second. Bevy disables it under dynamic
        // linking (`dev`): CPU / RAM only show in `cargo perf`.
        #[cfg(not(feature = "dev"))]
        app.add_plugins(SystemInformationDiagnosticsPlugin);
        app.add_systems(
            Update,
            (
                handle_keys,
                apply_mode.run_if(resource_changed::<PerfOverlay>),
                place_physics_panel,
                (count_triangles, update_text)
                    .chain()
                    .run_if(resource_exists::<OverlayShown>.and_then(on_timer(REFRESH))),
            )
                .chain(),
        );
    }
}

/// What the overlay shows. `F2` cycles through the variants in declaration order.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum PerfOverlay {
    #[default]
    Basic,
    /// Basic plus Avian's per-stage physics timings and body / contact counts.
    Detailed,
    Hidden,
}

impl PerfOverlay {
    fn next(self) -> Self {
        match self {
            Self::Basic => Self::Detailed,
            Self::Detailed => Self::Hidden,
            Self::Hidden => Self::Basic,
        }
    }
}

/// Present while the overlay is spawned: gates the sampling systems.
#[derive(Resource)]
struct OverlayShown;

#[derive(Component)]
struct OverlayRoot;

#[derive(Component)]
struct OverlayText;

fn handle_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut overlay: ResMut<PerfOverlay>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    if keys.just_pressed(KeyCode::F2) {
        *overlay = overlay.next();
    }
    if keys.just_pressed(KeyCode::F3) {
        // `Auto*` pick the best supported mode: Fifo / Immediate or Mailbox.
        window.present_mode = match window.present_mode {
            PresentMode::AutoNoVsync => PresentMode::AutoVsync,
            _ => PresentMode::AutoNoVsync,
        };
    }
}

fn apply_mode(
    overlay: Res<PerfOverlay>,
    root: Option<Single<Entity, With<OverlayRoot>>>,
    mut physics_ui: ResMut<PhysicsDiagnosticsUiSettings>,
    mut graphs: ResMut<Assets<FrametimeGraphMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut commands: Commands,
) {
    physics_ui.enabled = *overlay == PerfOverlay::Detailed;
    let shown = *overlay != PerfOverlay::Hidden;
    match (shown, root) {
        (true, None) => {
            spawn_overlay(&mut commands, &mut graphs, &mut buffers);
            commands.insert_resource(OverlayShown);
        }
        (false, Some(root)) => {
            // Drops the graph material: the graph plugin stops uploading the history.
            commands.entity(*root).despawn();
            commands.remove_resource::<OverlayShown>();
        }
        _ => {}
    }
}

fn spawn_overlay(
    commands: &mut Commands,
    graphs: &mut Assets<FrametimeGraphMaterial>,
    buffers: &mut Assets<ShaderBuffer>,
) {
    commands.spawn((
        Name::new("Perf overlay"),
        OverlayRoot,
        Node {
            position_type: PositionType::Absolute,
            left: px(MARGIN),
            bottom: px(MARGIN),
            width: px(WIDTH),
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            padding: UiRect::all(px(6)),
            ..default()
        },
        BackgroundColor(Color::BLACK.with_alpha(0.6)),
        // Above gameplay UI.
        GlobalZIndex(i32::MAX - 64),
        Pickable::IGNORE,
        children![
            (
                OverlayText,
                // Default font is monospace (Fira Mono): columns stay aligned.
                Text::default(),
                TextFont::from_font_size(FONT_SIZE),
                Pickable::IGNORE,
            ),
            (
                Node {
                    width: percent(100),
                    height: px(GRAPH_HEIGHT),
                    ..default()
                },
                MaterialNode(graphs.add(FrametimeGraphMaterial {
                    // Non-empty: a zero-sized buffer makes the shader panic.
                    values: buffers.add(ShaderBuffer::new(
                        vec![0.0f32],
                        RenderAssetUsages::default()
                    )),
                    config: FrameTimeGraphConfigUniform::new(TARGET_FPS, MIN_FPS, true),
                })),
                Pickable::IGNORE,
            ),
        ],
    ));
}

/// Avian spawns its panel at the top left, where egui windows open: move it next to ours.
fn place_physics_panel(mut nodes: Query<&mut Node, Added<PhysicsDiagnosticsUiNode>>) {
    for mut node in &mut nodes {
        node.top = Val::Auto;
        node.bottom = px(MARGIN);
        node.left = px(2.0 * MARGIN + WIDTH);
    }
}

/// Main-world mesh data only: meshes uploaded with `RenderAssetUsages::RENDER_WORLD` alone
/// are not counted. Runs at the text refresh rate, not every frame.
fn count_triangles(
    mut diagnostics: Diagnostics,
    meshes: Res<Assets<Mesh>>,
    query: Query<(&Mesh3d, &ViewVisibility)>,
) {
    diagnostics.add_measurement(&VISIBLE_TRIANGLES, || {
        query
            .iter()
            .filter(|(_, visibility)| visibility.get())
            .filter_map(|(mesh, _)| meshes.get(&mesh.0))
            .map(triangle_count)
            .sum::<usize>() as f64
    });
}

fn triangle_count(mesh: &Mesh) -> usize {
    let points = mesh
        .indices()
        .map_or_else(|| mesh.count_vertices(), |indices| indices.len());
    match mesh.primitive_topology() {
        PrimitiveTopology::TriangleList => points / 3,
        PrimitiveTopology::TriangleStrip => points.saturating_sub(2),
        _ => 0,
    }
}

/// Frame statistics over the history window, in milliseconds.
struct FrameStats {
    average: f64,
    best: f64,
    worst: f64,
    /// Average of the slowest 1 % of frames (at least one).
    low_1: f64,
}

impl FrameStats {
    /// `sorted`: frame times, ascending, non-empty.
    fn from_sorted(sorted: &[f64]) -> Self {
        let slowest = (sorted.len() / 100).max(1);
        Self {
            average: sorted.iter().sum::<f64>() / sorted.len() as f64,
            best: sorted[0],
            worst: sorted[sorted.len() - 1],
            low_1: sorted[sorted.len() - slowest..].iter().sum::<f64>() / slowest as f64,
        }
    }
}

fn update_text(
    store: Res<DiagnosticsStore>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut text: Single<&mut Text, With<OverlayText>>,
    // Reused between runs: no allocation once warmed up.
    mut frames: Local<Vec<f64>>,
) {
    frames.clear();
    if let Some(frame_time) = store.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME) {
        frames.extend(frame_time.values());
    }
    frames.sort_unstable_by(f64::total_cmp);
    let value = |path: &DiagnosticPath| store.get(path).and_then(Diagnostic::value);

    let out = &mut text.0;
    out.clear();
    // `write!` into a `String` cannot fail.
    if frames.is_empty() {
        out.push_str("Measuring...\n");
    } else {
        let s = FrameStats::from_sorted(&frames);
        let _ = writeln!(
            out,
            "FPS   {:>5.1}   1% low {:>5.1}",
            1000.0 / s.average,
            1000.0 / s.low_1
        );
        let _ = writeln!(
            out,
            "Frame {:>5.2} ms  min {:.2}  max {:.2}",
            s.average, s.best, s.worst
        );
    }
    let vsync = match window.present_mode {
        PresentMode::AutoNoVsync | PresentMode::Immediate | PresentMode::Mailbox => "off",
        _ => "on",
    };
    let _ = writeln!(out, "VSync {vsync}");
    let triangles = value(&VISIBLE_TRIANGLES).unwrap_or(0.0);
    let entities = value(&EntityCountDiagnosticsPlugin::ENTITY_COUNT).unwrap_or(0.0);
    let _ = writeln!(
        out,
        "Tris  {:>6.1}k   Entities {entities:.0}",
        triangles / 1000.0
    );
    // The first system sample lands about a second after startup.
    match (
        value(&SystemInformationDiagnosticsPlugin::PROCESS_CPU_USAGE),
        value(&SystemInformationDiagnosticsPlugin::PROCESS_MEM_USAGE),
    ) {
        (Some(cpu), Some(mem)) => {
            let _ = writeln!(out, "CPU   {cpu:>5.0} %   RAM {:.0} MiB", mem * 1024.0);
        }
        // No sample yet (first one after ~1 s), or `dev` build (plugin not added).
        _ => out.push_str("CPU / RAM: cargo perf only\n"),
    }
    out.push_str("F2 overlay  F3 vsync");
}
