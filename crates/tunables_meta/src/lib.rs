//! Metadata for tunable resources, shared by every crate that declares some: the app's
//! debug panel reads it, the declaring crates do not depend on the app.

use bevy::prelude::*;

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
