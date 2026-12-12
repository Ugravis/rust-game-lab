//! Tunables: resources whose fields can be edited live in the debug panel (`dev` builds).
//!
//! A module declares its settings as a plain resource and registers it under a category:
//!
//! ```ignore
//! #[derive(Resource, Reflect)]
//! #[reflect(Resource)]
//! struct BallSettings { speed: f32 }
//!
//! app.register_tunable::<BallSettings>("Balls");
//! ```
//!
//! Every value has a reset button (back to `Default`), and the panel a global reset.
//! Each section can save and load named presets (see `presets`).
//! Gameplay systems read the resource as usual: they never know about the panel.
//! In builds without `dev`, `register_tunable` only inserts the resource: no UI, no cost.
//! Widgets are generated from `Reflect`; add `InspectorOptions` (behind
//! `cfg_attr(feature = "dev", ...)`) to get sliders with ranges instead of drag values.

use bevy::ecs::component::Mutable;
use bevy::prelude::*;
use bevy::reflect::GetTypeRegistration;

#[cfg(feature = "dev")]
mod panel;
#[cfg(feature = "dev")]
mod presets;

#[cfg(feature = "dev")]
pub use panel::{DebugPanelPlugin, DebugPanelSystems, DebugUiVisible};

/// Starts a titled, collapsible group of fields in the debug panel. Put it on the first
/// field of the group; the following fields join it until the next `Group`:
///
/// ```ignore
/// #[reflect(@Group("Lakes"))]
/// lake_coverage: f32,
/// lake_depth: f32, // also in "Lakes"
/// ```
#[derive(Reflect)]
pub struct Group(pub &'static str);

/// What a resource needs to be tunable. `Default` is the "reset" value.
/// Blanket-implemented: never implement it by hand.
pub trait Tunable:
    Resource<Mutability = Mutable> + Reflect + Default + GetTypeRegistration
{
}

impl<T: Resource<Mutability = Mutable> + Reflect + Default + GetTypeRegistration> Tunable for T {}

pub trait TunablesAppExt {
    /// Inserts `T` (unless already present) and lists it in the debug panel under `category`.
    /// One resource per category (checked in `dev` builds).
    fn register_tunable<T: Tunable>(&mut self, category: &'static str) -> &mut Self;

    /// Adds a button at the top of `category`'s section, running `action` when clicked.
    /// Actions edit tunables like the widgets do, so dependent systems react the same way.
    fn add_tunable_action(
        &mut self,
        category: &'static str,
        label: &'static str,
        action: fn(&mut World),
    ) -> &mut Self;

    /// Shows `category`'s section unfolded at startup. Sections start folded: only the
    /// ones worth watching all the time should call this.
    fn expand_tunable_category(&mut self, category: &'static str) -> &mut Self;
}

impl TunablesAppExt for App {
    fn register_tunable<T: Tunable>(&mut self, category: &'static str) -> &mut Self {
        self.init_resource::<T>();
        #[cfg(feature = "dev")]
        {
            self.register_type::<T>();
            self.world_mut()
                .get_resource_or_init::<panel::Sections>()
                .push(panel::Section::new::<T>(category));
        }
        #[cfg(not(feature = "dev"))]
        let _ = category;
        self
    }

    fn add_tunable_action(
        &mut self,
        category: &'static str,
        label: &'static str,
        action: fn(&mut World),
    ) -> &mut Self {
        #[cfg(feature = "dev")]
        self.world_mut()
            .get_resource_or_init::<panel::Sections>()
            .actions
            .push(panel::Action {
                category,
                label,
                run: action,
            });
        #[cfg(not(feature = "dev"))]
        let _ = (category, label, action);
        self
    }

    fn expand_tunable_category(&mut self, category: &'static str) -> &mut Self {
        #[cfg(feature = "dev")]
        self.world_mut()
            .get_resource_or_init::<panel::Sections>()
            .expanded
            .push(category);
        #[cfg(not(feature = "dev"))]
        let _ = category;
        self
    }
}
