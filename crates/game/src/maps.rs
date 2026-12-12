//! Maps: which world is loaded, and where the player starts in it.
//!
//! The current map is the [`MapKind`] state. Each map spawns its entities on
//! `OnEnter(MapKind::X)` with `DespawnOnExit(MapKind::X)`, and inserts a [`SpawnPoint`] and
//! its [`MapBounds`] once its ground is ready. The spawn holds whatever the content placed
//! there needs ([`SpawnFootprint`]): maps keep that area flat. Leaving a map removes both: other modules
//! react to the spawn point being added (new map), changed (regenerated) or removed.
//!
//! To switch maps, edit [`SelectedMap`] (debug panel, "Map" section): the state follows.

mod course;
pub mod grid;
mod test_lab;

use bevy::prelude::*;

use crate::tunables::TunablesAppExt;

pub struct MapsPlugin;

impl Plugin for MapsPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<MapKind>()
            .init_resource::<SpawnFootprint>()
            .register_tunable::<SelectedMap>("Map")
            .add_plugins((grid::GridMaterialPlugin, test_lab::TestLabMapPlugin))
            .add_systems(
                Update,
                apply_selection.run_if(resource_changed::<SelectedMap>),
            );
        for map in [MapKind::Terrain, MapKind::TestLab] {
            app.add_systems(OnExit(map), remove_map_resources);
        }
    }
}

#[derive(States, Reflect, Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MapKind {
    /// Procedural terrain (see [`crate::terrain`]).
    #[default]
    Terrain,
    /// Flat ground with vehicle test stations (see [`test_lab`]).
    TestLab,
}

impl MapKind {
    /// Next map, in declaration order, wrapping around.
    #[cfg_attr(
        not(feature = "dev"),
        expect(dead_code, reason = "only the dev map key uses it")
    )]
    pub fn next(self) -> Self {
        match self {
            Self::Terrain => Self::TestLab,
            Self::TestLab => Self::Terrain,
        }
    }
}

/// The map the player asked for. The [`MapKind`] state follows it on the next frame.
#[derive(Resource, Reflect, Default, Clone, Copy, PartialEq)]
#[reflect(Resource)]
pub struct SelectedMap(pub MapKind);

/// Where the player starts: center of the spawn area, on the ground, and the horizontal
/// direction faced. Present only once the current map's ground exists. Maps rewrite it
/// only when it changes: "changed" means the spawn really moved.
#[derive(Resource, Clone, Copy, PartialEq, Debug)]
pub struct SpawnPoint {
    pub position: Vec3,
    pub facing: Vec3,
    /// Spawn area, in meters: x across the facing, y along it.
    pub size: Vec2,
}

impl SpawnPoint {
    /// Horizontal direction to the right of the facing.
    pub fn right(&self) -> Vec3 {
        self.facing.cross(Vec3::Y)
    }
}

/// What the spawn area must hold, margin included, in meters (x across the facing, y
/// along it). Set by the content placed on the spawn, before the first map is built.
#[derive(Resource, Clone, Copy, PartialEq, Debug)]
pub struct SpawnFootprint(pub Vec2);

impl Default for SpawnFootprint {
    fn default() -> Self {
        Self(Vec2::splat(4.0))
    }
}

/// Sphere enclosing the interesting part of the map: what the overview camera frames.
#[derive(Resource, Clone, Copy, PartialEq, Debug)]
pub struct MapBounds {
    pub center: Vec3,
    pub radius: f32,
}

fn apply_selection(
    selected: Res<SelectedMap>,
    current: Res<State<MapKind>>,
    mut next: ResMut<NextState<MapKind>>,
) {
    // Setting the current state again would rerun its exit / enter schedules.
    if *current.get() != selected.0 {
        next.set(selected.0);
    }
}

/// `OnExit` runs, and applies its commands, before the next map's `OnEnter`: resources
/// inserted on enter survive.
fn remove_map_resources(mut commands: Commands) {
    commands.remove_resource::<SpawnPoint>();
    commands.remove_resource::<MapBounds>();
}
