//! Physics time controls (`dev`): pause, single step, slow motion / fast forward.
//! Debug panel, "Physics clock" section, and keys:
//! - `F7`: pause / resume.
//! - `F8`: while paused, advance exactly one physics step (1/64 s by default).
//!
//! Only the simulation is affected: rendering, camera and UI keep running at full rate.

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy_inspector_egui::InspectorOptions;
use bevy_inspector_egui::prelude::ReflectInspectorOptions;

use crate::tunables::TunablesAppExt;

pub struct PhysicsClockPlugin;

impl Plugin for PhysicsClockPlugin {
    fn build(&self, app: &mut App) {
        app.register_tunable::<PhysicsClock>("Physics clock")
            .add_tunable_action("Physics clock", "Step (F8)", request_step)
            .expand_tunable_category("Physics clock")
            .init_resource::<Stepping>()
            .add_systems(
                Update,
                (
                    handle_keys,
                    apply_clock.run_if(resource_changed::<PhysicsClock>),
                )
                    .chain(),
            )
            // Right after the simulation step: exactly one step ran, pause again.
            .add_systems(
                FixedPostUpdate,
                end_step
                    .after(PhysicsSystems::StepSimulation)
                    .run_if(resource_equals(Stepping(true))),
            );
    }
}

#[derive(Resource, Reflect, Clone, InspectorOptions)]
#[reflect(Resource, InspectorOptions)]
pub struct PhysicsClock {
    pub paused: bool,
    /// Simulation speed relative to real time: 0.1 = slow motion, 2 = twice as fast.
    /// The step size stays fixed: higher speeds run more steps per frame.
    #[inspector(min = 0.05, max = 4.0, suffix = "×")]
    pub speed: f32,
}

impl Default for PhysicsClock {
    fn default() -> Self {
        Self {
            paused: false,
            speed: 1.0,
        }
    }
}

/// A single step was requested: the clock runs until the next physics step ends.
#[derive(Resource, Default, PartialEq)]
struct Stepping(bool);

fn handle_keys(world: &mut World) {
    let keys = world.resource::<ButtonInput<KeyCode>>();
    let (pause, step) = (
        keys.just_pressed(KeyCode::F7),
        keys.just_pressed(KeyCode::F8),
    );
    if pause {
        let mut clock = world.resource_mut::<PhysicsClock>();
        clock.paused = !clock.paused;
    }
    if step {
        request_step(world);
    }
}

fn apply_clock(clock: Res<PhysicsClock>, mut time: ResMut<Time<Physics>>) {
    time.set_relative_speed(clock.speed);
    if clock.paused {
        time.pause();
    } else {
        time.unpause();
    }
}

/// Ignored while running: stepping only makes sense on a paused simulation.
fn request_step(world: &mut World) {
    if world.resource::<PhysicsClock>().paused {
        world.resource_mut::<Time<Physics>>().unpause();
        world.resource_mut::<Stepping>().0 = true;
    }
}

fn end_step(mut time: ResMut<Time<Physics>>, mut stepping: ResMut<Stepping>) {
    time.pause();
    stepping.0 = false;
}
